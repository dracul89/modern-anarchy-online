//! The control center as GUI.dll builds it (FUN_1006f911, `control_center_window`): the skin's `Views/ControlCenter.xml`
//! over the whole screen, its views shown by their `activate_criteria` (FUN_1006f697) against the distributed values
//! (`dvalue.rs`), and its `CCMenu` views — `ControlMenu_c`s of the skin's menu scripts (`menu.rs`) — as columns of
//! framed buttons whose `<Menu>` entries open menus above them (a column's out of its side, [`Opens`]).
//!
//! The docks the program fills itself (FUN_1006f911: `LeftWingDock`, `RightWingDock`, `LeftBarDock`, `RightBarDock`,
//! `LeftTargetCtrlDock`, `RightTargetCtrlDock`, `RollupControllerDock`) take the size of what goes in them (the skin's
//! wing, strip, target button and rollup pictures), are laid out with the rest, and are handed to `vitals.rs`
//! ([`ControlCenter::docks`]), which draws those parts there; the wings are shown by `cc_left_wing` and
//! `cc_right_wing`, which the option panel sets (no button folds them). A menu entry's value is a window's open flag where the client has that window ([`WINDOWS`]): the
//! client's window state is written into the values before the frame, and the values the menus changed are handed back
//! ([`Output::windows`]).
//!
//! The buttons are the skin's `GFX_GUI_CONTROLCENTER_BUTTON01` (up), `02` (under the pointer) and `03` (pressed, or a
//! toggle that is on) strips, the label's markup drawn by the text view (`TextView_c`).

use std::collections::BTreeMap;
use std::path::PathBuf;

use super::controls::{Colour, TextView};
use super::dvalue::Store;
use super::font::{FontId, Measure};
use super::host::{Env, Paint};
use super::menu::{Action, Entry, Mode};
use super::variant::Variant;
use super::view::{Control, Id, Node, Tree};
use super::xml::Element;
use crate::theme::Palette;

/// The windows the menus name and the client's names for them (`Ui::set_window`); `options` is the options window.
pub const WINDOWS: &[(&str, &str)] = &[
    ("inventory_window", "inventory"),
    ("wear_window", "wear"),
    ("skill_window", "skills"),
    // (this client's own implant designer, whose entry `menu::own_entry` puts after a written "Skills")
    (super::menu::IMPLANT_WINDOW, "implants"),
    ("perk_window", "perks"),
    ("stat_window", "stats"),
    // (this client's own damage meter, whose entry `menu::own_entry` puts after a written "Stats")
    (super::menu::DAMAGE_WINDOW, "damage"),
    ("nano_window", "programs"),
    ("ncu_window", "ncu"),
    ("mission_window", "missions"),
    // (this client's own mission tracker, whose entry `menu::own_entry` puts after a written "Mission")
    (super::menu::TRACKER_WINDOW, "tracker"),
    ("friends_window", "friends"),
    ("faction_window", "factions"),
    ("pet_window", "pets"),
    ("raid_window", "raid"),
    // (this client's own healer window, whose entry `menu::own_entry` puts after a written "Raid")
    (super::menu::HEALER_WINDOW, "healer"),
    ("lft_window", "lft"),
    ("team_view", "team"),
    ("mechselect_window", "vehicles"),
    ("chat_group_window", "chatconfig"),
    ("knowledge_window", "knowledge"),
    ("tradeskill_window", "tradeskill"),
    ("research_window", "research"),
    ("map_window", "pfmap"),
    ("planetmap_window", "planetmap"),
    ("specialaction_window", "actions"),
    ("mail_window", "mail"),
    ("optionpanel_window", "optionpanel"),
    ("itemshop_window", "itemshop"),
    ("petition_window", "petition"),
    ("dailylogin_window", "dailyrewards"),
    // (no window: `BrowserModule_c::SlotCheckRewardsActivated` asks the server for what is waiting and puts the value
    // back, `Ui::set_window`)
    ("checkrewards_window", "checkrewards"),
];

/// A `CCMenu` view in the tree: its script's entries (loaded once the skin's folders are known) and where each was last
/// drawn.
pub struct CCMenuView {
    pub script: String,
    pub entries: Vec<Entry>,
    /// Each entry's button size (from the skin, once loaded), and whether its criteria held this frame.
    pub sizes: Vec<egui::Vec2>,
    pub shown: Vec<bool>,
}

/// A button's size: its label's text between the frame's left and right pieces (one pixel less), and the frame's
/// height. Every entry is a `Button_c` framed by the `GFX_GUI_CONTROLCENTER_BUTTON01` pieces (`CCMenuEntry_c`,
/// FUN_10066412: `SetGfx` with a left, middle and right picture, `BorderView_c` layout mode 1, whose border sizes are
/// the end pieces' widths, `CreateGfx`), its `bgicon` picture only a background (`SetBackgroundIcon`). Its preferred
/// size (`Button_c::CalculatePreferredSize`, 0x10128396) takes its height from the frame whatever the picture's; and the
/// picture does not widen it either, in the user's own screenshot of the original (AOU Slim CNI, 2026-12-05: 23-pixel
/// buttons of the 12-pixel end pieces, with no label, around 13-pixel icons), which is why ndGUI pads its icon entries'
/// labels with spaces. Until 2026-12-05 a pictured entry was its bare picture (ndGUI's 13-pixel icons made a row that
/// hung off the screen's bottom, AOU Slim CNI's sat 4 pixels low) and a text one its label with 16 pixels (the AOU
/// skins' end pieces make 23).
fn button_size(m: &Measure, skin: Option<&crate::skin::Skin>, e: &Entry) -> egui::Vec2 {
    let piece = |name: &str| skin.and_then(|s| s.get(name)).map(|s| s.size);
    let height = button_height(skin);
    let ends = match (piece("GFX_GUI_CONTROLCENTER_BUTTON01_LEFT"), piece("GFX_GUI_CONTROLCENTER_BUTTON01_RIGHT")) {
        (Some(l), Some(r)) => l.x + r.x - 1.0,
        _ => 16.0,
    };
    let w = if e.label.is_empty() {
        0.0
    } else {
        let view = TextView::new(&e.label);
        view.preferred(m, false).map_or(40.0, |p| p.x + 1.0)
    };
    egui::vec2(w + ends, height)
}

/// A menu button's height: its frame's (`BorderView_c::CalculatePreferredSize` in layout mode 1, 0x101269ee: the
/// taller of the left and right pieces; the middle one is stretched to it). The same as the middle piece's in every
/// skin here but AOU Translucent, whose ends are 32 pixels to its middle's 16.
fn button_height(skin: Option<&crate::skin::Skin>) -> f32 {
    let piece = |name: &str| skin.and_then(|s| s.get(name)).map(|s| s.size.y);
    match (piece("GFX_GUI_CONTROLCENTER_BUTTON01_LEFT"), piece("GFX_GUI_CONTROLCENTER_BUTTON01_RIGHT")) {
        (Some(l), Some(r)) => l.max(r),
        _ => piece("GFX_GUI_CONTROLCENTER_BUTTON01_MIDDLE").unwrap_or(20.0),
    }
}

/// The room `ControlMenu_c` leaves below each of its entries (FUN_1007100a and FUN_100710c8: an entry's height, plus 1
/// and 4).
const ENTRY_GAP: f32 = 4.0;

