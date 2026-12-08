//! Bag rules: this client's own tool that puts new items into the bags the player chose for them.
//!
//! The original client has nothing of the kind. GUI.dll's inventory (`InventoryViewBase_c`, its pick-up and drop handlers
//! FUN_100cc6e8 / FUN_100cc855) only moves an item into a bag when the player lets it go over the bag's open window, and
//! every item the server gives (`AddTemplate`, an item taken from a corpse, the overflow's) lands in the inventory's first
//! free place (`N3Msg_MoveItemToInventory(item, 1, 0x6f)`, Gamecode 0x10027bac). Neither the GUI's nor the account's or
//! character's preferences (`LoginPrefs.xml`, `CharPrefs.xml`) have any rule for where an item goes; the window menu's
//! `AutoArrange` (FUN_10041637) only orders the cells of one container. See `docs/INVENTORY_ORIGINAL.md`.
//!
//! So this is one of the client's own tools, like the damage meter and the item finder (`extras.rs`), and it sends only
//! what a player's hand sends: the move of an inventory item into an own bag is `ClientContainerAddItem` (`1f4d5f7e`,
//! `n3::container_add_item`, Gamecode's `N3Msg_ContainerAddItem` 0x10028433), the message the bag's window sends when an
//! item is let go over it. The original sends it only for a container whose list it holds (`N3Msg_GetContainerInventoryList`
//! not null), that is a bag that was opened; a bag not looked into yet is first used quietly, as the item finder's "Look into
//! my bags" does (`itemindex.rs`, its window stays shut), and the item goes in once the bag's list has come.
//!
//! A rule names a bag (by its container identity, `(0xc749, instance)`, the same identity `backpacks.ini` keeps a bag's name
//! by) and what goes into it: a part of the item's name, a list of whole names, or a kind (weapons, armour, implants and
//! spirits, nano crystals, tradeskill materials). The first rule that matches an item decides. The rules are the
//! character's: `bagrules.ini` in the character's folder (`charprefs.rs`; a bag is one character's, so nothing is seeded
//! from a shared copy).
//!
//! What counts as new: an item the server gives (`AddTemplate`: bought, a reward, an NPC's hand-over), one taken from a
//! corpse or a chest, one out of the overflow, and one that appears in a full list of the inventory the server sends
//! (`InventoryUpdate` with handle 0x68). Items the player moves by hand (out of a bag, out of the bank, taken off) are not
//! new and stay where they were put. An item that joins a stack already in the inventory has no place of its own and
//! stays. "Sort now" puts every inventory item that a rule matches into its bag.
//!
//! The window has a second page for the bank rules (`bankrules.rs`), made the same way; while the bank is open they are
//! asked before these.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::theme::Palette;

/// The places of an own backpack (GUI.dll FUN_100ce55d: `SetMaxItemCount(21)` for a backpack's view).
pub const BAG_PLACES: usize = 21;

/// The character's file of rules.
pub const FILE: &str = "bagrules.ini";

/// The event of an item's spells that runs when it is used.
const USE_EVENT: u32 = 0;
/// `UploadNano`: the spell a nano crystal's use runs (the crystal 287047, "Nano Crystal (Composite Utility Expertise)",
/// has it with the nano's template in stat 39).
const UPLOAD_NANO: u32 = 53019;

/// A kind of item a rule can name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Weapon,
    Armor,
    Implant,
    NanoCrystal,
    Tradeskill,
}

impl Kind {
    pub const ALL: [Kind; 5] = [Kind::Weapon, Kind::Armor, Kind::Implant, Kind::NanoCrystal, Kind::Tradeskill];

    /// The word the file keeps.
    pub fn word(self) -> &'static str {
        match self {
            Kind::Weapon => "weapon",
            Kind::Armor => "armor",
            Kind::Implant => "implant",
            Kind::NanoCrystal => "nano",
            Kind::Tradeskill => "tradeskill",
        }
    }

    /// The name the window shows.
    pub fn label(self) -> &'static str {
        match self {
            Kind::Weapon => "Weapons",
            Kind::Armor => "Armor",
            Kind::Implant => "Implants and spirits",
            Kind::NanoCrystal => "Nano crystals",
            Kind::Tradeskill => "Tradeskill materials",
        }
    }

    fn from_word(word: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.word().eq_ignore_ascii_case(word.trim()))
    }
}

