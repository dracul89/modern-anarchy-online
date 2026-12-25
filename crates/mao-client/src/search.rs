//! The search bar: one line that finds a window, an item, a nano program, a setting, a chat command, a friend, a place
//! or an emote by a few letters, and does the fitting thing with it on Enter. This client's own (the original has
//! nothing like it); its key is `search_bar` (Ctrl+K by default, a key the original has nothing on), its command
//! `/search [text]`, and nothing of the original's windows or clicks is changed by it.
//!
//! What is looked through, and what Enter does:
//!
//! | kind | from | Enter | Ctrl+Enter |
//! |---|---|---|---|
//! | Window | [`WINDOWS`]: the game's windows and this client's own tools | shows it | |
//! | Nano | the character's nano programs | runs it | its description |
//! | Item | what the character carries; the item finder's files for bags, the bank and other characters | its description | uses it (carried things only) |
//! | Setting | this client's settings ([`SETTINGS`]) and the option panel's pages (the skin's files) | switches an on/off one; else goes where it is set | |
//! | Command | `chat_commands::IMPLEMENTED` | puts it on the chat's line | |
//! | Friend | the friends list | starts a tell | |
//! | Place | the playfields on the planet map shown | the planet map with the place in the middle | |
//! | Emote | `chat_commands::EMOTES` | does it | |
//!
//! With two letters or more the list ends with three ways further: the item finder, the tradeskill guide and the help
//! assistant, each with the text typed.
//!
//! The list is made when the bar opens ([`build`]) and ranked as the text changes ([`rank`]): every word typed has to
//! be in an entry's name or among its other words; a name that is the text comes first, then one that begins with it,
//! then one with a word that begins with it (or whose words' first letters spell it), then the rest; among equals
//! the kinds in the table's order.

use crate::settings::{Action, Settings};
use crate::theme::Palette;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Window,
    Nano,
    Item,
    Setting,
    Command,
    Friend,
    Place,
    Emote,
    Further,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Window => "Window",
            Kind::Nano => "Nano",
            Kind::Item => "Item",
            Kind::Setting => "Setting",
            Kind::Command => "Command",
            Kind::Friend => "Friend",
            Kind::Place => "Place",
            Kind::Emote => "Emote",
            Kind::Further => "Look in",
        }
    }
}