/// `MiniToolbar_c` (the XML `CCMiniToolbar`, FUN_10072ced): toggle buttons (`ToolbarButton_c`, FUN_1007316d) for these
/// windows' values, with their tips and pictures (off; on, also under the pointer: `SetGfx` 0, 1 and 2), side by side
/// from the left (FUN_10072b22: as wide as all of them, as tall as the tallest). A button shows its value
/// (FUN_10072aaf) and a click flips it (FUN_10072a63).
pub const MINI_TOOLBAR: [(&str, &str, &str, &str); 10] = [
    ("wear_window", "Wear", "GFX_GUI_SB_WEAR_OFF", "GFX_GUI_SB_WEAR"),
    ("specialaction_window", "Controls", "GFX_GUI_SB_ACTION_OFF", "GFX_GUI_SB_ACTION"),
    ("knowledge_window", "Knowledge", "GFX_GUI_SB_REF_OFF", "GFX_GUI_SB_REF"),
    ("mission_window", "Mission", "GFX_GUI_SB_MISSION_OFF", "GFX_GUI_SB_MISSION"),
    ("team_view", "Team", "GFX_GUI_SB_TEAM_OFF", "GFX_GUI_SB_TEAM"),
    ("map_window", "Map", "GFX_GUI_SB_MAP_OFF", "GFX_GUI_SB_MAP"),
    ("friends_window", "Friends", "GFX_GUI_SB_FRIENDS_OFF", "GFX_GUI_SB_FRIENDS"),
    ("nano_window", "Programs", "GFX_GUI_SB_NANO_OFF", "GFX_GUI_SB_NANO"),
    ("stat_window", "Stats", "GFX_GUI_SB_STAT_OFF", "GFX_GUI_SB_STAT"),
    ("ncu_window", "NCU", "GFX_GUI_SB_NCU_OFF", "GFX_GUI_SB_NCU"),
];

/// The `CCMiniToolbar` view: its buttons' sizes (from the skin, once loaded).
#[derive(Default)]
pub struct MiniToolbar {
    pub sizes: Vec<egui::Vec2>,
}

/// The mini toolbar's buttons grown or shrunk alike so the row is `width` long (the user, 2026-12-09: "mini toolbar
/// should be the length of the rollup panel"; the original's row is as long as its pictures, FUN_10072b22, which left
/// it shorter than this client's wider column). Each keeps its pictures' shape; heights in whole pixels.
pub fn fit_toolbar(sizes: &[egui::Vec2], width: f32) -> Vec<egui::Vec2> {
    let total: f32 = sizes.iter().map(|s| s.x).sum();
    if total <= 0.0 {
        return sizes.to_vec();
    }
    let scale = width / total;
    sizes.iter().map(|s| egui::vec2(s.x * scale, (s.y * scale).round())).collect()
}

/// Gives the mini toolbar's view its buttons, as long as the rollup column under it, and has it give up its room
/// while it is hidden (`cc_mini_toolbar` off): the rollup dock under it, and the column of docked windows in that,
/// then begin at the screen's top. This client's own (the user, 2027-01-02: "when mini toolbar is not present
/// windows should start at the top"): the original's `MiniToolbar_c` is made with no flags (FUN_10072ced,
/// `View::View(element, 0, true)`), and a hidden view without the flag 0x100 keeps its place in its parent's
/// layout, so the original leaves the row's height empty over the column.
fn fit_mini_toolbar(node: &mut super::view::Node, sizes: &[egui::Vec2]) {
    node.control = Box::new(MiniToolbar { sizes: fit_toolbar(sizes, crate::rollup::WIDTH) });
    node.flags |= super::view::FLAG_COLLAPSE;
}

impl Control for MiniToolbar {
    fn class(&self) -> &'static str {
        "CCMiniToolbar"
    }
    fn preferred(&self, _m: &Measure, _max: bool) -> Option<super::geom::Point> {
        let w: f32 = self.sizes.iter().map(|s| s.x).sum();
        let h = self.sizes.iter().map(|s| s.y - 1.0).fold(-1.0, f32::max);
        Some(super::geom::Point::new(w - 1.0, h))
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}

impl CCMenuView {
    /// Where each shown entry's button goes, from the view's top left, and the size of them all: `ControlMenu_c`'s
    /// column (FUN_100710c8), each entry as wide as the widest (FUN_1007100a counts the hidden ones too) and
    /// [`ENTRY_GAP`] below each. Every AOU and ndGUI menu view holds one entry; the game's own Default skin's hold
    /// several, its two columns of pills. This client's own entries ([`super::menu::own_entry`], the Implant Designer
    /// after AOU's Skills) go beside the entry they follow, where the user asked for them, not below it.
    pub fn places(&self) -> (Vec<(usize, egui::Rect)>, egui::Vec2) {
        // (the rows: a written entry and the own entries after it)
        let mut rows: Vec<Vec<usize>> = Vec::new();
        for (i, e) in self.entries.iter().enumerate().take(self.sizes.len()) {
            match rows.last_mut() {
                Some(row) if super::menu::is_own(e) => row.push(i),
                _ => rows.push(vec![i]),
            }
        }
        let on = |i: usize| self.shown.get(i).copied().unwrap_or(false);
        let width = rows.iter().map(|row| row.iter().enumerate().filter(|&(k, &i)| k == 0 || on(i)).map(|(_, &i)| self.sizes[i].x).sum::<f32>()).fold(0.0, f32::max);
        let mut places = Vec::new();
        let mut y = 0.0;
        for row in &rows {
            let shown: Vec<usize> = row.iter().copied().filter(|&i| on(i)).collect();
            if shown.is_empty() {
                continue;
            }
            let height = shown.iter().map(|&i| self.sizes[i].y).fold(0.0, f32::max);
            let mut x = 0.0;
            for &i in &shown {
                let w = if shown.len() == 1 { width } else { self.sizes[i].x };
                places.push((i, egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, self.sizes[i].y))));
                x += w;
            }
            y += height + ENTRY_GAP;
        }
        (places, egui::vec2(width, y))
    }

    pub fn create(tree: &mut Tree, e: &Element) -> Id {
        let criteria = e.attribute("criteria").unwrap_or("").to_string();
        let view = CCMenuView { script: e.attribute("script").unwrap_or("").to_string(), entries: Vec::new(), sizes: Vec::new(), shown: Vec::new() };
        let mut node = Node::from_element(e, 4, Box::new(view));
        // (its own criteria join its activation's, FUN_10065300's "(%s) && (%s)")
        if !criteria.trim().is_empty() {
            node.criteria = if node.criteria.trim().is_empty() { criteria } else { format!("({}) && ({criteria})", node.criteria) };
        }
        tree.add(node)
    }
}

impl Control for CCMenuView {
    fn class(&self) -> &'static str {
        "CCMenu"
    }
    /// `ControlMenu_c::CalculatePreferredSize` (0x10072370, the size FUN_1007100a works out, the same for both): as wide
    /// as its widest entry, shown or not, and as tall as its shown entries one above the other, each with
    /// [`ENTRY_GAP`] under it ([`CCMenuView::places`]).
    fn preferred(&self, _m: &Measure, _max: bool) -> Option<super::geom::Point> {
        let (_, size) = self.places();
        Some(super::geom::Point::new((size.x - 1.0).max(0.0), (size.y - 1.0).max(0.0)))
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}

/// An open menu: its entries, where it opened from, and the entry index path that opened it.
struct Popup {
    entries: Vec<Entry>,
    anchor: egui::Rect,
    opens: Opens,
    owner: Entry,
}

/// Which way a menu opens from what opened it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Opens {
    /// Upward, from a button in a row (the AOU skins' menu bar at the screen's bottom).
    Above,
    /// To the right of a button in a column (the left wing's) or of a menu entry.
    Right,
    /// To the left of a button in a column (the right wing's), or of an entry of a menu that opened to the left.
    Left,
}

impl Opens {
    /// The way a button's menu opens: a button in a column (the game's own skin's wing buttons, one above the other)
    /// opens it out of the wing's side, towards the screen's middle (the user, 2026-12-09: "buttons on the original
    /// should come out the side (left for right buttons and right for left buttons) and a little higher"; until then
    /// they opened upward over the wing's other buttons); a button in a row opens it upward.
    pub fn from_button(row: egui::Rect, button: egui::Rect, screen: egui::Rect) -> Opens {
        if row.height() <= row.width() {
            Opens::Above
        } else if button.center().x < screen.center().x {
            Opens::Right
        } else {
            Opens::Left
        }
    }