/// What a rule takes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Match {
    /// The item's name holds this (any case).
    Name(String),
    /// The item's name is one of these (any case).
    Names(Vec<String>),
    Kind(Kind),
}

impl Match {
    pub fn matches(&self, item: &Facts) -> bool {
        let name = item.name.trim().to_lowercase();
        match self {
            Match::Name(part) => {
                let part = part.trim().to_lowercase();
                !part.is_empty() && name.contains(&part)
            }
            Match::Names(names) => names.iter().any(|n| !n.trim().is_empty() && n.trim().to_lowercase() == name),
            Match::Kind(kind) => item.kind() == Some(*kind),
        }
    }

    /// How the window says it.
    pub fn describe(&self) -> String {
        match self {
            Match::Name(part) => format!("Names with \"{}\"", part.trim()),
            Match::Names(names) => match names.len() {
                1 => format!("\"{}\"", names[0]),
                n => format!("{n} names: {}", names.join(", ")),
            },
            Match::Kind(kind) => kind.label().to_string(),
        }
    }
}

/// A rule: what goes into which bag (the bag's container identity).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    pub bag: (u32, u32),
    pub what: Match,
}

/// The character's rules: whether new items are put away at all, the rules in their order (the first that matches decides)
/// and the bags' names as they were when a rule was made (to say which one is missing).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rules {
    pub on: bool,
    pub rules: Vec<Rule>,
    pub labels: BTreeMap<(u32, u32), String>,
}

impl Default for Rules {
    fn default() -> Rules {
        Rules { on: true, rules: Vec::new(), labels: BTreeMap::new() }
    }
}

impl Rules {
    /// The bag the first matching rule names.
    pub fn bag_for(&self, item: &Facts) -> Option<(u32, u32)> {
        self.rules.iter().find(|r| r.what.matches(item)).map(|r| r.bag)
    }

    /// A bag's name as kept with the rules.
    pub fn label(&self, bag: (u32, u32)) -> String {
        self.labels.get(&bag).cloned().unwrap_or_else(|| format!("bag #{:x}", bag.1))
    }

    /// The file's text: `on 1`, a `bag <type> <instance> <name>` line for each bag named, a `rule <type> <instance> <how>
    /// <what>` line for each rule in its order (`how` is `name`, `names`, names apart by `;`, or `kind`).
    pub fn to_text(&self) -> String {
        let mut text = String::from("# This client's item rules (bagrules.rs, bankrules.rs): items that match a rule go into its bag or the bank.\n");
        text += &format!("on {}\n", u8::from(self.on));
        let used: std::collections::BTreeSet<(u32, u32)> = self.rules.iter().map(|r| r.bag).collect();
        for (bag, name) in self.labels.iter().filter(|(b, _)| used.contains(b)) {
            text += &format!("bag {:x} {:x} {}\n", bag.0, bag.1, one_line(name));
        }
        for rule in &self.rules {
            let (how, what) = match &rule.what {
                Match::Name(part) => ("name", one_line(part)),
                Match::Names(names) => ("names", names.iter().map(|n| one_line(n).replace(';', ",")).collect::<Vec<_>>().join(";")),
                Match::Kind(kind) => ("kind", kind.word().to_string()),
            };
            text += &format!("rule {:x} {:x} {how} {what}\n", rule.bag.0, rule.bag.1);
        }
        text
    }

    /// The rules a file holds; lines that make no sense are left out.
    pub fn from_text(text: &str) -> Rules {
        let mut rules = Rules::default();
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
            let bag = |rest: &str| -> Option<((u32, u32), String)> {
                let mut parts = rest.trim_start().splitn(3, ' ');
                let kind = u32::from_str_radix(parts.next()?, 16).ok()?;
                let instance = u32::from_str_radix(parts.next()?, 16).ok()?;
                Some(((kind, instance), parts.next().unwrap_or("").trim().to_string()))
            };
            match word {
                "on" => rules.on = rest.trim() != "0",
                "bag" => {
                    if let Some((identity, name)) = bag(rest).filter(|(_, n)| !n.is_empty()) {
                        rules.labels.insert(identity, name);
                    }
                }
                "rule" => {
                    let Some((identity, tail)) = bag(rest) else { continue };
                    let (how, what) = tail.split_once(' ').unwrap_or((tail.as_str(), ""));
                    let what = match how {
                        "name" if !what.trim().is_empty() => Match::Name(what.trim().to_string()),
                        "names" => {
                            let names = split_names(what);
                            if names.is_empty() {
                                continue;
                            }
                            Match::Names(names)
                        }
                        "kind" => match Kind::from_word(what) {
                            Some(kind) => Match::Kind(kind),
                            None => continue,
                        },
                        _ => continue,
                    };
                    rules.rules.push(Rule { bag: identity, what });
                }
                _ => {}
            }
        }
        rules
    }
}

