//! The looking-for-team window, GUI.dll's `LFTWindow_c` (`lft_window`, the control center's Team menu "#FindTeam";
//! made by FUN_100f0d2e): the skin's `Views/LFTView.xml`, drop-downs for the side, the place and the profession,
//! Search, the characters found (`CandidateView`), "Invite to team" and "Send tell", and the character's own
//! "Looking for team" box with a description.
//!
//! The list is the chat server's (GUI.dll's chat library, `mao_net::chat`): no capture has that traffic, all of it is
//! read from the code.
//!
//! * **The drop-downs.** The side: the three sides by their number (0, 1, 2: their names from the game's texts
//!   2005) and "any" (7, the one chosen first). The place: "this playfield" (0), "anywhere" (1), "Rubi-Ka" (2, chosen
//!   first) and "Shadowlands" (3). The profession: the professions 1 to 15 without 13 (texts 2004) and "any" (16,
//!   chosen first). What was chosen is kept (`SelectedSide`, `SelectedLocation`, `SelectedProfession` of
//!   `LFTWindowConfig`, written as the window goes: FUN_100f04ca).
//! * **Search** (FUN_100f0245) does nothing while a search's answers are still coming or within three seconds of
//!   the last one, nor without the chat server. Else it empties the list and asks: the side (-1 for any), the
//!   profession as a bit (-1 for any), the place and -1.
//! * **Each answer** (`ChatGUIModule_c::HandleLFTMessage` 0x10087594 to the window's FUN_100f077e) is a row: the
//!   name, the level, the side's and the profession's names, the playfield's name ("Not found" for one the game
//!   does not know) and the description. The one that ends the list lets Search be pressed again.
//! * **Invite to team** (FUN_100f08c8) asks the chosen character to join (`N3Msg_TeamJoinRequest` by its id) and
//!   says so in the chat; in a team one does not lead it does nothing, and the button is greyed then (FUN_100f043d).
//!   **Send tell** (FUN_100f0388) opens the chosen character's tell window. A click chooses a row (FUN_100f0400).
//! * **The box and the description** (FUN_100f0c46 to FUN_100f0ad6): ticking the box marks the character as
//!   looking for a team with the description, unticking takes the mark off. A change of the description is sent
//!   three seconds after its first key (the window's second timer), with the box as it stands then. The mark is
//!   the client's while it runs (a static, off at the start); the window opens with the box as it was left.
//!
//! Not as the original: the description is kept only while the client runs (the original keeps `TeamDesc` in
//! `LFTWindowConfig`).

use crate::theme::Palette;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// The sides by their number, in this client's words (the game's texts 2005 name them where they are at hand).
pub const SIDES: [&str; 3] = ["Neutral", "Clan", "Omni-Tek"];

/// The professions by their number (the stat's values 1 to 15; 13 is unused), in this client's words (the game's
/// texts 2004 name them where they are at hand).
pub const PROFESSIONS: [&str; 15] = [
    "Soldier",
    "Martial Artist",
    "Engineer",
    "Fixer",
    "Agent",
    "Adventurer",
    "Trader",
    "Bureaucrat",
    "Enforcer",
    "Doctor",
    "Nano-Technician",
    "Meta-Physicist",
    "",
    "Keeper",
    "Shade",
];

/// The places, by their number.
pub const LOCATIONS: [&str; 4] = ["this playfield", "anywhere", "Rubi-Ka", "Shadowlands"];

/// The "any" entries' numbers in the side's and the profession's drop-downs, and the place chosen first.
pub const ANY_SIDE: i32 = 7;
pub const ANY_PROFESSION: i32 = 16;
pub const FIRST_LOCATION: i32 = 2;

/// The time Search rests after a search, and the time a change of the description waits before it is sent
/// (`EventTimer_c::Start(3000000)`, both).
pub const REST: Duration = Duration::from_secs(3);

/// A side's name: the game's text (2005, the side's number), else this client's word.
pub fn side_name(side: i32) -> String {
    let own = usize::try_from(side).ok().and_then(|s| SIDES.get(s)).copied().unwrap_or("");
    crate::feedback::texts().and_then(|t| t.get(2005, side)).map_or_else(|| own.to_string(), str::to_string)
}

/// A profession's name: the game's text (2004, the profession's number), else this client's word.
pub fn profession_name(profession: i32) -> String {
    let own = usize::try_from(profession - 1).ok().and_then(|p| PROFESSIONS.get(p)).copied().unwrap_or("");
    crate::feedback::texts().and_then(|t| t.get(2004, profession)).map_or_else(|| own.to_string(), str::to_string)
}