    /// The way an entry's menu opens from a menu that opened this way: to the side it went.
    pub fn of_sub_menu(self) -> Opens {
        if self == Opens::Left { Opens::Left } else { Opens::Right }
    }
}

/// Where a menu `size` big that opens `opens` from `anchor` puts its top left corner, kept on the screen. Upward its
/// bottom is the button's top; from an entry its bottom is the entry's; from a button in a column it stands beside the
/// button, its bottom half a button higher than the button's top.
pub fn popup_at(opens: Opens, anchor: egui::Rect, size: egui::Vec2, from_entry: bool, screen: egui::Rect) -> egui::Pos2 {
    let bottom = match opens {
        Opens::Above => anchor.top(),
        _ if from_entry => anchor.bottom(),
        _ => anchor.top() - anchor.height() * 0.5,
    };
    let x = match opens {
        Opens::Above => anchor.left(),
        Opens::Right => anchor.right(),
        Opens::Left => anchor.left() - size.x,
    };
    egui::pos2(x.clamp(screen.left(), (screen.right() - size.x).max(screen.left())), (bottom - size.y).max(screen.top()))
}

#[derive(Default)]
pub struct Output {
    /// Windows to show or hide (the client's names).
    pub windows: Vec<(&'static str, bool)>,
    /// Chat commands to run.
    pub commands: Vec<String>,
    /// Macros to make and carry on the pointer (a name and a line): an entry's `on_begin_drag` chat script.
    pub macros: Vec<(String, String)>,
    /// The values changed this frame that are numbers, with what they are now.
    pub changed: Vec<(String, f64)>,
    /// Perk actions used from the perk menu, by their templates.
    pub perks: Vec<u32>,
}

/// The preferences the option "all effects" (`ToggleAllEffects`) sets to its own value when it changes (GUI.dll
/// FUN_100c00ea, thirteen `SetPrefInt`s).
pub const ALL_EFFECTS: [&str; 13] = [
    "RealisticWater", "Wildlife", "IsSpaceShipsShown", "RealisticClouds", "SimpleClouds", "Shadows", "BuffsFX", "TracersFX", "NanoEffectFX", "MuzzleFlashFX", "EnvironmentFX", "OthersFX",
    "SmoothAnimations",
];

/// Where the player's own values are kept (beside the client's settings, as the program's `Prefs.xml`): the account's,
/// and the character's before one is known.
pub fn prefs_path() -> PathBuf {
    crate::settings::Settings::path().with_file_name("prefs.xml")
}

/// The character's own values (its `prefs.xml`, `charprefs.rs`), as the original keeps the values `CharPrefs.xml`
/// declares in the character's `Prefs.xml`; none before the character is known (and in the tests).
pub fn character_prefs_path() -> Option<PathBuf> {
    (!cfg!(test) && crate::charprefs::character().is_some()).then(|| crate::charprefs::file("prefs.xml"))
}

/// GUI.dll's sound settings (FUN_100c573c's observers, FUN_100c5242 on): the volumes and the switches (off mutes) given
/// to the sound module (SandyInterface).
fn apply_sound(store: &Store, name: &str) {
    let v = store.get(name).cloned().unwrap_or_default();
    crate::audio::with(|m| apply_sound_to(m, name, &v));
}

/// One sound preference passed to the module as its `SoundOptionsMonitor_c` slot passes it.
pub fn apply_sound_to(m: &mut crate::audio::Module, name: &str, v: &Variant) {
    let (f, on) = (v.as_float(), v.as_bool());
    match name {
        "MasterVolume" => m.set_master_volume(f),
        "SoundFXOn" => m.set_master_fx_mute(!on),
        "FXVolume" => m.set_master_fx_volume(f),
        "MusicOn" => m.set_master_music_mute(!on),
        "MusicVolume" => m.set_master_music_volume(f),
        "VoiceSndFxOn" => m.set_master_player_fx_mute(!on),
        "VoiceSndFxVolume" => m.set_master_player_fx_volume(f),
        // (`SlotPrefBattlemusicModeChanged` 0x100c52d5: `SetBattleMusicMode` with the value as a whole number)
        "BattlemusicMode" => m.set_battle_music_mode(v.as_int32()),
        // (`SlotPrefSoundOnOffChanged` 0x100c5329: the whole sound system started (`InitializeSandy`) or shut
        // (`DeinitializeSandy`: the music and every sample stopped), each with a `GlobalSignals_c` +0x194 signal nothing
        // in this client listens to. Until 2026-11-21 this was `SetMasterMute`, which GUI.dll never calls: it silenced
        // the effects only, the music and the voices played on.)
        "SoundOnOff" if on => m.initialize_sandy(),
        "SoundOnOff" => m.deinitialize_sandy(),
        _ => {}
    }
}

/// The nine sound preferences passed on in `SoundOptionsMonitor_c::SlotInitialize`'s order (0x100c5541), each one the
/// store has.
pub fn apply_all_sound(m: &mut crate::audio::Module, store: &Store) {
    for name in SOUND {
        if let Some(v) = store.get(name) {
            apply_sound_to(m, name, v);
        }
    }
}

/// The preferences `SoundOptionsMonitor_c` (FUN_100c573c) observes.
const SOUND: [&str; 9] = ["SoundOnOff", "MasterVolume", "SoundFXOn", "FXVolume", "MusicOn", "MusicVolume", "BattlemusicMode", "VoiceSndFxOn", "VoiceSndFxVolume"];

/// The docks and the pictures that size them.
const DOCKS: [(&str, &str); 7] = [
    ("LeftWingDock", "GFX_GUI_CONTROLCENTER_WING_LEFT"),
    ("RightWingDock", "GFX_GUI_CONTROLCENTER_WING_RIGHT"),
    ("LeftBarDock", "GFX_GUI_CONTROLCENTER_BOTTOM_LEFT"),
    ("RightBarDock", "GFX_GUI_CONTROLCENTER_BOTTOM_RIGHT"),
    ("LeftTargetCtrlDock", "GFX_GUI_CONTROLCENTER_TARGET_BUTTON"),
    ("RightTargetCtrlDock", "GFX_GUI_CONTROLCENTER_TARGET_BUTTON"),
    ("RollupControllerDock", "GFX_GUI_ROLLUP_COLLAPSE_STATE1"),
];

pub struct ControlCenter {
    pub store: Store,
    /// Where the docks were laid out in the last frame.
    pub docks: crate::vitals::Docks,
    dirs: Vec<PathBuf>,
    tree: Tree,
    root: Id,
    popups: Vec<Popup>,
    /// The layers the menu rows and the mini toolbars were drawn on in the last frame ([`ControlCenter::raise`]).
    layers: Vec<egui::LayerId>,
    /// The player's files of values: the shared one ([`prefs_path`]) and the character's ([`character_prefs_path`]).
    prefs: PathBuf,
    character_prefs: Option<PathBuf>,
    /// The skin configuration it was made from ([`crate::skin::generation`]).
    generation: u64,
}

impl ControlCenter {
    /// The skin's control center, its values and menus.
    pub fn load(ctx: &egui::Context) -> Option<ControlCenter> {
        let generation = crate::skin::generation();
        let skin = crate::skin::skin(ctx)?;
        let dirs: Vec<PathBuf> = skin.dirs().into_iter().map(|d| d.to_path_buf()).collect();
        let game_default = crate::theme::game_dir().map(|g| g.join("cd_image/gui/Default"));
        let own = dirs.first().filter(|d| Some(*d) != game_default.as_ref()).cloned();
        let mut store = Store::load(game_default.as_deref(), own.as_deref());
        store.load_user(&prefs_path());
        let character_prefs = character_prefs_path();
        if let Some(own) = &character_prefs {
            store.load_user_character(own);
        }
        // (MAO_DVALUES=name=value;...: values set for a test, e.g. `cc_mini_toolbar=true`)
        if let Ok(list) = std::env::var("MAO_DVALUES") {
            for (name, value) in list.split(';').filter_map(|kv| kv.split_once('=')) {
                let v = match value.trim() {
                    "true" => Variant::from(true),
                    "false" => Variant::from(false),
                    t => t.parse::<f64>().map_or_else(|_| Variant::String(t.as_bytes().to_vec()), Variant::from),
                };
                store.set(name.trim(), v);
            }
            store.take_changed();
        }
        for (name, v) in store.numbers() {
            crate::prefs::set(&name, v);
        }
        for name in SOUND {
            if store.get(name).is_some() {
                apply_sound(&store, name);
            }
        }
        let (mut tree, root) = super::load_view(&dirs, "ControlCenter.xml", "")?;
        let measure = Measure { ctx: Some(ctx.clone()) };
        // (each dock the size of what goes in it)
        for (dock, picture) in DOCKS {
            if let (Some(id), Some(size)) = (tree.find(root, dock), skin.get(picture).map(|s| s.size)) {
                let p = super::geom::Point::new(size.x - 1.0, size.y - 1.0);
                // (the rollup's dock holds the `RollupArea` DockArea_c windows dock into, which takes the height to spare:
                // it pushes the right wing down to the screen's bottom)
                let max = if dock == "RollupControllerDock" { super::geom::Point::new(p.x, 16000.0) } else { p };
                tree.get_mut(id).control = Box::new(super::view::Spacer { min: p, max });
            }
        }
        for n in &mut tree.nodes {
            if n.control.class() == "CCMiniToolbar" {
                let sizes: Vec<egui::Vec2> = MINI_TOOLBAR.iter().map(|(_, _, off, _)| skin.get(off).map_or(egui::vec2(20.0, 20.0), |s| s.size)).collect();
                fit_mini_toolbar(n, &sizes);
                continue;
            }
            if let Some(m) = n.control.as_any_mut().downcast_mut::<CCMenuView>() {
                m.entries = super::menu::load_script(&dirs, &m.script);
                m.sizes = m.entries.iter().map(|e| button_size(&measure, Some(&skin), e)).collect();
                m.shown = vec![true; m.entries.len()];
            }
        }
        eprintln!("control center: {} views from {}", tree.nodes.len(), dirs.first().map_or(String::new(), |d| d.display().to_string()));
        Some(ControlCenter { store, docks: Default::default(), dirs, tree, root, popups: Vec::new(), layers: Vec::new(), prefs: prefs_path(), character_prefs, generation })
    }