/// Names apart by `;` or line ends, trimmed, the empty ones out.
pub fn split_names(text: &str) -> Vec<String> {
    text.split([';', '\n']).map(str::trim).filter(|n| !n.is_empty()).map(str::to_string).collect()
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What a rule looks at of an item: its name, its class (stat 76: 1 weapons, 2 armour, 3 implants, 5 spirits, as GUI.dll's
/// info page FUN_10038f6b tells them apart), whether it is a nano crystal (its use uploads a nano) and whether its
/// description speaks of tradeskills.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    pub name: String,
    pub class: u32,
    pub nano_crystal: bool,
    pub tradeskill: bool,
}

/// The words of a description that make an item of no other kind a tradeskill material. Narrower than the tradeskill
/// guide's (`mao_formats::crafting::speaks_of_making`), which also takes "use this" and "upgrade": those are the stims' and
/// the kits' words too; and "combine" alone is the stims' "combined First-Aid and Spirit-Aid Machinery".
const TRADESKILL_WORDS: &[&str] = &["tradeskill", "trade skill", "combine with", "combined with", "combine it", "combine this", "combining", "assemble", "refine", "to create", "to make", "will make", "can be made into", "used in the making", "used to make", "used to create"];

impl Facts {
    /// An item template's facts (`mao_formats::item::TEMPLATE` data).
    pub fn of_template(data: &[u8]) -> Option<Facts> {
        let item = mao_formats::item::Item::parse(data)?;
        let nano_crystal = mao_formats::spell::lists(data).iter().any(|(event, spells)| *event == USE_EVENT && spells.iter().any(|s| s.kind == UPLOAD_NANO));
        let description = mao_formats::crafting::plain(&item.description).to_lowercase();
        let tradeskill = TRADESKILL_WORDS.iter().any(|w| description.contains(w));
        Some(Facts { class: item.stat(76).unwrap_or(0), name: item.name, nano_crystal, tradeskill })
    }

    /// The item's kind, the first that fits: its class, then a nano crystal, then a tradeskill material (of no class).
    pub fn kind(&self) -> Option<Kind> {
        match self.class {
            1 => Some(Kind::Weapon),
            2 => Some(Kind::Armor),
            3 | 5 => Some(Kind::Implant),
            _ if self.nano_crystal => Some(Kind::NanoCrystal),
            0 if self.tradeskill => Some(Kind::Tradeskill),
            _ => None,
        }
    }
}

/// An own bag in the inventory as the planner sees it: its container identity, its inventory place, and how many items it
/// holds when its list is known (`None`: not looked into since the last zoning).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bag {
    pub identity: (u32, u32),
    pub place: u32,
    pub held: Option<usize>,
}

/// What to do with an item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// No rule takes it.
    Stay,
    /// Send `ContainerAddItem` of the item at `place` into `bag`.
    Move { place: u32, bag: (u32, u32) },
    /// Use the bag at `place` quietly first, to learn what is in it; then ask again.
    Open { place: u32, bag: (u32, u32) },
    /// The bag has no free place.
    Full { bag: (u32, u32) },
    /// The bag is not in the inventory.
    Missing { bag: (u32, u32) },
}

/// What to do with the item at `place` with `facts`: the bags carried, and how many items were sent to each and not yet
/// answered (they take places the bag's list does not show yet).
pub fn step(rules: &Rules, facts: &Facts, place: u32, bags: &[Bag], on_the_way: &BTreeMap<(u32, u32), usize>) -> Step {
    let Some(wanted) = rules.bag_for(facts) else { return Step::Stay };
    let Some(bag) = bags.iter().find(|b| b.identity == wanted) else { return Step::Missing { bag: wanted } };
    match bag.held {
        None => Step::Open { place: bag.place, bag: wanted },
        Some(held) if held + on_the_way.get(&wanted).copied().unwrap_or(0) >= BAG_PLACES => Step::Full { bag: wanted },
        Some(_) => Step::Move { place, bag: wanted },
    }
}