/// The side drop-down's entries with their numbers, in its order.
pub fn sides() -> Vec<(String, i32)> {
    (0..3).map(|s| (side_name(s), s)).chain([("any".to_string(), ANY_SIDE)]).collect()
}

/// The place drop-down's entries with their numbers, in its order.
pub fn locations() -> Vec<(String, i32)> {
    LOCATIONS.iter().enumerate().map(|(k, l)| (l.to_string(), k as i32)).collect()
}

/// The profession drop-down's entries with their numbers, in its order.
pub fn professions() -> Vec<(String, i32)> {
    (1..16).filter(|p| *p != 13).map(|p| (profession_name(p), p)).chain([(crate::gui::xml::ldb_named(100, "any", "any"), ANY_PROFESSION)]).collect()
}

/// What Search asks for the three choices (their numbers): the side or -1, the profession as a bit or -1, the place.
pub fn query(side: i32, location: i32, profession: i32) -> (i32, i32, u32) {
    (if side == ANY_SIDE { -1 } else { side }, if profession == ANY_PROFESSION { -1 } else { 1 << (profession & 0x1f) }, location as u32)
}

/// A character found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Candidate {
    pub id: u32,
    pub name: String,
    pub level: u32,
    pub playfield: u32,
    pub side: u8,
    pub profession: u8,
    pub description: String,
}

/// What the window asks of the chat server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    /// The character's mark: looking for a team with this description, or not.
    Mark { looking: bool, description: String },
    Search { side: i32, professions: i32, location: u32 },
}

/// What the chat server answered: a character, or the end of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    Candidate(Candidate),
    End,
}

static ASKS: Mutex<Vec<Ask>> = Mutex::new(Vec::new());
static FOUND: Mutex<Vec<Found>> = Mutex::new(Vec::new());
/// Whether the chat server is there to ask (the connection's thread says).
static CONNECTED: AtomicBool = AtomicBool::new(false);

pub fn set_connected(on: bool) {
    CONNECTED.store(on, Ordering::Relaxed);
}

pub fn take_asks() -> Vec<Ask> {
    std::mem::take(&mut *ASKS.lock().unwrap_or_else(|e| e.into_inner()))
}

fn ask(a: Ask) {
    ASKS.lock().unwrap_or_else(|e| e.into_inner()).push(a);
}

/// An answer of the chat server's, as `HandleLFTMessage` hands it on: 0 is a character found, 2 the end of the
/// list (handed on as the character 0, which is what ends the search in the window); any other is dropped.
pub fn found(result: u8, candidate: Candidate) {
    let f = match result {
        0 if candidate.id != 0 => Found::Candidate(candidate),
        0 | 2 => Found::End,
        _ => return,
    };
    FOUND.lock().unwrap_or_else(|e| e.into_inner()).push(f);
}

fn take_found() -> Vec<Found> {
    std::mem::take(&mut *FOUND.lock().unwrap_or_else(|e| e.into_inner()))
}

/// A row's texts: the name, the level, the side, the profession, the playfield and the description.
pub fn row(c: &Candidate, playfield: Option<&str>) -> [String; 6] {
    [c.name.clone(), c.level.to_string(), side_name(c.side as i32), profession_name(c.profession as i32), playfield.unwrap_or("Not found").to_string(), c.description.clone()]
}

pub struct LftWindow {
    pub open: bool,
    /// The character's own mark and description, as set in the window.
    pub looking: bool,
    pub description: String,
    /// The numbers chosen in the side's, the place's and the profession's drop-downs.
    choices: [i32; 3],
    candidates: Vec<Candidate>,
    /// A search's answers are still coming.
    searching: bool,
    searched: Option<Instant>,
    /// When the description was changed and not sent since.
    edited: Option<Instant>,
    window: Option<crate::gui::window::XmlWindow>,
    list: Option<crate::gui::view::Id>,
    keeper: crate::gui::multilist::Keeper,
    /// The rows stand as the candidates do.
    shown: bool,
    /// What the player asked of a chosen character and the interface carries out: a tell window's name.
    pub tell: Option<String>,
}

impl Default for LftWindow {
    fn default() -> LftWindow {
        LftWindow {
            open: false,
            looking: false,
            description: String::new(),
            choices: [ANY_SIDE, FIRST_LOCATION, ANY_PROFESSION],
            candidates: Vec::new(),
            searching: false,
            searched: None,
            edited: None,
            window: None,
            list: None,
            keeper: Default::default(),
            shown: false,
            tell: None,
        }
    }
}