    /// Made from another skin than the one now set (the theme or the skin folder was switched): to be made again. Its
    /// layout, menus, dock sizes and the skin's own default values are all the old skin's; the player's values are in
    /// their files already (saved as they change), so a new one reads them back.
    pub fn stale(&self) -> bool {
        self.generation != crate::skin::generation()
    }

    fn holds(&self, criteria: &str, stats: &BTreeMap<u32, i64>) -> bool {
        self.store.criteria(criteria, stats, &|_| None)
    }

    /// Runs an entry's actions for an event.
    fn run(&mut self, entry: &Entry, event: &str, stats: &BTreeMap<u32, i64>, out: &mut Output) {
        for block in entry.actions_for(event) {
            if !self.holds(&block.criteria, stats) {
                continue;
            }
            for a in &block.actions {
                match a {
                    Action::SetValue { name, value } => {
                        let v = if value.trim().is_empty() { Some(Variant::from(true)) } else { self.store.eval(value, stats, &|_| None) };
                        if let Some(v) = v {
                            self.store.set(name, v);
                        }
                    }
                    Action::CloseMenu => self.popups.clear(),
                    Action::UsePerk(template) => out.perks.push(*template),
                    // (FUN_10065798: run when invoked; a drag makes a macro of the line)
                    Action::RunChatScript(c, name) if event == "on_begin_drag" => out.macros.extend(super::menu::drag_macro(c, name)),
                    Action::RunChatScript(c, _) => out.commands.push(c.clone()),
                }
            }
        }
    }

    /// A click on an entry (`CCMenuEntry_c`'s invoke).
    fn invoke(&mut self, entry: &Entry, anchor: egui::Rect, opens: Opens, depth: usize, stats: &BTreeMap<u32, i64>, out: &mut Output) {
        if let Some(sub) = &entry.sub {
            // (a menu entry: its menu opens, or closes when it was open)
            let was_open = self.popups.get(depth).is_some_and(|p| p.owner.label == entry.label && p.owner.name == entry.name);
            for p in self.popups.drain(depth..).collect::<Vec<_>>() {
                self.run(&p.owner, "on_deactivate", stats, out);
            }
            if !was_open {
                let entries = super::menu::sub_entries(&self.dirs, sub);
                self.run(entry, "on_activate", stats, out);
                self.popups.push(Popup { entries, anchor, opens, owner: entry.clone() });
            }
            return;
        }
        if entry.actions_for("on_invoke").next().is_some() {
            let before = (!entry.name.is_empty()).then(|| self.store.get_bool(&entry.name));
            self.run(entry, "on_invoke", stats, out);
            // (an invoke that changed the entry's own value: its callback runs as below)
            if let Some(on) = before.filter(|&on| on != self.store.get_bool(&entry.name)) {
                self.run(entry, if on { "on_deactivate" } else { "on_activate" }, stats, out);
            }
        } else if !entry.name.is_empty() {
            let on = self.store.get_bool(&entry.name);
            self.store.set(&entry.name, Variant::from(!on));
            // (the entry's value changed: its `on_activate` actions run when it came on, `on_deactivate` when it went
            // off, as the entry's `DistributedValue_c` callback FUN_10065dd0 runs its lists +0x1e0 and +0x1f0
            // (FUN_10065255, each block by its criteria). The skin's menus close the other windows there while
            // `AutoCloseWindows` is on.)
            self.run(entry, if on { "on_deactivate" } else { "on_activate" }, stats, out);
        }
    }