/// Rules as the character has them (both the interface and the game loop read them), and the character they are of: the
/// bag rules' here, the bank rules' in `bankrules.rs`.
pub type Kept = Mutex<Option<(Option<u32>, Rules)>>;

static RULES: Kept = Mutex::new(None);

/// The character's rules of `file`: read from it the first time they are asked for that character.
pub fn kept_rules(kept: &Kept, file: &str) -> Rules {
    let character = crate::charprefs::character();
    let mut kept = kept.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, rules)) = kept.as_ref().filter(|(of, _)| *of == character) {
        return rules.clone();
    }
    let rules = if crate::charprefs::detached() || character.is_none() {
        Rules::default()
    } else {
        std::fs::read_to_string(crate::charprefs::file(file)).map(|t| Rules::from_text(&t)).unwrap_or_default()
    };
    *kept = Some((character, rules.clone()));
    rules
}

/// Rules changed in the window: kept, and written to the character's `file`.
pub fn keep_rules(kept: &Kept, file: &str, rules: Rules) {
    let character = crate::charprefs::character();
    if !crate::charprefs::detached() && character.is_some() {
        let path = crate::charprefs::file(file);
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = std::fs::write(&path, rules.to_text()) {
            eprintln!("item rules: could not write {}: {e}", path.display());
        }
    }
    *kept.lock().unwrap_or_else(|e| e.into_inner()) = Some((character, rules));
}

/// The character's bag rules.
pub fn current() -> Rules {
    kept_rules(&RULES, FILE)
}

/// The bag rules changed in the window: kept, and written to the character's file.
pub fn set(rules: Rules) {
    keep_rules(&RULES, FILE, rules);
}

static SORT: AtomicBool = AtomicBool::new(false);
static OPEN: AtomicBool = AtomicBool::new(false);

/// "Sort now": the game loop puts away what is in the inventory.
pub fn ask_sort() {
    SORT.store(true, Ordering::Relaxed);
}

/// Whether "Sort now" was asked for since the last time (the game loop's side).
pub fn take_sort() -> bool {
    SORT.swap(false, Ordering::Relaxed)
}

/// Opens the window (the inventory window's menu).
pub fn ask_open() {
    OPEN.store(true, Ordering::Relaxed);
}

/// A bag as the window lists it: its identity, name and what is known to be in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BagView {
    pub identity: (u32, u32),
    pub name: String,
    pub held: Option<usize>,
}

static BAGS: Mutex<Vec<BagView>> = Mutex::new(Vec::new());

/// The bags carried now (the game loop tells them when the inventory changes).
pub fn set_bags(bags: Vec<BagView>) {
    *BAGS.lock().unwrap_or_else(|e| e.into_inner()) = bags;
}