/// The names the three choices are kept under.
const KEPT: [&str; 3] = ["LFTWindowConfig.SelectedSide", "LFTWindowConfig.SelectedLocation", "LFTWindowConfig.SelectedProfession"];

/// Fills a drop-down with `entries` and selects the one numbered `chosen` (the first without it).
fn fill(tree: &mut crate::gui::view::Tree, root: crate::gui::view::Id, name: &str, entries: &[(String, i32)], chosen: i32) {
    if let Some(id) = tree.find(root, name)
        && let Some(d) = tree.control_mut::<crate::gui::dropdown::DropdownMenu>(id)
    {
        d.clear();
        for (label, _) in entries {
            d.append(label);
        }
        d.select(Some(entries.iter().position(|e| e.1 == chosen).unwrap_or(0)));
    }
}

impl LftWindow {
    /// A sample for a headless preview: three characters found.
    pub fn sample() -> LftWindow {
        let mut w = LftWindow { open: true, looking: true, description: "Any team, any place".into(), ..Default::default() };
        for (id, name, level, playfield, side, profession, description) in
            [(1, "Somebody", 150, 655, 2, 10, "Doctor for hire"), (2, "Another", 60, 800, 1, 1, ""), (3, "Athird", 220, 4605, 0, 15, "Inferno missions")]
        {
            w.candidates.push(Candidate { id, name: name.into(), level, playfield, side, profession, description: description.into() });
        }
        w
    }

    /// Whether Search would ask now (FUN_100f0245's conditions).
    fn may_search(&self, now: Instant) -> bool {
        !self.searching && self.searched.is_none_or(|t| now.duration_since(t) >= REST) && CONNECTED.load(Ordering::Relaxed)
    }

    /// Search: the list emptied and the question asked, when it may be.
    fn search(&mut self, now: Instant) -> bool {
        if !self.may_search(now) {
            return false;
        }
        self.candidates.clear();
        self.shown = false;
        self.searching = true;
        self.searched = Some(now);
        let (side, professions, location) = query(self.choices[0], self.choices[1], self.choices[2]);
        ask(Ask::Search { side, professions, location });
        true
    }

    /// Takes in the chat server's answers.
    fn take_in(&mut self, found: Vec<Found>) {
        for f in found {
            match f {
                Found::Candidate(c) => {
                    self.candidates.push(c);
                    self.shown = false;
                }
                Found::End => self.searching = false,
            }
        }
    }

    /// The box or the description as it stands, sent (FUN_100f0ad6).
    fn send_mark(&mut self) {
        self.edited = None;
        ask(Ask::Mark { looking: self.looking, description: self.description.clone() });
    }

    fn load(&mut self, ctx: &egui::Context, old: Option<&crate::gui::window::XmlWindow>) -> bool {
        let title = crate::gui::xml::ldb_named(100, "Team Search", "Team Search");
        let Some(mut w) = crate::gui::window::XmlWindow::load(ctx, "LFT", &title, "LFTView.xml") else { return false };
        w.tree.measure = crate::gui::font::Measure { ctx: Some(ctx.clone()) };
        // (`Rect(200, 180, 850, 700)`)
        w.default_size = egui::vec2(650.0, 520.0);
        let root = w.root;
        let Some(view) = w.tree.find(root, "CandidateView") else { return false };
        for (k, kept) in KEPT.iter().enumerate() {
            if let Some(n) = crate::layout::tab(kept) {
                self.choices[k] = n as i32;
            }
        }
        fill(&mut w.tree, root, "Side", &sides(), self.choices[0]);
        fill(&mut w.tree, root, "Location", &locations(), self.choices[1]);
        fill(&mut w.tree, root, "Profession", &professions(), self.choices[2]);
        use crate::gui::multilist;
        let list = multilist::create(&mut w.tree, "Candidates");
        // (the labels: "Name", "Location" and "Description" of the texts 100, the stats' names 54, 33 and 60 of 2003;
        // every column may be resized, moved and sorted by)
        let named = |name: &str| crate::gui::xml::ldb_named(100, name, name);
        let stat = |n: i32, own: &str| crate::feedback::texts().and_then(|t| t.get(2003, n)).map_or_else(|| own.to_string(), str::to_string);
        for (id, label, width) in
            [(0, named("Name"), 120.0), (1, stat(54, "Level"), 30.0), (2, stat(33, "Side"), 50.0), (3, stat(60, "Profession"), 60.0), (4, named("Location"), 180.0), (5, named("Description"), 180.0)]
        {
            multilist::add_column(&mut w.tree, list, id, &label, width, 0xe);
        }
        // (the view's `LayoutNode`: the list over all of it)
        w.tree.get_mut(view).layout = crate::gui::view::Layout::Base;
        w.tree.add_child(view, list);
        if let Some(id) = w.tree.find(root, "LFT") {
            crate::gui::controls::CheckBox::set(&mut w.tree, id, self.looking);
        }
        if let Some(id) = w.tree.find(root, "Description") {
            crate::gui::textinput::set_text(&mut w.tree, id, &self.description);
        }
        if let Some(old) = old {
            w.carry_from(old);
        }
        self.window = Some(w);
        self.list = Some(list);
        self.keeper = Default::default();
        self.shown = false;
        true
    }