    /// Shows the control center for a frame; `open` tells which of the client's windows are open.
    pub fn show(&mut self, ctx: &egui::Context, palette: &Palette, stats: &BTreeMap<u32, i64>, open: &dyn Fn(&str) -> bool) -> Output {
        let mut out = Output::default();
        // (the values changed since the last frame passed them on: the option panel's, which is drawn after the control
        // center, the chat commands' (`/dvalue`, `/setoption`) and the client's own. Until 2026-11-21 these were thrown
        // away here with the windows' below, so no option of the panel took effect or was saved.)
        let pending = self.store.take_changed();
        // (the client's windows into the values, without counting as changes; one asked for since the last frame is kept)
        for (dv, name) in WINDOWS {
            if !pending.iter().any(|p| p == dv) {
                self.store.set(dv, Variant::from(open(name)));
            }
        }
        self.store.take_changed();
        let store = &self.store;
        self.tree.apply_criteria(&|c| store.criteria(c, stats, &perk_count));
        // (the entries whose criteria hold, which size their rows)
        let mut resized = false;
        for n in &mut self.tree.nodes {
            if let Some(m) = n.control.as_any_mut().downcast_mut::<CCMenuView>() {
                let shown: Vec<bool> = m.entries.iter().map(|e| store.criteria(&e.criteria, stats, &|n| counted(n, e))).collect();
                resized |= shown != m.shown;
                m.shown = shown;
            }
        }
        if resized {
            self.tree.clear_cache();
        }
        let screen = ctx.content_rect();
        self.tree.measure = Measure { ctx: Some(ctx.clone()) };
        super::host::fit(&mut self.tree, self.root, screen.size());
        let skin = crate::skin::skin(ctx);
        let measure = self.tree.measure.clone();
        let env = Env { skin: skin.as_deref(), palette, measure: &measure };

        // the menu rows
        let menus: Vec<Id> = (0..self.tree.nodes.len()).filter(|&i| self.tree.get(i).control.as_any().is::<CCMenuView>() && self.tree.is_visible(i)).collect();
        let mut clicked: Option<(Entry, egui::Rect, Opens, usize)> = None;
        let mut dragged: Option<Entry> = None;
        self.layers.clear();
        for id in menus {
            let rect = super::host::screen_rect(&self.tree, id, screen.min);
            let Some(view) = self.tree.get(id).control.as_any().downcast_ref::<CCMenuView>() else { continue };
            let entries: Vec<(Entry, egui::Rect)> = view.places().0.into_iter().map(|(i, r)| (view.entries[i].clone(), r.translate(rect.min.to_vec2()))).collect();
            // (the control center is one window, put behind all the others: `ControlCenterModule_c::LoadMenues`,
            // 0x10068580, `Window::MoveToBack` after FUN_1006f911 made it. Its buttons on the background layer too, so a
            // window goes over all of it, not between its buttons and its strips.)
            let area = egui::Id::unique(("cc-menu", id));
            self.layers.push(egui::LayerId::new(egui::Order::Background, area));
            egui::Area::new(area).fixed_pos(rect.min).order(egui::Order::Background).show(ctx, |ui| {
                for (e, r) in &entries {
                    let (click, drag) = self.button(ui, &env, e, *r);
                    if let Some(c) = click {
                        clicked = Some((e.clone(), c, Opens::from_button(rect, c, screen), 0));
                    }
                    if drag {
                        dragged = Some(e.clone());
                    }
                }
            });
        }

        // the mini toolbars
        let toolbars: Vec<Id> = (0..self.tree.nodes.len()).filter(|&i| self.tree.get(i).control.as_any().is::<MiniToolbar>() && self.tree.is_visible(i)).collect();
        let mut flipped = Vec::new();
        for id in toolbars {
            let rect = super::host::screen_rect(&self.tree, id, screen.min);
            let Some(bar) = self.tree.get(id).control.as_any().downcast_ref::<MiniToolbar>() else { continue };
            let sizes = bar.sizes.clone();
            let area = egui::Id::unique(("cc-mini-toolbar", id));
            self.layers.push(egui::LayerId::new(egui::Order::Background, area));
            egui::Area::new(area).fixed_pos(rect.min).order(egui::Order::Background).show(ctx, |ui| {
                let mut x = rect.left();
                for ((dv, tip_text, off, on), size) in MINI_TOOLBAR.iter().zip(&sizes) {
                    let r = egui::Rect::from_min_size(egui::pos2(x, rect.top()), *size);
                    x += size.x;
                    let response = ui.interact(r, ui.scope_id().with(("mini", *dv)), egui::Sense::click());
                    let value = self.store.get_bool(dv);
                    let picture = if value || response.hovered() || response.is_pointer_button_down_on() { on } else { off };
                    if let Some(skin) = env.skin {
                        let colour = if value { Colour::SELECTED } else { Colour::DEFAULT };
                        skin.draw_in(ui.painter(), picture, r, colour.rgb(palette));
                    }
                    super::tooltip::hover(ui.ctx(), &env, response.id.with("tip"), response.hovered().then_some(response.id), tip_text, "");
                    if response.clicked() {
                        flipped.push((*dv, !value));
                    }
                }
            });
        }
        for (dv, v) in flipped {
            self.store.set(dv, Variant::from(v));
        }

        // the open menus
        let mut depth = 0;
        while depth < self.popups.len() {
            let p = &self.popups[depth];
            let entries: Vec<Entry> = p.entries.iter().filter(|e| self.store.criteria(&e.criteria, stats, &|n| counted(n, e))).cloned().collect();
            let height = button_height(skin.as_deref());
            // (a menu's entries are text buttons, its widest label's width; a perk menu's have the perk's icon at their
            // left, a square of the row's height)
            let pictured = if entries.iter().any(|e| e.perk().is_some()) { height } else { 0.0 };
            let width = entries.iter().map(|e| button_size(&measure, None, &Entry { icon: String::new(), ..e.clone() }).x + pictured).fold(60.0, f32::max);
            let total = height * entries.len() as f32;
            // (a menu from a button in a row opens above it, from a button in a column out of the column's side; one from
            // a menu entry beside it, to the side its own menu went)
            let at = popup_at(p.opens, p.anchor, egui::vec2(width, total), depth > 0, screen);
            let sub_opens = p.opens.of_sub_menu();
            egui::Area::new(egui::Id::unique(("cc-popup", depth))).fixed_pos(at).order(egui::Order::Foreground).show(ctx, |ui| {
                // (the menu's area takes its whole room: its entries are drawn and hit by their own rects, which leave
                // the area of no size, and egui then counts the pointer as over nothing. A press on an entry also went
                // to the world, whose mouse look took the pointer as soon as it moved: a perk could not be dragged out.)
                ui.expand_to_include_rect(egui::Rect::from_min_size(at, egui::vec2(width, total)));
                ui.painter().rect_filled(egui::Rect::from_min_size(at, egui::vec2(width, total)), 0.0, egui::Color32::from_black_alpha(170));
                for (i, e) in entries.iter().enumerate() {
                    let r = egui::Rect::from_min_size(at + egui::vec2(0.0, i as f32 * height), egui::vec2(width, height));
                    let (click, drag) = self.button(ui, &env, e, r);
                    if let Some(c) = click {
                        clicked = Some((e.clone(), c, sub_opens, depth + 1));
                    }
                    if drag {
                        dragged = Some(e.clone());
                    }
                }
            });
            depth += 1;
        }

        // (a click elsewhere closes the menus)
        if clicked.is_none() && !self.popups.is_empty() && ctx.input(|i| i.pointer.primary_clicked()) && !ctx.is_pointer_over_egui() {
            for p in std::mem::take(&mut self.popups) {
                self.run(&p.owner, "on_deactivate", stats, &mut out);
            }
        }
        if let Some((entry, rect, opens, depth)) = clicked {
            self.invoke(&entry, rect, opens, depth, stats, &mut out);
        }
        // (an entry that begins a drag runs its `on_begin_drag` actions, the entry's list +0x1d0; a perk menu's entry is
        // taken up as the perk action, as one is from the Actions window, to be put on a shortcut bar or a hotbar)
        if let Some(entry) = dragged {
            if let Some(template) = entry.perk() {
                let name = crate::actions::perk_name(template).unwrap_or_else(|| entry.label.clone());
                egui::DragAndDrop::set_payload(ctx, crate::hotbar::Action::Special { id: template, name, icon: None });
            }
            self.run(&entry, "on_begin_drag", stats, &mut out);
        }

        // the docks, for `vitals.rs`
        let dock = |name: &str| self.tree.find(self.root, name).filter(|&id| self.tree.is_visible(id)).map(|id| super::host::screen_rect(&self.tree, id, screen.min));
        let on = |name: &str| self.store.get_bool("cc_section1") && self.store.get_bool(name);
        self.docks = crate::vitals::Docks {
            left_wing: dock("LeftWingDock"),
            right_wing: dock("RightWingDock"),
            left_bar: dock("LeftBarDock"),
            right_bar: dock("RightBarDock"),
            rollup: dock("RollupControllerDock"),
            left_target: dock("LeftTargetCtrlDock"),
            right_target: dock("RightTargetCtrlDock"),
            compass: on("cc_compass"),
            health: on("cc_health_bar"),
            nano: on("cc_nano_bar"),
            xp: on("cc_xp_bar"),
            alien_xp: on("cc_alienxp_bar"),
        };

        // the values the menus changed this frame and the rest since the last
        let mut names = pending;
        for name in self.store.take_changed() {
            if !names.contains(&name) {
                names.push(name);
            }
        }
        if self.pass_changes(names, &mut out) {
            self.store.save_user_split(&self.prefs, self.character_prefs.as_deref());
        }
        out
    }