pub fn bags() -> Vec<BagView> {
    BAGS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Rules and bags for a picture (`MAO_UI_PREVIEW=bagrules`): two bags carried (a new character's survival pack and one
/// the player named), three rules, the last for a bag that is gone.
pub fn sample() -> (Rules, Vec<BagView>) {
    let (pack, named, gone) = ((0xc749, 0xbbe634a), (0xc749, 0xbbe634b), (0xc749, 0xbbe6340));
    let mut rules = Rules::default();
    rules.labels.insert(gone, "Old bag".to_string());
    rules.rules = vec![
        Rule { bag: named, what: Match::Kind(Kind::NanoCrystal) },
        Rule { bag: pack, what: Match::Names(vec!["Scrap of Notum".into(), "Pure Notum".into()]) },
        Rule { bag: gone, what: Match::Kind(Kind::Tradeskill) },
    ];
    let bags = vec![BagView { identity: pack, name: "Colonist Survival Pack".into(), held: Some(4) }, BagView { identity: named, name: "Nanos".into(), held: None }];
    (rules, bags)
}

/// The kinds of rule the window offers, in its list: a part of the name, a list of names, then the kinds.
const HOW: [&str; 7] = ["Name contains", "Names (one a line)", "Weapons", "Armor", "Implants and spirits", "Nano crystals", "Tradeskill materials"];

/// The window's pages: the bag rules and the bank rules (`bankrules.rs`), made the same way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Bags,
    Bank,
}

/// The window (`/bagrules` and the inventory window's menu at its bag page, `/bankrules` and the bank window's menu at its
/// bank page).
#[derive(Default)]
pub struct RulesWindow {
    pub open: bool,
    pub page: Page,
    /// The rule being made: how (an index of `HOW`), its text, its bag.
    how: usize,
    text: String,
    bag: Option<(u32, u32)>,
    /// The rule chosen in the list.
    chosen: Option<usize>,
    /// A picture's rules and bags, instead of the character's.
    pub preview: Option<(Rules, Vec<BagView>)>,
    /// A picture's bank rules and bank (`MAO_UI_PREVIEW=bankrules`).
    pub preview_bank: Option<(Rules, Option<usize>)>,
}

impl RulesWindow {
    pub fn show(&mut self, ctx: &egui::Context, palette: &Palette) {
        if OPEN.swap(false, Ordering::Relaxed) {
            self.open = true;
            self.set_page(Page::Bags);
        }
        if crate::bankrules::take_open() {
            self.open = true;
            self.set_page(Page::Bank);
        }
        if !self.open {
            return;
        }
        let text_colour = egui::Color32::from_rgb(palette.text[0], palette.text[1], palette.text[2]);
        let accent = egui::Color32::from_rgb(palette.accent[0], palette.accent[1], palette.accent[2]);
        let bank_page = self.page == Page::Bank;
        let (mut rules, bags) = match (&self.preview, bank_page) {
            (Some((r, b)), false) => (r.clone(), b.clone()),
            (None, false) => (current(), bags()),
            (_, true) => (self.preview_bank.as_ref().map_or_else(crate::bankrules::current, |(r, _)| r.clone()), self.preview.as_ref().map_or_else(bags, |(_, b)| b.clone())),
        };
        let bank = self.preview_bank.as_ref().map_or_else(crate::bankrules::bank, |(_, b)| *b);
        let before = rules.clone();
        let mut is_open = self.open;
        let (mut sort, mut deposit) = (false, false);
        let mut page = self.page;
        crate::chrome::window(ctx, palette, "Bag rules", "Bag and bank rules", &mut is_open, |w| w.resizable(true).default_size(egui::vec2(460.0, 400.0)).min_size(egui::vec2(340.0, 260.0)).default_pos(crate::layout::pos("Bag rules", egui::pos2(160.0, 140.0))), |ui| {
            let mut tab = usize::from(page == Page::Bank);
            crate::chrome::tab_view(ui, palette, &["Bags", "Bank"], &mut tab, |ui, _| {
                if bank_page {
                    crate::chrome::checkbox(ui, palette, &mut rules.on, "Put items into the bank while it is open").on_hover_text("While the bank is open, new items (loot, purchases, rewards) that match a rule go into it before any bag rule is asked.");
                    let state = match bank {
                        Some(held) => format!("The bank is open: {held}/{} places taken.", crate::bankrules::bank_places()),
                        None => "The bank is not open: these rules wait for it.".to_string(),
                    };
                    ui.label(egui::RichText::new(format!("{state} A full bank is said in the chat, and the item stays in the inventory.")).small().color(text_colour));
                } else {
                    crate::chrome::checkbox(ui, palette, &mut rules.on, "Put new items into their bags").on_hover_text("Loot, purchases, rewards and items handed over that match a rule go into its bag as they come.");
                    ui.label(egui::RichText::new("The first rule that matches an item decides. A full or missing bag is said in the chat, and the item stays in the inventory.").small().color(text_colour));
                }
                ui.separator();
                let name_of = |bag: (u32, u32)| bags.iter().find(|b| b.identity == bag).map(|b| b.name.clone());
                let room = (ui.available_height() - 170.0).max(60.0);
                let count = rules.rules.len();
                if self.chosen.is_some_and(|i| i >= count) {
                    self.chosen = None;
                }
                crate::chrome::scroll(ui, palette, egui::ScrollArea::vertical().id_salt(if bank_page { "bank-rules" } else { "bag-rules" }).max_height(room).auto_shrink([false, true]), |ui| {
                    if rules.rules.is_empty() {
                        ui.label(egui::RichText::new("No rules yet: make one below.").color(text_colour));
                    }
                    // (a rule is chosen by a click, for the buttons under the list)
                    for (i, rule) in rules.rules.iter().enumerate() {
                        let (bag, colour) = match name_of(rule.bag) {
                            _ if bank_page => ("the bank".to_string(), accent),
                            Some(name) => (name, accent),
                            None => (format!("{} (not carried)", rules.label(rule.bag)), egui::Color32::from_rgb(220, 120, 100)),
                        };
                        let line = egui::RichText::new(format!("{}. {} into {bag}", i + 1, rule.what.describe())).color(colour);
                        if ui.add(egui::Button::selectable(self.chosen == Some(i), line).wrap_mode(egui::TextWrapMode::Wrap)).clicked() {
                            self.chosen = if self.chosen == Some(i) { None } else { Some(i) };
                        }
                    }
                });
                ui.horizontal(|ui| {
                    let chosen = self.chosen;
                    if crate::chrome::button(ui, palette, "Up", chosen.is_some_and(|i| i > 0)).clicked()
                        && let Some(i) = chosen
                    {
                        rules.rules.swap(i, i - 1);
                        self.chosen = Some(i - 1);
                    }
                    if crate::chrome::button(ui, palette, "Down", chosen.is_some_and(|i| i + 1 < count)).clicked()
                        && let Some(i) = chosen
                    {
                        rules.rules.swap(i, i + 1);
                        self.chosen = Some(i + 1);
                    }
                    if crate::chrome::button(ui, palette, "Delete", chosen.is_some()).clicked()
                        && let Some(i) = chosen
                    {
                        rules.rules.remove(i);
                        self.chosen = None;
                    }
                });
                ui.separator();
                // (a new rule: how, its text when it has one, the bag or the bank)
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt("bag-rule-how").selected_text(HOW[self.how.min(HOW.len() - 1)]).width(150.0).show_ui(ui, |ui| {
                        for (i, how) in HOW.iter().enumerate() {
                            ui.selectable_value(&mut self.how, i, *how);
                        }
                    });
                    if bank_page {
                        ui.label(egui::RichText::new("into the bank").color(text_colour));
                        return;
                    }
                    ui.label(egui::RichText::new("into").color(text_colour));
                    if self.bag.is_none_or(|b| !bags.iter().any(|v| v.identity == b)) {
                        self.bag = bags.first().map(|b| b.identity);
                    }
                    let shown = self.bag.and_then(name_of).unwrap_or_else(|| "no bag carried".to_string());
                    egui::ComboBox::from_id_salt("bag-rule-bag").selected_text(shown).width(160.0).show_ui(ui, |ui| {
                        for bag in &bags {
                            let held = bag.held.map_or_else(|| "not looked into".to_string(), |n| format!("{n}/{BAG_PLACES}"));
                            ui.selectable_value(&mut self.bag, Some(bag.identity), format!("{} ({held})", bag.name));
                        }
                    });
                });
                let wanted = match self.how {
                    0 => Some(Match::Name(self.text.trim().to_string())).filter(|_| !self.text.trim().is_empty()),
                    1 => Some(split_names(&self.text)).filter(|n| !n.is_empty()).map(Match::Names),
                    k => Kind::ALL.get(k - 2).map(|k| Match::Kind(*k)),
                };
                if self.how <= 1 {
                    let edit = if self.how == 0 { egui::TextEdit::singleline(&mut self.text).hint_text("part of a name, e.g. notum") } else { egui::TextEdit::multiline(&mut self.text).desired_rows(3).hint_text("Scrap of Notum\nPure Notum") };
                    crate::chrome::text_edit(ui, palette, edit.desired_width(ui.available_width() - 8.0));
                }
                let target = if bank_page { Some(crate::bankrules::BANK_TARGET) } else { self.bag };
                ui.horizontal(|ui| {
                    if crate::chrome::button(ui, palette, "Add rule", wanted.is_some() && target.is_some()).clicked()
                        && let (Some(what), Some(bag)) = (wanted.clone(), target)
                    {
                        if let Some(name) = name_of(bag).filter(|_| !bank_page) {
                            rules.labels.insert(bag, name);
                        }
                        rules.rules.push(Rule { bag, what });
                        self.text.clear();
                    }
                    if bank_page {
                        let can = !rules.rules.is_empty() && bank.is_some();
                        if crate::chrome::button(ui, palette, "Deposit now", can).on_hover_text("Puts the items already in the inventory that a rule matches into the open bank, one after the other.").clicked() {
                            deposit = true;
                        }
                    } else {
                        let can_sort = !rules.rules.is_empty() && !bags.is_empty();
                        if crate::chrome::button(ui, palette, "Sort now", can_sort).on_hover_text("Puts the items already in the inventory that a rule matches into their bags, one after the other.").clicked() {
                            sort = true;
                        }
                    }
                });
            });
            page = if tab == 1 { Page::Bank } else { Page::Bags };
        });
        self.open = is_open;
        if rules != before {
            match (bank_page, &mut self.preview, &mut self.preview_bank) {
                (false, Some((kept, _)), _) => *kept = rules,
                (false, None, _) => set(rules),
                (true, _, Some((kept, _))) => *kept = rules,
                (true, _, None) => crate::bankrules::set(rules),
            }
        }
        if page != self.page {
            self.set_page(page);
        }
        let previewing = self.preview.is_some() || self.preview_bank.is_some();
        if sort && !previewing {
            ask_sort();
        }
        if deposit && !previewing {
            crate::bankrules::ask_deposit();
        }
    }

    /// Another page: the rule chosen in the list is of the other one.
    pub fn set_page(&mut self, page: Page) {
        if page != self.page {
            self.page = page;
            self.chosen = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(name: &str, class: u32) -> Facts {
        Facts { name: name.to_string(), class, nano_crystal: false, tradeskill: false }
    }

    const LOOT: (u32, u32) = (0xc749, 0xbbe634a);
    const NANOS: (u32, u32) = (0xc749, 0xbbe634b);

    /// A part of a name matches in any case; a list of names matches whole names only; a kind by the class, nano crystals
    /// and tradeskill materials by their own marks.
    #[test]
    fn rules_match_by_name_list_and_kind() {
        let notum = facts("Scrap of Notum", 0);
        assert!(Match::Name("notum".into()).matches(&notum));
        assert!(Match::Name("  NOTUM ".into()).matches(&notum));
        assert!(!Match::Name("  ".into()).matches(&notum));
        assert!(Match::Names(vec!["pure notum".into(), "scrap of notum".into()]).matches(&notum));
        assert!(!Match::Names(vec!["scrap".into()]).matches(&notum));
        assert!(Match::Kind(Kind::Weapon).matches(&facts("Rifle", 1)));
        assert!(Match::Kind(Kind::Armor).matches(&facts("Boots", 2)));
        assert!(Match::Kind(Kind::Implant).matches(&facts("Basic Right Arm Implant", 3)));
        assert!(Match::Kind(Kind::Implant).matches(&facts("Spirit of Defense", 5)));
        assert!(!Match::Kind(Kind::Weapon).matches(&facts("Boots", 2)));
        let crystal = Facts { nano_crystal: true, ..facts("Nano Crystal (Grid Gateway)", 0) };
        assert_eq!(crystal.kind(), Some(Kind::NanoCrystal));
        let gem = Facts { tradeskill: true, ..facts("Gem", 0) };
        assert_eq!(gem.kind(), Some(Kind::Tradeskill));
        // (a weapon whose text speaks of combining is a weapon all the same)
        assert_eq!(Facts { tradeskill: true, ..facts("Rifle", 1) }.kind(), Some(Kind::Weapon));
        assert_eq!(facts("Stim", 0).kind(), None);
    }

    /// The first rule that matches decides.
    #[test]
    fn the_first_matching_rule_decides() {
        let rules = Rules { on: true, rules: vec![Rule { bag: NANOS, what: Match::Name("crystal".into()) }, Rule { bag: LOOT, what: Match::Kind(Kind::NanoCrystal) }], labels: BTreeMap::new() };
        let crystal = Facts { nano_crystal: true, ..facts("Nano Crystal (Grid Gateway)", 0) };
        assert_eq!(rules.bag_for(&crystal), Some(NANOS));
        let other = Facts { nano_crystal: true, ..facts("Uploader", 0) };
        assert_eq!(rules.bag_for(&other), Some(LOOT));
        assert_eq!(rules.bag_for(&facts("Stim", 0)), None);
    }

    /// The file keeps the switch, the bags' names and the rules in their order, and reads back what it wrote; lines it
    /// cannot read are left out.
    #[test]
    fn the_file_round_trips() {
        let mut rules = Rules { on: false, rules: Vec::new(), labels: BTreeMap::new() };
        rules.labels.insert(LOOT, "Loot  bag".into());
        rules.labels.insert(NANOS, "Unused".into());
        rules.rules.push(Rule { bag: LOOT, what: Match::Kind(Kind::Tradeskill) });
        rules.rules.push(Rule { bag: LOOT, what: Match::Name("notum".into()) });
        rules.rules.push(Rule { bag: LOOT, what: Match::Names(vec!["Scrap of Notum".into(), "A; B".into()]) });
        let text = rules.to_text();
        assert!(text.contains("on 0\n") && text.contains("bag c749 bbe634a Loot bag\n") && !text.contains("Unused"));
        assert!(text.contains("rule c749 bbe634a names Scrap of Notum;A, B\n"));
        let back = Rules::from_text(&text);
        assert!(!back.on);
        assert_eq!(back.rules[..2], rules.rules[..2]);
        assert_eq!(back.rules[2].what, Match::Names(vec!["Scrap of Notum".into(), "A, B".into()]));
        assert_eq!(back.label(LOOT), "Loot bag");
        assert_eq!(back.label(NANOS), "bag #bbe634b");
        let odd = Rules::from_text("rule c749 1 kind spoon\nrule zz 1 name x\nrule c749 2 name \nrule c749 3 names ;\nrule c749 4 name gem\n");
        assert_eq!(odd.rules, vec![Rule { bag: (0xc749, 4), what: Match::Name("gem".into()) }]);
        assert!(odd.on);
    }

    /// An item goes into its bag when the bag is carried, looked into and has room (counting what is on its way there);
    /// a bag not looked into is opened first; a full or a missing bag keeps the item where it is.
    #[test]
    fn the_planner_moves_opens_or_says_why_not() {
        let rules = Rules { on: true, rules: vec![Rule { bag: LOOT, what: Match::Name("notum".into()) }], labels: BTreeMap::new() };
        let notum = facts("Scrap of Notum", 0);
        let none = BTreeMap::new();
        let bag = |held: Option<usize>| [Bag { identity: LOOT, place: 0x45, held }];
        assert_eq!(step(&rules, &facts("Stim", 0), 0x50, &bag(Some(0)), &none), Step::Stay);
        assert_eq!(step(&rules, &notum, 0x50, &bag(Some(3)), &none), Step::Move { place: 0x50, bag: LOOT });
        assert_eq!(step(&rules, &notum, 0x50, &bag(None), &none), Step::Open { place: 0x45, bag: LOOT });
        assert_eq!(step(&rules, &notum, 0x50, &bag(Some(BAG_PLACES)), &none), Step::Full { bag: LOOT });
        let two_sent = BTreeMap::from([(LOOT, 2)]);
        assert_eq!(step(&rules, &notum, 0x50, &bag(Some(BAG_PLACES - 2)), &two_sent), Step::Full { bag: LOOT });
        assert_eq!(step(&rules, &notum, 0x50, &bag(Some(BAG_PLACES - 3)), &two_sent), Step::Move { place: 0x50, bag: LOOT });
        assert_eq!(step(&rules, &notum, 0x50, &[], &none), Step::Missing { bag: LOOT });
    }

    /// `MAO_GAME`: the kinds read from the game's own templates: a nano crystal (287047), a rifle (0x1dae1), an implant.
    #[test]
    fn kinds_of_the_games_items() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap();
        let of = |id: u32| db.get(mao_formats::resource::Id { kind: mao_formats::item::TEMPLATE, instance: id }).unwrap().and_then(|d| Facts::of_template(&d)).unwrap();
        let crystal = of(287047);
        assert!(crystal.name.starts_with("Nano Crystal"), "{crystal:?}");
        assert_eq!(crystal.kind(), Some(Kind::NanoCrystal));
        assert_eq!(of(0x1dae1).kind(), Some(Kind::Weapon));
        // (a cluster is a tradeskill material; a stim, "combined First-Aid and Spirit-Aid Machinery", is none)
        assert_eq!(of(101329).kind(), Some(Kind::Tradeskill));
        assert_eq!(of(291043).kind(), None);
    }
}