    pub fn show(&mut self, ctx: &egui::Context, palette: &Palette) {
        let now = Instant::now();
        // (the answers are taken whether the window is open or not, so none is left for a later search)
        let found = take_found();
        if !self.open {
            // (the window's timers go with it: a change of the description not yet sent is not)
            (self.window, self.list, self.edited, self.searching) = (None, None, None, false);
            return;
        }
        self.take_in(found);
        // (made from another skin: the theme or the skin folder was switched)
        let old = self.window.take_if(|w| w.stale());
        if self.window.is_none() && !self.load(ctx, old.as_ref()) {
            self.open = false;
            return;
        }
        let (Some(w), Some(list)) = (self.window.as_mut(), self.list) else { return };
        use crate::gui::multilist;
        self.keeper.before("LFTWindowConfig", &mut w.tree, list, None);
        if !self.shown {
            let names = crate::net::playfield_names();
            let items = self
                .candidates
                .iter()
                .map(|c| {
                    let texts = row(c, names.and_then(|n| n.get(&c.playfield)).map(String::as_str));
                    let mut keys: Vec<(i32, String)> = texts.iter().enumerate().map(|(k, t)| (k as i32, t.to_lowercase())).collect();
                    keys[1].1 = format!("{:05}", c.level);
                    multilist::Item { id: c.id as i64, cells: texts.iter().enumerate().map(|(k, t)| (k as i32, multilist::CellView::Text(t.clone()))).collect(), keys, ..Default::default() }
                })
                .collect();
            multilist::set_items(&mut w.tree, list, items);
            self.shown = true;
        }
        // (Invite: for one who leads a team or is in none)
        let may_invite = crate::team::with(|t| t.leads() || t.members.is_empty());
        let root = w.root;
        if let Some(id) = w.tree.find(root, "Invite") {
            w.tree.get_mut(id).enabled = may_invite;
        }
        let signals = w.show(ctx, palette);
        // (the list's clicks come among the signals `show` handed back: they are put back for the list to read)
        w.tree.signals = signals;
        for (_, id, _) in multilist::take_signals(&mut w.tree) {
            multilist::select(&mut w.tree, list, Some(id));
        }
        let chosen = multilist::selected(&w.tree, list).and_then(|id| self.candidates.iter().find(|c| c.id as i64 == id).cloned());
        let (mut search, mut mark) = (false, false);
        for (id, signal) in std::mem::take(&mut w.tree.signals) {
            use crate::gui::host::Signal;
            let name = w.tree.get(id).name.clone();
            match (name.as_str(), signal) {
                ("Search", Signal::Clicked) => search = true,
                ("Invite", Signal::Clicked) => {
                    if let Some(c) = chosen.as_ref().filter(|_| may_invite) {
                        crate::team::send(crate::team::Command::Ask(c.id, c.name.clone()));
                    }
                }
                ("Tell", Signal::Clicked) => self.tell = chosen.as_ref().map(|c| c.name.clone()),
                ("LFT", Signal::Toggled(on)) => {
                    self.looking = on;
                    mark = true;
                }
                ("Description", Signal::Edited) => {
                    if let Some(t) = crate::gui::textinput::text(&w.tree, id) {
                        self.description = t.to_string();
                    }
                    self.edited.get_or_insert(now);
                }
                (which @ ("Side" | "Location" | "Profession"), Signal::Selected(k)) => {
                    let (slot, entries) = match which {
                        "Side" => (0, sides()),
                        "Location" => (1, locations()),
                        _ => (2, professions()),
                    };
                    if let Some(e) = usize::try_from(k).ok().and_then(|k| entries.get(k)) {
                        self.choices[slot] = e.1;
                        crate::layout::set_tab(KEPT[slot], e.1 as usize);
                    }
                }
                _ => {}
            }
        }
        self.keeper.after("LFTWindowConfig", &w.tree, list, true);
        self.open = w.open;
        if search {
            self.search(now);
        }
        if mark || self.edited.is_some_and(|t| now.duration_since(t) >= REST) {
            self.send_mark();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The requests and answers are the process's: the tests that use them run one at a time.
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

    /// `MAO_GAME`: the game's `LFTView.xml` has the drop-downs, the buttons, the box and the description.
    #[test]
    fn the_skin_has_the_lft_view() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let dir = std::path::Path::new(&game).join("cd_image/gui/Default");
        let (mut tree, root) = crate::gui::load_view(&[dir], "LFTView.xml", "").unwrap();
        for name in ["Side", "Location", "Profession", "Search", "CandidateView", "Invite", "Tell", "LFT", "Description"] {
            assert!(tree.find(root, name).is_some(), "{name}");
        }
        fill(&mut tree, root, "Side", &[("Neutral".into(), 0), ("Clan".into(), 1), ("Omni-Tek".into(), 2), ("any".into(), ANY_SIDE)], ANY_SIDE);
        let id = tree.find(root, "Side").unwrap();
        assert_eq!(tree.control::<crate::gui::dropdown::DropdownMenu>(id).unwrap().current_text(), "any");
    }

    #[test]
    fn the_professions_are_numbered_as_the_stat_is() {
        assert_eq!(PROFESSIONS[6 - 1], "Adventurer");
        assert_eq!(PROFESSIONS[15 - 1], "Shade");
        assert_eq!(PROFESSIONS[13 - 1], "");
        // (the drop-down: fourteen professions, 13 left out, and "any" last)
        let p = professions();
        assert_eq!((p.len(), p[11].1, p[12].1, p[14].1), (15, 12, 14, ANY_PROFESSION));
        assert_eq!(locations().iter().map(|l| l.1).collect::<Vec<_>>(), [0, 1, 2, 3]);
        assert_eq!(sides().iter().map(|s| s.1).collect::<Vec<_>>(), [0, 1, 2, ANY_SIDE]);
    }

    #[test]
    fn search_asks_as_the_original_does() {
        // (any side, Rubi-Ka, any profession: what the window opens with)
        assert_eq!(query(ANY_SIDE, FIRST_LOCATION, ANY_PROFESSION), (-1, -1, 2));
        // (a clan doctor in this playfield: the profession as its bit)
        assert_eq!(query(1, 0, 10), (1, 1 << 10, 0));
    }

    #[test]
    fn a_search_rests_until_its_list_has_ended_and_three_seconds_are_over() {
        let _guard = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let _ = (take_asks(), take_found());
        let mut w = LftWindow::default();
        let t = Instant::now();
        // (no chat server: nothing is asked)
        set_connected(false);
        assert!(!w.search(t));
        set_connected(true);
        assert!(w.search(t));
        assert_eq!(take_asks(), [Ask::Search { side: -1, professions: -1, location: 2 }]);
        // (the answers still coming; then the rest's three seconds)
        assert!(!w.search(t + REST));
        found(0, Candidate { id: 7, name: "Abc".into(), level: 220, playfield: 655, side: 2, profession: 10, description: "ho".into() });
        found(1, Candidate { id: 8, ..Default::default() });
        found(2, Candidate::default());
        w.take_in(take_found());
        assert_eq!((w.candidates.len(), w.searching), (1, false));
        assert!(!w.search(t + Duration::from_secs(2)));
        assert!(w.search(t + REST) && w.candidates.is_empty());
        set_connected(false);
        let _ = take_asks();
    }

    #[test]
    fn a_row_names_the_side_the_profession_and_the_playfield() {
        let c = Candidate { id: 7, name: "Abc".into(), level: 220, playfield: 655, side: 2, profession: 10, description: "ho".into() };
        let r = row(&c, None);
        assert_eq!((r[0].as_str(), r[1].as_str(), r[4].as_str(), r[5].as_str()), ("Abc", "220", "Not found", "ho"));
        assert_eq!(row(&c, Some("A place"))[4], "A place");
        if crate::feedback::texts().is_none() {
            assert_eq!((r[2].as_str(), r[3].as_str()), ("Omni-Tek", "Doctor"));
        }
    }

    #[test]
    fn the_mark_is_sent_with_the_description() {
        let _guard = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let _ = take_asks();
        let mut w = LftWindow { looking: true, description: "Anything".into(), ..Default::default() };
        w.edited = Some(Instant::now());
        w.send_mark();
        assert_eq!(take_asks(), [Ask::Mark { looking: true, description: "Anything".into() }]);
        assert!(w.edited.is_none());
    }
}