    /// Changed values passed on (the `DistributedValue_c` observers): the client's windows, the sound, the preferences
    /// the rest of the client reads and `out.changed`; whether the player's file is to be saved.
    fn pass_changes(&mut self, names: Vec<String>, out: &mut Output) -> bool {
        let mut save = false;
        for name in names {
            if let Some((_, w)) = WINDOWS.iter().find(|(dv, _)| *dv == name) {
                out.windows.push((w, self.store.get_bool(&name)));
            } else {
                save = true;
            }
            if SOUND.contains(&name.as_str()) {
                apply_sound(&self.store, &name);
            }
            if let Some(v) = self.store.get(&name).filter(|v| !matches!(v, Variant::String(_) | Variant::Void)) {
                crate::prefs::set(&name, v.as_double());
                out.changed.push((name.clone(), v.as_double()));
            }
            if name == "ToggleAllEffects" {
                let on = self.store.get_bool(&name);
                for effect in ALL_EFFECTS {
                    self.store.set_user(effect, Variant::Int32(i32::from(on)));
                }
            }
        }
        save
    }

    /// Puts the menu rows and the mini toolbars over the wings (`vitals::show_docked` raises the strips and its buttons the
    /// same way): all of them on the background layer, under every window, as the original's one control center window
    /// behind the others.
    pub fn raise(&self, ctx: &egui::Context) {
        for layer in &self.layers {
            ctx.move_to_top(*layer);
        }
    }

    /// One entry's button: the strip for its state and its label; the rect when it was clicked, and whether a drag
    /// began on it.
    fn button(&self, ui: &mut egui::Ui, env: &Env, e: &Entry, r: egui::Rect) -> (Option<egui::Rect>, bool) {
        let response = ui.interact(r, ui.scope_id().with((&e.name, &e.label, r.min.x as i32, r.min.y as i32)), egui::Sense::click_and_drag());
        let drag = response.drag_started();
        let on = e.mode == Mode::Toggle && self.store.get_bool(&e.name);
        let strip = if response.is_pointer_button_down_on() || on {
            "GFX_GUI_CONTROLCENTER_BUTTON03"
        } else if response.hovered() {
            "GFX_GUI_CONTROLCENTER_BUTTON02"
        } else {
            "GFX_GUI_CONTROLCENTER_BUTTON01"
        };
        let painter = ui.painter();
        if !env.skin.is_some_and(|s| s.three_slice(painter, strip, r, egui::Color32::WHITE)) {
            painter.rect_filled(r.shrink(1.0), 2.0, if response.hovered() { egui::Color32::from_gray(70) } else { egui::Color32::from_gray(40) });
        }
        // (the `bgicon` picture, at its own size in the middle of the frame and under the label (`SetBackgroundIcon`),
        // brighter under the pointer or while on; the label then shows only under the pointer (`UpdateBgIconFade`,
        // 0x1012808f, shows the text view only while the pointer's fade is up): the Default skin's pictured pills read
        // as pictures until pointed at)
        let mut pictured = false;
        if let Some(skin) = env.skin.filter(|s| !e.icon.is_empty() && s.has(&e.icon)) {
            let tint = if on || response.is_pointer_button_down_on() { egui::Color32::WHITE } else if response.hovered() { egui::Color32::from_gray(235) } else { egui::Color32::from_gray(190) };
            if let Some(size) = skin.get(&e.icon).map(|s| s.size) {
                skin.draw_in(painter, &e.icon, egui::Rect::from_center_size(r.center(), size), tint);
                pictured = true;
            }
        }
        // (a perk menu's entry: the perk's icon in a square at the left, as its shortcut shows it; the label in the rest)
        let mut r = r;
        if let Some(template) = e.perk() {
            let square = egui::Rect::from_min_size(r.min, egui::vec2(r.height(), r.height())).shrink(1.0);
            let action = crate::hotbar::Action::Special { id: template, name: String::new(), icon: None };
            if let Some((texture, _)) = crate::shortcutbar::icon_id(&action).and_then(|id| super::pictures::picture(ui.ctx(), &format!("rdb://{id}"))) {
                painter.image(texture, square, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
            }
            r.min.x += r.height();
        }
        let mut label = TextView::new(&e.label);
        label.colour = Colour::WHITE;
        label.font = FontId::NORMAL;
        let text = label.preferred(env.measure, false).unwrap_or_default();
        let text_rect = egui::Rect::from_min_size(egui::pos2(r.center().x - (text.x + 1.0) / 2.0, r.center().y - (text.y + 1.0) / 2.0), egui::vec2(text.x + 1.0, text.y + 1.0));
        if !pictured || response.hovered() {
            label.paint(&Paint { painter, env, rect: text_rect, hovered: false, pressed: false, enabled: true });
        }
        tip(ui, env, &response, e);
        (response.clicked().then_some(r), drag)
    }
}

/// An entry's tip while the pointer rests on its button (`tooltip`, `tooltip_body`; the window controller's tip).
fn tip(ui: &egui::Ui, env: &Env, response: &egui::Response, e: &Entry) {
    let source = response.id.with("tip");
    super::tooltip::hover(ui.ctx(), env, source, response.hovered().then_some(response.id), &e.tooltip, &e.tooltip_body);
}


/// `active_item_count` in an entry's criteria: the actions the game fills the entry's menu with (`menu::active_item_count`).
fn counted(name: &str, entry: &Entry) -> Option<Variant> {
    (name == "active_item_count").then(|| Variant::from(super::menu::active_item_count(entry)))
}

/// `active_item_count` in the control center's own views: the one that asks it is the AOU skins' perk button
/// (`<CCMenu criteria="active_item_count>0" script="CCPerkMenu.xml">`), whose menu holds the perk actions.
fn perk_count(name: &str) -> Option<Variant> {
    (name == "active_item_count").then(|| Variant::from(crate::actions::perk_menu().len() as i32))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The wing buttons' menus come out of the wing's side towards the screen's middle, half a button higher than the
    /// button's top; a row's open upward; an entry's go on to the side their menu went.
    /// The mini toolbar's row is as long as the rollup column, its buttons grown alike.
    #[test]
    fn the_mini_toolbar_is_as_long_as_the_column() {
        let sizes = fit_toolbar(&[egui::vec2(19.0, 19.0); 10], crate::rollup::WIDTH);
        let long: f32 = sizes.iter().map(|s| s.x).sum();
        assert!((long - crate::rollup::WIDTH).abs() < 0.01, "{long}");
        assert!(sizes.iter().all(|s| s.y == 24.0), "{sizes:?}");
        assert!(fit_toolbar(&[], 240.0).is_empty());
    }

    #[test]
    fn wing_menus_open_out_of_the_side() {
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(960.0, 720.0));
        let column = |x: f32| egui::Rect::from_min_size(egui::pos2(x, 550.0), egui::vec2(80.0, 130.0));
        let left_button = egui::Rect::from_min_size(egui::pos2(15.0, 560.0), egui::vec2(80.0, 20.0));
        let right_button = egui::Rect::from_min_size(egui::pos2(860.0, 560.0), egui::vec2(80.0, 20.0));
        assert_eq!(Opens::from_button(column(15.0), left_button, screen), Opens::Right);
        assert_eq!(Opens::from_button(column(860.0), right_button, screen), Opens::Left);
        let bar = egui::Rect::from_min_size(egui::pos2(0.0, 700.0), egui::vec2(400.0, 20.0));
        assert_eq!(Opens::from_button(bar, egui::Rect::from_min_size(egui::pos2(50.0, 700.0), egui::vec2(50.0, 20.0)), screen), Opens::Above);
        let size = egui::vec2(90.0, 154.0);
        assert_eq!(popup_at(Opens::Right, left_button, size, false, screen), egui::pos2(95.0, 560.0 - 10.0 - 154.0));
        assert_eq!(popup_at(Opens::Left, right_button, size, false, screen), egui::pos2(770.0, 560.0 - 10.0 - 154.0));
        assert_eq!(popup_at(Opens::Above, left_button, size, false, screen), egui::pos2(15.0, 560.0 - 154.0));
        // (an entry's menu: beside it, its bottom the entry's, on the side its menu went)
        assert_eq!(Opens::Left.of_sub_menu(), Opens::Left);
        assert_eq!(Opens::Above.of_sub_menu(), Opens::Right);
        assert_eq!(popup_at(Opens::Left, right_button, size, true, screen), egui::pos2(770.0, 580.0 - 154.0));
        // (kept on the screen)
        assert_eq!(popup_at(Opens::Left, egui::Rect::from_min_size(egui::pos2(20.0, 100.0), egui::vec2(80.0, 20.0)), size, false, screen), egui::pos2(0.0, 0.0));
    }