/// What an entry does.
#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    /// Shows a window by its name (`Ui::set_window`).
    Window(String),
    /// Shows an info page (an `itemref://` or `itemid://` address).
    Info(String),
    /// Runs a nano program.
    Cast(u32),
    /// Uses the item in an inventory place.
    UseItem(u32),
    /// Puts a line on the chat's input, to be finished and sent by the player.
    Type(String),
    /// Carries a chat line out.
    Run(String),
    /// Switches one of this client's on/off settings ([`SETTINGS`]).
    Switch(&'static str),
    /// Switches an on/off setting of the option panel: the stored value's name, and its label for the line that
    /// says so.
    SwitchOption { var: String, label: String },
    /// Shows the option panel at a page.
    OptionPage(usize),
    /// Shows the planet map with a playfield in the middle.
    Place(u32),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub kind: Kind,
    pub title: String,
    /// The smaller words after the name: where an item is, what a command does, a setting's state.
    pub detail: String,
    /// More words the entry is found by, in lower case.
    pub words: String,
    /// What Enter does, in a word or two, and the deed.
    pub verb: &'static str,
    pub act: Do,
    /// What Ctrl+Enter does, when it does anything.
    pub other: Option<(&'static str, Do)>,
    /// The entry's own key, as the settings name it ("Ctrl+4"); empty without one.
    pub key: String,
}

impl Entry {
    fn new(kind: Kind, title: impl Into<String>, detail: impl Into<String>, verb: &'static str, act: Do) -> Entry {
        Entry { kind, title: title.into(), detail: detail.into(), words: String::new(), verb, act, other: None, key: String::new() }
    }

    fn words(mut self, words: &str) -> Entry {
        self.words = words.to_lowercase();
        self
    }

    fn other(mut self, verb: &'static str, act: Do) -> Entry {
        self.other = Some((verb, act));
        self
    }
}

/// The windows: the name shown, the window's name for `Ui::set_window`, more words to find it by, and the action
/// whose key opens it.
pub const WINDOWS: &[(&str, &str, &str, Option<Action>)] = &[
    ("Inventory", "inventory", "backpack bags items carried", Some(Action::InventoryWindow)),
    ("Wear", "wear", "equipment worn armor armour weapons implants clothes gear", Some(Action::WearWindow)),
    ("Skills", "skills", "ip improvement points abilities raise", Some(Action::SkillsWindow)),
    ("Nano programs", "programs", "nanos spells cast", Some(Action::ProgramsWindow)),
    ("NCU", "ncu", "running nanos buffs memory", Some(Action::NcuWindow)),
    ("Stats", "stats", "health nano armor armour class", Some(Action::StatsWindow)),
    ("Actions", "actions", "special attacks socials dances perk actions", Some(Action::ActionsWindow)),
    ("Perks", "perks", "train", Some(Action::PerkWindow)),
    ("Missions", "missions", "journal quests", Some(Action::MissionWindow)),
    ("Mission tracker", "tracker", "quest steps reward", None),
    ("Planet map", "map", "world rubi-ka shadowlands", Some(Action::PlanetMapWindow)),
    ("Playfield map", "pfmap", "area zone", Some(Action::MapWindow)),
    ("Friends", "friends", "buddies online", Some(Action::FriendsWindow)),
    ("Team", "team", "group members", Some(Action::TeamWindow)),
    ("Raid", "raid", "", Some(Action::RaidWindow)),
    ("Looking for team", "lft", "find team group", Some(Action::LftWindow)),
    ("Pets", "pets", "", None),
    ("Factions", "factions", "standing", None),
    ("Research", "research", "", Some(Action::ResearchWindow)),
    ("Knowledge", "knowledge", "reference", Some(Action::KnowledgeWindow)),
    ("Tradeskill", "tradeskill", "combine build", Some(Action::TradeskillWindow)),
    ("Vehicles", "vehicles", "", Some(Action::VehicleWindow)),
    ("Help", "help", "keys mouse commands", Some(Action::HelpWindow)),
    ("Preferences", "optionpanel", "options settings game", None),
    ("Client settings", "options", "display graphics keys theme window resolution", None),
    ("Chat configuration", "chatconfig", "channels groups colours colors", None),
    ("Item shop", "itemshop", "store", Some(Action::ItemShopWindow)),
    ("Daily rewards", "dailyrewards", "login", Some(Action::DailyLoginWindow)),
    // (this client's own tools, `extras.rs`)
    ("Damage meter", "damage", "dps fights", None),
    ("Find items", "find", "where characters bank bags", None),
    ("All bags", "allbags", "inventory carried backpacks everything one view filter", None),
    ("Tradeskill guide", "crafting", "recipes craft", None),
    ("Implant designer", "implants", "clusters twinking twink ladder treatment", None),
    ("Help assistant", "assistant", "ask guides question", None),
];

/// This client's settings the bar offers: the name shown, the setting's own name, more words, and whether it is an
/// on/off one ([`switch`] turns it) or one with a value (its `/setoption` line is put on the chat's input).
pub const SETTINGS: &[(&str, &str, &str, bool)] = &[
    ("Vertical sync", "vsync", "vsync tearing frames", true),
    ("Take everything from remains", "auto_loot", "auto loot corpse", true),
    ("Performance overlay", "perf_overlay", "fps frame rate processor memory", true),
    ("This client's corner map", "own_map", "minimap overlay round", true),
    ("This client's hotbar", "smart_hotbar", "shortcut bar original", true),
    ("Lock the shortcut bars", "lock_hotbars", "hotbar", true),
    ("Controller", "gamepad", "pad joystick steam deck xbox playstation", true),
    ("Warn before a nano program ends", "buff_warning", "buff buffs nano program ncu ending ends expire expires run out warning notification reminder timer", true),
    ("Interface scale", "ui_scale", "size larger smaller zoom text", false),
    ("Colour filter", "colour_filter", "color colour blind colourblind colorblind protan deutan tritan red green blue weak accessibility", false),
    ("Colour filter strength", "colour_strength", "color colour blind colourblind colorblind accessibility", false),
    ("View distance", "view_distance", "far draw range", false),
    ("Character distance", "char_distance", "far draw range players", false),
    ("Render scale", "render_scale", "resolution quality speed", false),
    ("Sharpness", "sharpness", "sharpen blur", false),
    ("Antialiasing", "antialiasing", "aa smooth edges", false),
    ("Modern water", "modern_water", "water reflections sea lake original look", true),
    ("Modern smoke and steam", "modern_smoke", "smoke steam vapour chimney original look", true),
    ("Modern lighting", "modern_lighting", "lamps lights light sources shops dungeons night original look", true),
    ("Modern underwater look", "modern_underwater", "under water underwater swim diving sea adonis caustics light shafts original look", true),
    ("Modern lightning", "modern_lightning", "lightning storm thunder flash rain weather original look", true),
    ("Modern storms", "modern_storms", "storm storms rain snow sand sandstorm dust fallout wind weather haze fog wet puddles original look", true),
    ("Plants sway in the wind", "modern_wind", "wind trees grass bushes plants foliage leaves sway breeze gust weather original look", true),
    ("Bloom and exposure", "modern_bloom", "bloom glow hdr exposure eye adaptation bright light glare brightness original look", true),
    ("Effect lights", "modern_effect_lights", "effect lights nano fire sparks glow dynamic light casting spell original look", true),
    ("Ambient occlusion", "modern_ao", "ambient occlusion ao ssao shading corners contact shadows depth darkening original look", true),
    ("Ambient particles", "modern_ambient", "ambient particles fireflies pollen seeds leaves falling dust motes air nature life original look", true),
    ("Lava, toxic and ice", "modern_liquids", "lava magma toxic acid sludge poison ice frozen glossy liquids pools bubbles glow original look", true),
    ("Breath in the cold", "modern_breath", "breath breathing vapour vapor steam cold snow ice winter frost penumbra mouth original look", true),
    ("Mist and light shafts", "modern_fog", "volumetric fog mist haze light shafts god rays sun beams sunbeams crepuscular atmosphere scattering original look", true),
    ("Footprints and splashes", "modern_footprints", "footprints footsteps tracks prints trail snow sand mud splashes splash ripples rings wading water original look", true),
    ("Confetti parades", "modern_confetti", "confetti ticker tape parade celebration new year anniversary streamers party event tower victory notum wars original look", true),
    ("Storm intensity", "storm_intensity", "storm storms intensity strength heavy severe rain snow sand sandstorm dust fallout weather haze visibility wind", false),
    ("Lightning flash strength", "lightning_flash", "lightning flash flashing strobe photosensitive epilepsy accessibility storm", false),
    ("Soft lightning flashes", "soft_flashes", "lightning flash flicker strobe photosensitive epilepsy accessibility", true),
    ("Lightning shakes the view", "lightning_shake", "lightning camera shake quake jolt motion sickness accessibility", true),
    ("Camera mode", "camera_mode", "free rubber lock trail", false),
];

/// An on/off setting's state by its name in [`SETTINGS`].
pub fn switched(settings: &Settings, name: &str) -> Option<bool> {
    Some(match name {
        "vsync" => settings.vsync,
        "auto_loot" => settings.auto_loot,
        "perf_overlay" => settings.perf_overlay,
        "own_map" => settings.own_map,
        "smart_hotbar" => settings.smart_hotbar,
        "lock_hotbars" => settings.lock_hotbars,
        "gamepad" => settings.gamepad,
        "buff_warning" => settings.buff_warning,
        "modern_water" => settings.modern_water,
        "modern_smoke" => settings.modern_smoke,
        "modern_lighting" => settings.modern_lighting,
        "modern_underwater" => settings.modern_underwater,
        "modern_lightning" => settings.modern_lightning,
        "modern_storms" => settings.modern_storms,
        "modern_wind" => settings.modern_wind,
        "modern_bloom" => settings.modern_bloom,
        "modern_effect_lights" => settings.modern_effect_lights,
        "modern_confetti" => settings.modern_confetti,
        "modern_ao" => settings.modern_ao,
        "modern_ambient" => settings.modern_ambient,
        "modern_liquids" => settings.modern_liquids,
        "modern_breath" => settings.modern_breath,
        "modern_fog" => settings.modern_fog,
        "modern_footprints" => settings.modern_footprints,
        "soft_flashes" => settings.soft_flashes,
        "lightning_shake" => settings.lightning_shake,
        _ => return None,
    })
}

/// Turns an on/off setting of [`SETTINGS`]; its new state, or none for a name that is none of them.
pub fn switch(settings: &mut Settings, name: &str) -> Option<bool> {
    let flag = match name {
        "vsync" => &mut settings.vsync,
        "auto_loot" => &mut settings.auto_loot,
        "perf_overlay" => &mut settings.perf_overlay,
        "own_map" => &mut settings.own_map,
        "smart_hotbar" => &mut settings.smart_hotbar,
        "lock_hotbars" => &mut settings.lock_hotbars,
        "gamepad" => &mut settings.gamepad,
        "buff_warning" => &mut settings.buff_warning,
        "modern_water" => &mut settings.modern_water,
        "modern_smoke" => &mut settings.modern_smoke,
        "modern_lighting" => &mut settings.modern_lighting,
        "modern_underwater" => &mut settings.modern_underwater,
        "modern_lightning" => &mut settings.modern_lightning,
        "modern_storms" => &mut settings.modern_storms,
        "modern_wind" => &mut settings.modern_wind,
        "modern_bloom" => &mut settings.modern_bloom,
        "modern_effect_lights" => &mut settings.modern_effect_lights,
        "modern_confetti" => &mut settings.modern_confetti,
        "modern_ao" => &mut settings.modern_ao,
        "modern_ambient" => &mut settings.modern_ambient,
        "modern_liquids" => &mut settings.modern_liquids,
        "modern_breath" => &mut settings.modern_breath,
        "modern_fog" => &mut settings.modern_fog,
        "modern_footprints" => &mut settings.modern_footprints,
        "soft_flashes" => &mut settings.soft_flashes,
        "lightning_shake" => &mut settings.lightning_shake,
        _ => return None,
    };
    *flag = !*flag;
    Some(*flag)
}

/// A setting's value as its row says it.
fn setting_value(settings: &Settings, name: &str) -> String {
    match name {
        "ui_scale" => format!("{:.1}", settings.ui_scale),
        "colour_filter" => settings.colour_filter.word().to_string(),
        "colour_strength" => format!("{:.0}%", settings.colour_strength * 100.0),
        "view_distance" => format!("{:.0} m", settings.view_distance),
        "char_distance" => if settings.char_distance == 0.0 { "as the view".to_string() } else { format!("{:.0} m", settings.char_distance) },
        "render_scale" => format!("{:.2}", settings.render_scale),
        "sharpness" => format!("{:.2}", settings.sharpness),
        "antialiasing" => settings.antialiasing.name().to_string(),
        "camera_mode" => settings.camera_mode.clone(),
        "storm_intensity" => format!("{:.0}%", settings.storm_intensity * 100.0),
        "lightning_flash" => format!("{:.0}%", settings.lightning_flash * 100.0),
        _ => String::new(),
    }
}

fn on_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

/// An on/off setting or a page of the option panel, as the bar is told of it (`gui::options::OptionPanel::listed`).
#[derive(Clone, Debug, PartialEq)]
pub struct OptionRow {
    pub page: usize,
    /// The page's place in the panel's tree ("Chat", "General").
    pub path: Vec<String>,
    pub label: String,
    /// The stored value's name.
    pub var: String,
    /// A plain check box's state (none: a slider, a choice of several, a bit of a number, or a value not stored yet).
    pub on: Option<bool>,
}

/// What the bar is made from when it opens.
#[derive(Default)]
pub struct Sources<'a> {
    pub character: &'a str,
    /// What the character carries: (inventory place, the low and high template ids, quality, count, name, a bag).
    pub carried: Vec<(u32, u32, u32, u32, u32, &'a str, bool)>,
    /// The item finder's characters.
    pub known: Vec<crate::itemindex::Character>,
    /// The time, for "seen ... ago".
    pub now: u64,
    /// The nano programs: (id, name).
    pub programs: Vec<(u32, &'a str)>,
    /// The friends: (name, online).
    pub friends: Vec<(&'a str, bool)>,
    pub options: Vec<OptionRow>,
    /// The playfields on the planet map shown: (number, name).
    pub places: Vec<(u32, String)>,
}

/// The entries of a bar: everything it can find. `settings` gives the keys and the settings' states.
pub fn build(sources: &Sources, settings: &Settings) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    for &(title, name, words, action) in WINDOWS {
        let mut e = Entry::new(Kind::Window, title, "", "show", Do::Window(name.to_string())).words(words);
        // (the client's settings window has the options key only where the skin has no option panel: no key said)
        e.key = action.map(|a| settings.keymap.keys(a)).unwrap_or_default();
        out.push(e);
    }
    for &(id, name) in &sources.programs {
        out.push(Entry::new(Kind::Nano, name, "", "run", Do::Cast(id)).other("describe", Do::Info(format!("itemid://{}/{id}", crate::gui::iteminfo::NANO_IDENTITY))));
    }
    for &(place, low, high, quality, count, name, bag) in &sources.carried {
        let amount = if count > 1 { format!(", {count} of them") } else { String::new() };
        let e = Entry::new(Kind::Item, name, format!("QL {quality}{amount}, carried"), "describe", Do::Info(format!("itemref://{low}/{high}/{quality}")));
        out.push(e.other(if bag { "open" } else { "use" }, Do::UseItem(place)));
    }
    for c in &sources.known {
        let own = c.name == sources.character;
        for s in &c.sections {
            // (what the character carries is listed from the game itself, above)
            if own && matches!(s.key.as_str(), "worn" | "inventory") {
                continue;
            }
            for i in &s.items {
                let amount = if i.count > 1 { format!(", {} of them", i.count) } else { String::new() };
                let whose = if own { String::new() } else { format!("{}: ", c.name) };
                let detail = format!("QL {}{amount}, {whose}{}, seen {}", i.quality, s.title, crate::itemindex::ago(s.seen, sources.now));
                out.push(Entry::new(Kind::Item, i.name.as_str(), detail, "describe", Do::Info(format!("itemref://{}/{}/{}", i.low, i.high, i.quality))));
            }
        }
    }
    for &(title, name, words, toggles) in SETTINGS {
        let words = format!("{words} {name}");
        if toggles {
            let on = switched(settings, name).unwrap_or(false);
            out.push(Entry::new(Kind::Setting, title, format!("{}, this client's", on_off(on)), if on { "turn off" } else { "turn on" }, Do::Switch(name)).words(&words));
        } else {
            out.push(Entry::new(Kind::Setting, title, format!("{}, this client's", setting_value(settings, name)), "set", Do::Type(format!("/setoption {name} "))).words(&words));
        }
    }
    for o in &sources.options {
        let place = o.path.join(" / ");
        let e = match o.on {
            Some(on) => Entry::new(Kind::Setting, o.label.as_str(), format!("{}, {place}", on_off(on)), if on { "turn off" } else { "turn on" }, Do::SwitchOption { var: o.var.clone(), label: o.label.clone() }).other("go to its page", Do::OptionPage(o.page)),
            None => Entry::new(Kind::Setting, o.label.as_str(), place.clone(), "go to its page", Do::OptionPage(o.page)),
        };
        out.push(e.words(&format!("{place} {}", o.var)));
    }
    for &(usage, what) in crate::chat_commands::IMPLEMENTED {
        // (the table has a few rows that are no command: the `%t` words of a line)
        let Some(word) = usage.split_whitespace().next().filter(|w| w.chars().all(|c| c.is_ascii_alphanumeric() || c == '&')) else { continue };
        let alone = usage.split_whitespace().count() == 1;
        // (a command is found by what it does, too: "away" finds /afk)
        out.push(Entry::new(Kind::Command, format!("/{usage}"), what, "put on the chat line", Do::Type(if alone { format!("/{word}") } else { format!("/{word} ") })).words(what));
    }
    for &(name, online) in &sources.friends {
        out.push(Entry::new(Kind::Friend, name, if online { "online" } else { "offline" }, "start a tell", Do::Type(format!("/tell {name} "))));
    }
    for (number, name) in &sources.places {
        out.push(Entry::new(Kind::Place, name.as_str(), "on the planet map", "show on the map", Do::Place(*number)));
    }
    for name in crate::chat_commands::EMOTES {
        out.push(Entry::new(Kind::Emote, format!("/{name}"), "", "do it", Do::Run(format!("/{name}"))));
    }
    out
}

/// How well an entry answers the words typed (lower case; `whole` is the words joined by spaces): none when a word is
/// neither in its name nor among its other words; else 0 for a name that is the text, 1 for one that begins with it,
/// 2 for one with a word that begins with it or whose words' first letters begin with it, 3 for a name with every
/// word in it, 4 for the rest.
pub fn score(title: &str, more: &str, words: &[String], whole: &str) -> Option<u32> {
    let title = title.to_lowercase();
    // (a command's slash is not typed)
    let name = title.trim_start_matches('/');
    let whole = whole.trim_start_matches('/');
    let parts: Vec<&str> = name.split(|c: char| !c.is_alphanumeric()).filter(|p| !p.is_empty()).collect();
    // (the first letters of the name's words: two or more typed as one word)
    let initials: String = parts.iter().filter_map(|p| p.chars().next()).collect();
    let by_initials = whole.chars().count() >= 2 && !whole.contains(' ') && initials.starts_with(whole);
    if !by_initials && !words.iter().all(|w| name.contains(w.trim_start_matches('/')) || more.contains(w.as_str())) {
        return None;
    }
    if name == whole {
        return Some(0);
    }
    if name.starts_with(whole) {
        return Some(1);
    }
    if by_initials || parts.iter().any(|p| p.starts_with(whole)) {
        return Some(2);
    }
    if words.iter().all(|w| name.contains(w.trim_start_matches('/'))) {
        return Some(3);
    }
    Some(4)
}

/// The most rows a list has.
pub const MOST: usize = 60;

/// The entries that answer a text, the best first (their places in `entries`): [`score`], then the kinds in their
/// order, then by name. With no text, the windows as they are listed.
pub fn rank(entries: &[Entry], text: &str) -> Vec<usize> {
    let words: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
    if words.is_empty() {
        return entries.iter().enumerate().filter(|(_, e)| e.kind == Kind::Window).map(|(i, _)| i).collect();
    }
    let whole = words.join(" ");
    let mut found: Vec<(u32, Kind, String, usize)> = entries.iter().enumerate().filter_map(|(i, e)| score(&e.title, &e.words, &words, &whole).map(|s| (s, e.kind, e.title.to_lowercase(), i))).collect();
    found.sort();
    found.truncate(MOST);
    found.into_iter().map(|(.., i)| i).collect()
}

/// The three ways further a text of two letters or more ends with.
pub fn further(text: &str) -> Vec<Entry> {
    let text = text.trim();
    if text.chars().count() < 2 {
        return Vec::new();
    }
    vec![
        Entry::new(Kind::Further, "Find items", format!("\"{text}\" on every character known"), "look", Do::Window(format!("find {text}"))),
        Entry::new(Kind::Further, "Tradeskill guide", format!("\"{text}\" in what can be made"), "look", Do::Window(format!("crafting {text}"))),
        Entry::new(Kind::Further, "Help assistant", "ask the guides", "show", Do::Window("assistant".to_string())),
    ]
}

/// The bar.
#[derive(Default)]
pub struct SearchBar {
    pub open: bool,
    pub text: String,
    was_open: bool,
    entries: Vec<Entry>,
    /// The rows shown (ranked entries and the ways further) and the text they were ranked for.
    rows: Vec<Entry>,
    ranked_for: Option<String>,
    selected: usize,
    /// The selected row is to be scrolled to (the keys moved it).
    reveal: bool,
}

impl SearchBar {
    /// Opens the bar with a text (`/search <text>`).
    pub fn look_for(&mut self, text: &str) {
        self.text = text.trim().to_string();
        self.open = true;
    }

    pub fn toggle(&mut self) {
        self.open = !self.open;
    }

    /// For a picture: the n-th row chosen.
    pub fn preview(&mut self, row: usize) {
        let _ = self.rows();
        self.selected = row;
        self.reveal = true;
    }

    /// Whether the bar opened this frame and has to be told what there is ([`SearchBar::set_entries`]).
    pub fn wants_entries(&self) -> bool {
        self.open && !self.was_open
    }

    pub fn set_entries(&mut self, entries: Vec<Entry>) {
        self.entries = entries;
        self.ranked_for = None;
    }

    /// The rows for the text typed.
    pub fn rows(&mut self) -> &[Entry] {
        if self.ranked_for.as_deref() != Some(self.text.as_str()) {
            self.rows = rank(&self.entries, &self.text).into_iter().map(|i| self.entries[i].clone()).collect();
            self.rows.extend(further(&self.text));
            self.ranked_for = Some(self.text.clone());
            self.selected = 0;
            self.reveal = true;
        }
        &self.rows
    }

    /// Draws the bar; gives back what was chosen (the bar is shut then).
    pub fn show(&mut self, ctx: &egui::Context, palette: &Palette) -> Option<Do> {
        if !self.open {
            if std::mem::replace(&mut self.was_open, false) {
                self.text.clear();
                self.ranked_for = None;
            }
            return None;
        }
        let first = !std::mem::replace(&mut self.was_open, true);
        let (accent, text, panel, hover) = (crate::chrome::rgb(palette.accent), crate::chrome::rgb(palette.text), crate::chrome::rgb(palette.panel), crate::chrome::rgb(palette.hover));
        let dim = text.gamma_multiply(0.62);
        // (the keys, before the line takes them: Enter would end its focus, the arrows move its cursor)
        let (mut chosen, mut shut) = (None::<bool>, false);
        ctx.input_mut(|i| {
            if i.consume_key(egui::Modifiers::CTRL, egui::Key::Enter) || i.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter) {
                chosen = Some(true);
            } else if i.consume_key(egui::Modifiers::NONE, egui::Key::Enter) {
                chosen = Some(false);
            }
            if i.consume_key(egui::Modifiers::NONE, egui::Key::Escape) || i.consume_key(egui::Modifiers::CTRL, egui::Key::K) {
                shut = true;
            }
        });
        let count = self.rows().len();
        let step = ctx.input_mut(|i| {
            let down = i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown) as i32 + 8 * i.consume_key(egui::Modifiers::NONE, egui::Key::PageDown) as i32;
            let up = i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp) as i32 + 8 * i.consume_key(egui::Modifiers::NONE, egui::Key::PageUp) as i32;
            down - up
        });
        if step != 0 && count > 0 {
            self.selected = (self.selected as i32 + step).clamp(0, count as i32 - 1) as usize;
            self.reveal = true;
        }
        let screen = ctx.content_rect();
        let width = (screen.width() - 32.0).clamp(240.0, 620.0);
        let top = screen.top() + (screen.height() * 0.16).min(150.0);
        let mut clicked: Option<(usize, bool)> = None;
        let area = egui::Area::new(egui::Id::unique("search-bar")).order(egui::Order::Foreground).fixed_pos(egui::pos2(screen.center().x - width / 2.0, top)).show(ctx, |ui| {
            let frame = egui::Frame::new().fill(panel).stroke(egui::Stroke::new(1.0, accent.gamma_multiply(0.8))).corner_radius(10.0).inner_margin(egui::Margin::same(10)).shadow(egui::Shadow { offset: [0, 6], blur: 24, spread: 0, color: egui::Color32::from_black_alpha(140) });
            frame.show(ui, |ui| {
                ui.set_width(width - 20.0);
                let line = ui.add(egui::TextEdit::singleline(&mut self.text).desired_width(f32::INFINITY).frame(egui::Frame::NONE).font(egui::FontId::proportional(17.0)).text_color(text).hint_text("Search windows, items, nanos, settings, commands, places..."));
                // (the line keeps the keys while the bar is up)
                if first || !line.has_focus() {
                    line.request_focus();
                }
                let rows = self.rows().to_vec();
                self.selected = self.selected.min(rows.len().saturating_sub(1));
                ui.add_space(6.0);
                ui.painter().hline(ui.max_rect().x_range(), ui.cursor().top(), egui::Stroke::new(1.0, accent.gamma_multiply(0.35)));
                ui.add_space(6.0);
                if rows.is_empty() {
                    ui.label(egui::RichText::new("Nothing by that name.").color(dim));
                }
                const ROW: f32 = 36.0;
                let room = (screen.bottom() - ui.cursor().top() - 70.0).max(ROW * 3.0);
                let height = (rows.len() as f32 * ROW).min((ROW * 9.0).min(room));
                crate::chrome::scroll(ui, palette, egui::ScrollArea::vertical().id_salt("search-rows").max_height(height).auto_shrink([false, true]), |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for (n, e) in rows.iter().enumerate() {
                        let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ROW), egui::Sense::click());
                        if response.hovered() && ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO) {
                            self.selected = n;
                        }
                        let selected = n == self.selected;
                        let painter = ui.painter();
                        if selected {
                            painter.rect_filled(rect.shrink2(egui::vec2(0.0, 1.0)), 6.0, hover.gamma_multiply(0.22));
                            painter.rect_filled(egui::Rect::from_min_size(rect.left_top() + egui::vec2(0.0, 5.0), egui::vec2(3.0, ROW - 10.0)), 1.5, accent);
                        }
                        // (the kind at the left, the name and its smaller words, the key or the deed at the right)
                        painter.text(rect.left_center() + egui::vec2(12.0, 0.0), egui::Align2::LEFT_CENTER, e.kind.label(), egui::FontId::proportional(11.0), dim);
                        let right = if selected { format!("Enter: {}", e.verb) } else { e.key.clone() };
                        let right_width = if right.is_empty() { 0.0 } else { painter.text(rect.right_center() - egui::vec2(10.0, 0.0), egui::Align2::RIGHT_CENTER, &right, egui::FontId::proportional(11.0), if selected { accent } else { dim }).width() + 18.0 };
                        let words = rect.with_min_x(rect.left() + 86.0).with_max_x(rect.right() - right_width - 6.0);
                        let clip = painter.with_clip_rect(words.intersect(painter.clip_rect()));
                        let name_at = if e.detail.is_empty() { words.left_center() } else { words.left_top() + egui::vec2(0.0, 10.0) };
                        clip.text(name_at, egui::Align2::LEFT_CENTER, &e.title, egui::FontId::proportional(14.0), if selected { accent } else { text });
                        if !e.detail.is_empty() {
                            clip.text(words.left_top() + egui::vec2(0.0, 26.0), egui::Align2::LEFT_CENTER, &e.detail, egui::FontId::proportional(11.0), dim);
                        }
                        if selected && std::mem::take(&mut self.reveal) {
                            ui.scroll_to_rect(rect, None);
                        }
                        if response.clicked() {
                            clicked = Some((n, ui.input(|i| i.modifiers.ctrl || i.modifiers.command)));
                        }
                    }
                });
                ui.add_space(6.0);
                let other = rows.get(self.selected).and_then(|e| e.other.as_ref()).map_or(String::new(), |(verb, _)| format!("   Ctrl+Enter: {verb}"));
                ui.label(egui::RichText::new(format!("Up and Down choose   Enter does it{other}   Esc closes")).size(11.0).color(dim));
            });
        });
        // (a press anywhere else puts the bar away)
        if !first && area.response.clicked_elsewhere() {
            shut = true;
        }
        let pick = clicked.or(chosen.map(|alt| (self.selected, alt)));
        let done = pick.and_then(|(n, alt)| self.rows.get(n).map(|e| if alt { e.other.as_ref().map_or_else(|| e.act.clone(), |(_, act)| act.clone()) } else { e.act.clone() }));
        if done.is_some() || shut {
            self.open = false;
        }
        done
    }
}