    /// A value changed between two frames (by the option panel, drawn after the control center, or by `/dvalue` and
    /// `/setoption`) is passed on in the next frame and saved, not thrown away with the windows' values as it was until
    /// 2026-11-21 (when no option of the panel took effect or was kept); a window asked for so opens.
    #[test]
    fn a_value_changed_between_frames_is_passed_on_and_saved() {
        let dir = std::env::temp_dir().join(format!("mao-cc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let prefs = dir.join("prefs.xml");
        let mut tree = Tree::default();
        let root = tree.add(crate::gui::view::Node::new("ControlCenter", Box::new(crate::gui::view::Plain)));
        let mut cc = ControlCenter { store: Store::default(), docks: Default::default(), dirs: Vec::new(), tree, root, popups: Vec::new(), layers: Vec::new(), prefs: prefs.clone(), character_prefs: None, generation: 0 };
        cc.store.set("MusicVolume", Variant::Float(1.0));
        cc.store.take_changed();
        let ctx = egui::Context::default();
        let palette = crate::theme::Palette::built_in();
        let stats = BTreeMap::new();
        let frame = |cc: &mut ControlCenter| {
            let mut out = Output::default();
            let _ = ctx.run_ui(Default::default(), |ui| out = cc.show(ui.ctx(), &palette, &stats, &|_| false));
            out
        };
        let out = frame(&mut cc);
        assert!(out.changed.is_empty() && out.windows.is_empty() && !prefs.exists());
        // (the panel slides the music down and a command opens the inventory, after the control center was drawn)
        cc.store.set_user("MusicVolume", Variant::Float(0.25));
        cc.store.set("inventory_window", Variant::from(true));
        let out = frame(&mut cc);
        assert_eq!(out.changed.iter().find(|c| c.0 == "MusicVolume").map(|c| c.1), Some(0.25));
        assert!(out.windows.contains(&("inventory", true)));
        assert_eq!(crate::prefs::get("MusicVolume"), Some(0.25));
        let saved = std::fs::read_to_string(&prefs).unwrap();
        assert!(saved.contains("name=\"MusicVolume\" value='0.250000'"), "{saved}");
        // (read back as the next start reads it)
        let mut again = Store::default();
        again.load_user(&prefs);
        assert_eq!(again.get("MusicVolume").map(Variant::as_float), Some(0.25));
        // (nothing new: nothing passed on)
        let out = frame(&mut cc);
        assert!(out.changed.is_empty() && out.windows.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The sound preferences passed to the sound module as they change are `SoundOptionsMonitor_c`'s nine.
    #[test]
    fn the_sound_preferences_are_the_monitors_nine() {
        let mut names = SOUND.to_vec();
        names.sort_unstable();
        assert_eq!(names, ["BattlemusicMode", "FXVolume", "MasterVolume", "MusicOn", "MusicVolume", "SoundFXOn", "SoundOnOff", "VoiceSndFxOn", "VoiceSndFxVolume"]);
    }

    /// `MAO_GAME`: every window the game's own menus name (`*_window` and the Team menu's `team_view`, in
    /// `cd_image/gui/Default/ActionMenu`) is one of the client's windows.
    /// A window's menu entry turned on runs its `on_activate` actions (FUN_10065dd0): with `AutoCloseWindows` on, the
    /// game's character menu closes the other windows; with it off (the game's default) nothing else changes.
    #[test]
    fn auto_close_windows_closes_the_others() {
        let doc = crate::gui::xml::parse(
            r#"<Menu><MenuEntry label="Skills" name="skill_window">
		<Actions criteria="dvalue:AutoCloseWindows" event="on_activate">
			<SetValue name="wear_window" value="false"/>
			<SetValue name="nano_window" value="false"/>
		</Actions>
	</MenuEntry></Menu>"#,
        );
        let entry = crate::gui::menu::entries(&doc[0].children).remove(0);
        let stats = BTreeMap::new();
        for auto in [false, true] {
            let mut cc = ControlCenter { store: Store::default(), docks: Default::default(), dirs: Vec::new(), tree: Tree::default(), root: 0, popups: Vec::new(), layers: Vec::new(), prefs: PathBuf::new(), character_prefs: None, generation: 0 };
            cc.store.set("AutoCloseWindows", Variant::from(auto));
            cc.store.set("wear_window", Variant::from(true));
            cc.store.set("nano_window", Variant::from(true));
            cc.invoke(&entry, egui::Rect::NOTHING, Opens::Above, 0, &stats, &mut Output::default());
            assert!(cc.store.get_bool("skill_window"));
            assert_eq!((cc.store.get_bool("wear_window"), cc.store.get_bool("nano_window")), (!auto, !auto));
            // (turned off again: no activate actions)
            cc.store.set("wear_window", Variant::from(true));
            cc.invoke(&entry, egui::Rect::NOTHING, Opens::Above, 0, &stats, &mut Output::default());
            assert!(!cc.store.get_bool("skill_window") && cc.store.get_bool("wear_window"));
        }
    }

    #[test]
    fn the_games_menus_open_the_clients_windows() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let dir = std::path::Path::new(&game).join("cd_image/gui/Default/ActionMenu");
        let mut names = std::collections::BTreeSet::new();
        for f in std::fs::read_dir(&dir).unwrap().flatten().filter(|f| f.path().extension().is_some_and(|e| e == "xml")) {
            let text = std::fs::read_to_string(f.path()).unwrap();
            for part in text.split("name=\"").skip(1) {
                let name = &part[..part.find('"').unwrap()];
                if name.ends_with("_window") || name == "team_view" {
                    names.insert(name.to_string());
                }
            }
        }
        assert!(names.len() > 20);
        for name in names {
            assert!(WINDOWS.iter().any(|(dv, _)| *dv == name), "{name}");
        }
    }

    /// A control center made before the skin's folders were set again (a theme switched in the game) is stale: the frame
    /// makes it again from the new skin. (Only that much: the other tests set skins too, at the same time.)
    #[test]
    fn a_theme_switch_makes_the_control_center_stale() {
        let ctx = egui::Context::default();
        let cc = ControlCenter { store: Store::default(), docks: Default::default(), dirs: Vec::new(), tree: Tree::default(), root: 0, popups: Vec::new(), layers: Vec::new(), prefs: PathBuf::new(), character_prefs: None, generation: crate::skin::generation() };
        crate::skin::configure(&ctx, Vec::new());
        assert!(cc.stale());
    }

    /// A menu view's entries one above the other, as wide as the widest (hidden ones count) with 4 pixels under each,
    /// as `ControlMenu_c` lays them (the game's own Default skin's columns of pills); this client's own entry beside the
    /// one it follows.
    #[test]
    fn a_menu_view_is_a_column_with_the_own_entries_beside() {
        let doc = crate::gui::xml::parse(r#"<Menu><MenuEntry name="a" label="A"/><MenuEntry name="skill_window" label="Skills"/><MenuEntry name="c" label="C"/></Menu>"#);
        let menu = doc.iter().find(|e| e.name.eq_ignore_ascii_case("menu")).unwrap();
        let mut entries: Vec<Entry> = menu.children.iter().map(Entry::from_element).collect();
        let own = crate::gui::menu::own_entry(&entries[1]).unwrap();
        entries.insert(2, own);
        let mut view = CCMenuView { script: String::new(), entries, sizes: vec![egui::vec2(30.0, 20.0), egui::vec2(40.0, 20.0), egui::vec2(50.0, 20.0), egui::vec2(100.0, 22.0)], shown: vec![true, true, true, false] };
        let (places, size) = view.places();
        let at: Vec<(usize, [f32; 4])> = places.iter().map(|(i, r)| (*i, [r.min.x, r.min.y, r.width(), r.height()])).collect();
        // (the hidden fourth entry still sets the width; the own entry goes beside "Skills")
        assert_eq!(at, vec![(0, [0.0, 0.0, 100.0, 20.0]), (1, [0.0, 24.0, 40.0, 20.0]), (2, [40.0, 24.0, 50.0, 20.0])]);
        assert_eq!(size, egui::vec2(100.0, 48.0));
        assert_eq!(view.preferred(&Measure::default(), false).map(|p| (p.x, p.y)), Some((99.0, 47.0)));
        view.shown = vec![false; 4];
        assert_eq!(view.places().0.len(), 0);
    }

    /// `MAO_GAME`: with the mini toolbar switched off (`cc_mini_toolbar`), the rollup dock begins at the screen's
    /// top, in the game's own skin and in the bundled ones; with it on, under the toolbar's row. Until 2027-01-02
    /// the hidden toolbar kept its row, and the column of docked windows began 25 pixels down under nothing.
    #[test]
    fn the_rollup_dock_begins_at_the_top_without_the_mini_toolbar() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let default = std::path::Path::new(&game).join("cd_image/gui/Default");
        let mut skins = vec![("Default".to_string(), vec![default.clone()], None)];
        if let Some(bundled) = crate::theme::bundled_gui_dir() {
            skins.extend(["AOU_CYT", "AOU_Translucent", "AOU_Slim_CNI", "AOU_Slim_CNT"].map(|s| (s.to_string(), vec![bundled.join(s), default.clone()], Some(bundled.join(s)))));
        }
        for (skin, dirs, own) in skins {
            let dock_top = |toolbar: bool| {
                let mut store = Store::load(Some(&default), own.as_deref());
                for (name, on) in [("cc_mini_toolbar", toolbar), ("cc_rollup_panel", true), ("cc_section1", true)] {
                    store.set(name, Variant::from(on));
                }
                let (mut tree, root) = crate::gui::load_view(&dirs, "ControlCenter.xml", "").unwrap();
                for n in &mut tree.nodes {
                    if n.control.class() == "CCMiniToolbar" {
                        fit_mini_toolbar(n, &[egui::vec2(20.0, 20.0); 10]);
                    }
                }
                let dock = tree.find(root, "RollupControllerDock").unwrap();
                tree.get_mut(dock).control = Box::new(crate::gui::view::Spacer { min: crate::gui::geom::Point::new(14.0, 14.0), max: crate::gui::geom::Point::new(14.0, 16000.0) });
                let stats = BTreeMap::from([(54u32, 50i64), (389, 0xff)]);
                tree.apply_criteria(&|c| store.criteria(c, &stats, &perk_count));
                crate::gui::host::fit(&mut tree, root, egui::vec2(1280.0, 800.0));
                assert!(tree.is_visible(dock), "{skin}");
                crate::gui::host::screen_rect(&tree, dock, egui::pos2(0.0, 0.0)).top()
            };
            assert!(dock_top(true) >= 19.0, "{skin}: {}", dock_top(true));
            assert_eq!(dock_top(false), 0.0, "{skin}");
        }
    }

    /// The mini toolbar switched while playing: the views are laid out again, so the toolbar comes into its row over
    /// the rollup dock, and goes with its row when it is switched off. Until 2027-01-02 a switch left the layout as
    /// it was (the control center was laid out only when the screen's size changed): the toolbar, which had given up
    /// its room, stood as a sliver in the screen's corner with the column of docked windows over it.
    #[test]
    fn a_switched_mini_toolbar_is_laid_out_again() {
        let xml = r#"<root><View view_layout="horizontal"><VLayoutSpacer/><View h_alignment="RIGHT" view_layout="vertical"><CCMiniToolbar activate_criteria="dvalue:on"/><View name="RollupControllerDock"/></View></View></root>"#;
        let (mut tree, root) = crate::gui::load(xml, "").unwrap();
        for n in &mut tree.nodes {
            if n.control.class() == "CCMiniToolbar" {
                fit_mini_toolbar(n, &[egui::vec2(20.0, 20.0); 10]);
            }
        }
        let bar = (0..tree.nodes.len()).find(|&i| tree.get(i).control.as_any().is::<MiniToolbar>()).unwrap();
        let dock = tree.find(root, "RollupControllerDock").unwrap();
        tree.get_mut(dock).control = Box::new(crate::gui::view::Spacer { min: crate::gui::geom::Point::new(14.0, 14.0), max: crate::gui::geom::Point::new(14.0, 16000.0) });
        let mut rects = |on: bool| {
            tree.apply_criteria(&|_| on);
            crate::gui::host::fit(&mut tree, root, egui::vec2(1280.0, 800.0));
            let rect = |id| crate::gui::host::screen_rect(&tree, id, egui::pos2(0.0, 0.0));
            (rect(bar), rect(dock))
        };
        assert_eq!(rects(false).1.top(), 0.0);
        let (bar_on, dock_on) = rects(true);
        assert_eq!((bar_on.left(), bar_on.right(), bar_on.top()), (1280.0 - crate::rollup::WIDTH, 1280.0, 0.0));
        assert_eq!(dock_on.top(), bar_on.bottom());
        assert!(dock_on.top() >= 19.0, "{dock_on:?}");
        assert_eq!(rects(false).1.top(), 0.0);
    }

    /// The bundled AOU skins' control centers: their menu rows show (the values from the game's Default and the skin's
    /// LoginPrefs) and hold their scripts' buttons. Needs `MAO_GAME` for the Default values.
    #[test]
    fn the_aou_control_center_has_its_menus() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let Some(bundled) = crate::theme::bundled_gui_dir() else { return };
        let default = std::path::Path::new(&game).join("cd_image/gui/Default");
        for skin in ["AOU_CYT", "AOU_Translucent", "AOU_Slim_CNI", "AOU_Slim_CNT"] {
            let dir = bundled.join(skin);
            let dirs = vec![dir.clone(), default.clone()];
            let store = Store::load(Some(&default), Some(&dir));
            let (mut tree, root) = crate::gui::load_view(&dirs, "ControlCenter.xml", "").unwrap();
            for n in &mut tree.nodes {
                if let Some(m) = n.control.as_any_mut().downcast_mut::<CCMenuView>() {
                    m.entries = crate::gui::menu::load_script(&dirs, &m.script);
                    m.sizes = m.entries.iter().map(|e| button_size(&Measure::default(), None, e)).collect();
                    m.shown = vec![true; m.entries.len()];
                }
            }
            let stats = BTreeMap::from([(54u32, 50i64), (389, 0xff)]);
            tree.apply_criteria(&|c| store.criteria(c, &stats, &perk_count));
            crate::gui::host::fit(&mut tree, root, egui::vec2(1280.0, 800.0));
            let menus: Vec<(String, bool, usize, egui::Rect)> = (0..tree.nodes.len())
                .filter_map(|i| tree.get(i).control.as_any().downcast_ref::<CCMenuView>().map(|m| (m.script.clone(), tree.is_visible(i), m.entries.len(), crate::gui::host::screen_rect(&tree, i, egui::pos2(0.0, 0.0)))))
                .collect();
            println!("{skin}: {menus:?}");
            assert!(menus.iter().any(|(_, shown, n, r)| *shown && *n > 0 && r.width() > 10.0), "{skin}");
        }
    }
}