/// Things for a picture and the tests: a made-up character's.
pub fn sample() -> Vec<Entry> {
    let known = crate::itemindex::sample();
    let name = known.first().map(|c| c.name.clone()).unwrap_or_default();
    let sources = Sources {
        character: &name,
        carried: vec![(64, 1001, 1001, 12, 1, "Training Pistol", false), (65, 1002, 1002, 1, 30, "Bandage", false), (66, 1003, 1003, 1, 1, "Backpack", true)],
        known: known.clone(),
        now: 1_000_600,
        programs: vec![(2001, "Minor Heal"), (2002, "Pistol Mastery")],
        friends: vec![("Ballbearing", true), ("Brasscasings", false)],
        options: vec![
            OptionRow { page: 2, path: vec!["Chat".into(), "General".into()], label: "Show timestamps".into(), var: "ShowTimestamps".into(), on: Some(false) },
            OptionRow { page: 5, path: vec!["Sound".into()], label: "Music volume".into(), var: "MusicVolume".into(), on: None },
        ],
        places: vec![(100, "Pistol Range".into()), (101, "Old Town".into())],
    };
    build(&sources, &Settings::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn titles(entries: &[Entry], text: &str) -> Vec<String> {
        rank(entries, text).into_iter().map(|i| format!("{}: {}", entries[i].kind.label(), entries[i].title)).collect()
    }

    #[test]
    fn a_name_that_begins_with_the_text_comes_before_one_that_holds_it() {
        let words = vec!["map".to_string()];
        assert_eq!(score("Map", "", &words, "map"), Some(0));
        assert_eq!(score("Map overlay", "", &words, "map"), Some(1));
        assert_eq!(score("Planet map", "", &words, "map"), Some(2));
        assert_eq!(score("Roadmap", "", &words, "map"), Some(3));
        assert_eq!(score("Missions", "journal map", &words, "map"), Some(4));
        assert_eq!(score("Missions", "journal", &words, "map"), None);
        // (the first letters of a name's words: "pm" is the planet map, "lft" by its other words too)
        assert_eq!(score("Planet map", "", &["pm".to_string()], "pm"), Some(2));
        // (one letter is no set of first letters)
        assert_eq!(score("Planet map", "", &["x".to_string()], "x"), None);
        // (a command is found with its slash and without)
        assert_eq!(score("/tell <name> <text>", "", &["/tell".to_string()], "/tell"), Some(1));
        assert_eq!(score("/tell <name> <text>", "", &["tell".to_string()], "tell"), Some(1));
        // (every word typed has to be somewhere)
        assert_eq!(score("Mission tracker", "quest steps", &["mission".to_string(), "steps".to_string()], "mission steps"), Some(4));
        assert_eq!(score("Mission tracker", "quest steps", &["mission".to_string(), "shop".to_string()], "mission shop"), None);
    }

    #[test]
    fn the_sample_is_found_by_kind_and_name() {
        let entries = sample();
        // (no text: the windows, as listed)
        let all = titles(&entries, "");
        assert_eq!(all.len(), WINDOWS.len());
        assert_eq!(all[0], "Window: Inventory");
        // (a window by the start of its name, by its other words, and by its words' first letters)
        assert_eq!(titles(&entries, "inv")[0], "Window: Inventory");
        let backpack = titles(&entries, "backpack");
        assert!(backpack[0] == "Item: Backpack" && backpack.contains(&"Window: Inventory".to_string()), "{backpack:?}");
        assert_eq!(titles(&entries, "pm")[0], "Window: Planet map");
        // (one word over the kinds: the nano, the carried item, the item elsewhere, the place)
        let pistol = titles(&entries, "pistol");
        assert!(pistol.contains(&"Nano: Pistol Mastery".to_string()) && pistol.contains(&"Item: Training Pistol".to_string()) && pistol.contains(&"Place: Pistol Range".to_string()), "{pistol:?}");
        // (a name that begins with the text before the names that only hold it)
        assert_eq!(pistol[0], "Nano: Pistol Mastery");
        // (settings: this client's and the option panel's)
        assert_eq!(titles(&entries, "vsync")[0], "Setting: Vertical sync");
        assert_eq!(titles(&entries, "timestamps")[0], "Setting: Show timestamps");
        // (a command by what it does)
        assert!(titles(&entries, "away keyboard").contains(&"Command: /afk [text]".to_string()));
        // (a command, a friend, an emote)
        assert_eq!(titles(&entries, "/afk")[0], "Command: /afk [text]");
        assert_eq!(titles(&entries, "ballb"), ["Friend: Ballbearing".to_string()]);
        assert!(titles(&entries, "wave").contains(&"Emote: /wave".to_string()));
        assert!(titles(&entries, "zzzz").is_empty());
    }

    #[test]
    fn what_enter_does() {
        let entries = sample();
        let of = |kind: Kind, title: &str| entries.iter().find(|e| e.kind == kind && e.title == title).unwrap_or_else(|| panic!("{title}")).clone();
        assert_eq!(of(Kind::Window, "Planet map").act, Do::Window("map".into()));
        let nano = of(Kind::Nano, "Minor Heal");
        assert_eq!((nano.act, nano.other), (Do::Cast(2001), Some(("describe", Do::Info(format!("itemid://{}/2001", crate::gui::iteminfo::NANO_IDENTITY))))));
        let item = of(Kind::Item, "Bandage");
        assert_eq!((item.act, item.other, item.detail.as_str()), (Do::Info("itemref://1002/1002/1".into()), Some(("use", Do::UseItem(65))), "QL 1, 30 of them, carried"));
        assert_eq!(of(Kind::Item, "Backpack").other, Some(("open", Do::UseItem(66))));
        // (an on/off setting is switched, one with a value has its line put on the chat's input)
        let sync = of(Kind::Setting, "Vertical sync");
        assert_eq!((sync.act, sync.verb, sync.detail.as_str()), (Do::Switch("vsync"), "turn on", "off, this client's"));
        assert_eq!(of(Kind::Setting, "Interface scale").act, Do::Type("/setoption ui_scale ".into()));
        let stamps = of(Kind::Setting, "Show timestamps");
        assert_eq!((stamps.act, stamps.other, stamps.detail.as_str()), (Do::SwitchOption { var: "ShowTimestamps".into(), label: "Show timestamps".into() }, Some(("go to its page", Do::OptionPage(2))), "off, Chat / General"));
        assert_eq!(of(Kind::Setting, "Music volume").act, Do::OptionPage(5));
        // (a command with words after it waits for them; one alone is whole)
        assert_eq!(of(Kind::Command, "/played").act, Do::Type("/played".into()));
        assert_eq!(of(Kind::Command, "/afk [text]").act, Do::Type("/afk ".into()));
        assert_eq!(of(Kind::Friend, "Brasscasings").act, Do::Type("/tell Brasscasings ".into()));
        assert_eq!(of(Kind::Place, "Old Town").act, Do::Place(101));
        assert_eq!(of(Kind::Emote, "/wave").act, Do::Run("/wave".into()));
        // (the rows that are no command are left out)
        assert!(!entries.iter().any(|e| e.kind == Kind::Command && e.title.contains('%')));
    }

    #[test]
    fn what_the_character_carries_is_listed_once() {
        // (the finder's file of the character played has its worn things and inventory too: those come from the game)
        let entries = sample();
        let known = crate::itemindex::sample();
        let own = &known[0];
        for s in own.sections.iter().filter(|s| matches!(s.key.as_str(), "worn" | "inventory")) {
            for i in &s.items {
                assert!(!entries.iter().any(|e| e.kind == Kind::Item && e.title == i.name && e.detail.contains(&format!(", {}, seen", s.title))), "{} of {}", i.name, s.title);
            }
        }
        // (its bags and bank, and the other characters' things, come from the files)
        assert!(entries.iter().any(|e| e.kind == Kind::Item && e.detail.contains("seen")));
    }

    #[test]
    fn the_settings_switch() {
        let mut s = Settings::default();
        for &(_, name, _, toggles) in SETTINGS {
            assert_eq!(switched(&s, name).is_some(), toggles, "{name}");
            if toggles {
                let before = switched(&s, name).unwrap();
                assert_eq!(switch(&mut s, name), Some(!before), "{name}");
                assert_eq!(switched(&s, name), Some(!before), "{name}");
            } else {
                assert!(!setting_value(&s, name).is_empty(), "{name}");
                // (the settings with a value are those `/setoption` takes)
                assert!(!Settings::default().set_option(name, "").starts_with("No setting"), "{name}");
            }
        }
        assert_eq!(switch(&mut s, "nothing"), None);
    }

    #[test]
    fn ways_further_and_the_bar_s_rows() {
        assert!(further("a").is_empty());
        let more = further(" pistol ");
        assert_eq!(more.iter().map(|e| e.act.clone()).collect::<Vec<_>>(), [Do::Window("find pistol".into()), Do::Window("crafting pistol".into()), Do::Window("assistant".into())]);
        let mut bar = SearchBar::default();
        assert!(!bar.wants_entries());
        bar.look_for("  inv ");
        assert!(bar.wants_entries() && bar.text == "inv");
        bar.set_entries(sample());
        let rows = bar.rows().to_vec();
        assert_eq!(rows[0].title, "Inventory");
        assert_eq!(rows[rows.len() - 3..].iter().map(|e| e.kind).collect::<Vec<_>>(), [Kind::Further; 3]);
        // (the windows' keys are those of the settings)
        assert_eq!((rows[0].key.as_str(), bar.entries.iter().find(|e| e.title == "Missions").unwrap().key.as_str()), ("I", "Ctrl+4"));
        // (no more rows than the list takes, however many answer)
        let mut many = sample();
        many.extend((0..200).map(|n| Entry::new(Kind::Item, format!("Pistol {n}"), "", "describe", Do::Info(String::new()))));
        assert_eq!(rank(&many, "pistol").len(), MOST);
    }

    /// The bar as the keyboard drives it: frames of the interface with keys in them.
    #[test]
    fn typed_chosen_and_entered() {
        let ctx = egui::Context::default();
        let palette = Palette::built_in();
        let mut bar = SearchBar::default();
        let frame = |bar: &mut SearchBar, events: Vec<egui::Event>| -> Option<Do> {
            let mut out = None;
            let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 800.0))), events, ..Default::default() };
            let _ = ctx.run_ui(raw, |ui| out = bar.show(ui.ctx(), &palette));
            out
        };
        let key = |key: egui::Key, modifiers: egui::Modifiers| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
        // (shut, it draws nothing and takes no key)
        assert_eq!(frame(&mut bar, vec![key(egui::Key::Enter, egui::Modifiers::NONE)]), None);
        bar.toggle();
        assert!(bar.wants_entries());
        bar.set_entries(sample());
        // (the first frame gives the line the keys; then the letters go to it)
        assert_eq!(frame(&mut bar, vec![]), None);
        assert!(!bar.wants_entries());
        assert_eq!(frame(&mut bar, vec![egui::Event::Text("pist".into())]), None);
        assert_eq!(bar.text, "pist");
        let rows = bar.rows().to_vec();
        assert_eq!((rows[0].title.as_str(), rows[1].title.as_str()), ("Pistol Mastery", "Pistol Range"));
        // (Down, then Enter: the second row's deed, and the bar is shut and empty again)
        assert_eq!(frame(&mut bar, vec![key(egui::Key::ArrowDown, egui::Modifiers::NONE)]), None);
        assert_eq!(frame(&mut bar, vec![key(egui::Key::Enter, egui::Modifiers::NONE)]), Some(Do::Place(100)));
        assert!(!bar.open);
        assert_eq!(frame(&mut bar, vec![]), None);
        assert!(bar.text.is_empty());
        // (Up at the first row stays there; Ctrl+Enter is the row's other deed)
        bar.look_for("minor");
        bar.set_entries(sample());
        frame(&mut bar, vec![]);
        frame(&mut bar, vec![key(egui::Key::ArrowUp, egui::Modifiers::NONE)]);
        assert_eq!(frame(&mut bar, vec![key(egui::Key::Enter, egui::Modifiers::CTRL)]), Some(Do::Info(format!("itemid://{}/2001", crate::gui::iteminfo::NANO_IDENTITY))));
        // (a row with one deed does it on Ctrl+Enter too)
        bar.look_for("planet map");
        bar.set_entries(sample());
        frame(&mut bar, vec![]);
        assert_eq!(frame(&mut bar, vec![key(egui::Key::Enter, egui::Modifiers::CTRL)]), Some(Do::Window("map".into())));
        // (Escape shuts it and nothing is done; so does the bar's own key)
        for closing in [key(egui::Key::Escape, egui::Modifiers::NONE), key(egui::Key::K, egui::Modifiers::CTRL)] {
            bar.look_for("inv");
            bar.set_entries(sample());
            frame(&mut bar, vec![]);
            assert_eq!(frame(&mut bar, vec![closing]), None);
            assert!(!bar.open);
            frame(&mut bar, vec![]);
        }
        // (nothing found: Enter does nothing and the bar stays)
        bar.look_for("q");
        bar.set_entries(Vec::new());
        frame(&mut bar, vec![]);
        assert_eq!(frame(&mut bar, vec![key(egui::Key::Enter, egui::Modifiers::NONE)]), None);
        assert!(bar.open && bar.rows().is_empty());
    }
}
