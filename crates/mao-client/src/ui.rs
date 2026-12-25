//! The interface drawn over the world: the heads-up display (where you are,
//! labels over the whompah booths) and the options window
//! (window mode, size, keys). `egui` does the widgets; the look is the AOU
//! mod's translucent theme: dark warm panels with silver and gold accents.

use std::time::Instant;

use mao_render::glam::Vec3;
use mao_render::{wgpu, Gpu};
use winit::event::WindowEvent;
use winit::window::Window;

use crate::settings::{Action, Settings, WindowMode, ACTIONS};
use crate::gear::{GearItem, GearWindow};
use crate::hotbar::{self, Hotbars};
use crate::theme::{self, Palette};

/// A Whom-Pah booth (or an interior's way out) and what is known of where it leads: a line of the Whom-Pah window and a
/// dot of the corner map. Until 2026-11-15 it was also drawn as a tag floating over the booth.
pub struct Label {
    pub world: Vec3,
    pub text: String,
}

/// A fight line's floating text: Gamecode FUN_10012c3e, after each feedback event's line, makes its amount (`"%d"`) over the
/// event's character as effect 0x2f5a (FUN_10011171), a `_GfxControlFont_t` (kind 2014, FUN_100df982; words FUN_100df218):
/// its text set (FUN_100df37e) as a row of glyph sprites centred on the place, 1.5 above it (0x1015e7ac), each glyph 12 of the
/// font's pixels high at 0.01 a pixel (word 28, 0x1016ce20); its run (FUN_100df059) lifts it 0.4 a second (word 29) for its
/// life of 1.3 s (word 26); its colour (SetColor, FUN_100df166) is the event's from the table at 0x10157b08, start and end
/// alike. Over one's own character it is made only with the third-person camera (DAT_102e1640); in first person the original
/// sends AFCM module 0x19's message 0x3b instead (FUN_100044c2: the amount and the colour's index), which GUI.dll's
/// `RenderTextModule_t::DamageTextMessage` (0x1004b4f2) makes a flat screen text of: `"%d"` in font 2, centred 50 pixels
/// from the left plus a random -20..20 and 20 above its y of DAT_102761c0, rising 70 pixels over its 2.3 s (FUN_1004b357,
/// FUN_1004b112). DAT_102761c0 is never written (in .bss; that read is its only reference), so the text always stands
/// above the screen's top edge and is never seen: the client, drawing nothing there, shows the same. The glyphs are the
/// effect's material 40's, by a table Gamecode fills at run time (0x102c5608, not in the file): the client's own font stands in for them, a guess at the look.
pub struct CombatText {
    pub world: Vec3,
    pub text: String,
    /// ARGB.
    pub colour: u32,
    pub own: bool,
    pub born: Instant,
}

/// A floating fight text's life (word 26 of effect 0x2f5a), its rise a second (word 29), how far above the place its glyphs
/// stand (0x1015e7ac) and their height (12 pixels at word 28's 0.01).
pub const COMBAT_TEXT_LIFE: f32 = 1.3;
pub const COMBAT_TEXT_RISE: f32 = 0.4;
pub const COMBAT_TEXT_LIFT: f32 = 1.5;
pub const COMBAT_TEXT_HEIGHT: f32 = 0.12;

/// Where a floating fight text's middle stands `age` seconds after it was made over `world` (Z up), and its glyphs' top.
pub fn combat_text_place(world: Vec3, age: f32) -> (Vec3, Vec3) {
    let middle = world + Vec3::new(0.0, 0.0, COMBAT_TEXT_LIFT + COMBAT_TEXT_RISE * age);
    (middle, middle + Vec3::new(0.0, 0.0, COMBAT_TEXT_HEIGHT * 0.5))
}

/// What the display shows besides the options.
#[derive(Default)]
pub struct Hud {
    /// The playfield's name.
    pub location: String,
    /// Where the character stands (x, height, z), the way it faces, and the camera's yaw (for the map).
    pub position: Option<[f32; 3]>,
    /// The playfield the character is in (for the planet map).
    pub playfield: u32,
    /// The waypoint uploaded from a mission (`missionlog.rs`): its playfield and place, server coordinates; and the
    /// mission or the terminal's offer it is of.
    pub waypoint: Option<(u32, [f32; 3])>,
    pub waypoint_of: Option<(u32, u32)>,
    pub heading: f32,
    pub camera_yaw: f32,
    /// The character's name and stats (by stat number), for the Stats window.
    pub character_name: String,
    pub stats: std::collections::BTreeMap<u32, i64>,
    /// What each shown value is made of (for the hover text of the Skills window).
    pub stat_parts: std::collections::BTreeMap<u32, crate::derived::Breakdown>,
    /// Who is about, for the map: (x, z) and what.
    pub map_dots: Vec<([f32; 2], crate::automap::DotKind)>,
    pub pf_dots: Vec<([f32; 2], crate::automap::PfKind)>,
    /// The playfield's Notum Wars tower sites, for the map (`mao_net::landcontrol`).
    pub towers: Vec<mao_net::landcontrol::Tower>,
    /// The playfield's land-control map (`N3Msg_GetLandControlBitmap`) and the character's district, its name and land
    /// control level range (`N3Msg_GetLCDistrictInfo`), for the map's land-control view.
    pub land_map: Option<std::sync::Arc<mao_formats::landcontrolmap::LandControlMap>>,
    pub lc_district: Option<(String, i32, i32)>,
    /// The names floating over the characters and creatures near.
    pub nameplates: Vec<crate::nametag::Tag>,
    /// The fight lines' floating texts ([`CombatText`]), and whether the camera is in first person (one's own are not drawn then).
    pub combat_texts: Vec<CombatText>,
    pub first_person: bool,
    pub labels: Vec<Label>,
    /// The friends list.
    pub friends: Vec<crate::friends::Friend>,
    /// The character's nano programs.
    pub programs: Vec<crate::nanoprograms::Program>,
    /// The character's perk actions (the server's list), for the Action window.
    pub perk_actions: Vec<crate::actions::PerkAction>,
    /// The duel challenge in the air: counted with every duel message, and the one to show (received or one's own,
    /// and the other character's name).
    pub duel: (u32, Option<(bool, String)>),
    /// The special attacks the server listed for the character that have an action (`None`: not told yet).
    pub specials: Option<Vec<crate::actions::Special>>,
    /// The perk records and the ranks the character owns (the perk window's lists).
    pub perk_state: crate::perks::PerkState,
    /// The open container (corpse, bag).
    pub loot: Vec<crate::loot::LootView>,
    /// One's own open backpacks.
    pub bags: Vec<crate::loot::LootView>,
    pub loot_preview: std::sync::Mutex<Option<crate::loot::LootWindow>>,
    pub perks_preview: std::sync::Mutex<Option<crate::perks::PerksWindow>>,
    pub programs_preview: std::sync::Mutex<Option<crate::nanoprograms::ProgramsWindow>>,
    pub friends_preview: std::sync::Mutex<Option<crate::friends::FriendsWindow>>,
    /// What can be clicked in the world: ids and Z-up positions.
    /// What the mouse can pick: (kind, id, feet (Z up), radius, height, picked only when nothing else is (the
    /// character itself)).
    pub pickables: Vec<crate::picking::Pickable>,
    /// Lines said this frame, for the chat window: its feedback (System) lines, where the original writes its
    /// messages. There is no message box of the client's own.
    pub told: Vec<String>,
    /// The current target, for the target frame.
    pub target: Option<String>,
    /// The selected target's id, for the mouse (a click steps on from it, a right click prefers it).
    pub selected: Option<u32>,
    /// The target for the original's frame at the top: name, level, health, distance and what it is.
    pub target_bars: Vec<TargetBar>,
    /// The character's items (the inventory window), and whether a headless preview shows it.
    pub gear: Vec<crate::gear::GearItem>,
    /// One's own character flies (a flying vehicle program runs).
    pub flying: bool,
    /// The last inspection (counted, so each opens the window): the character's name and worn items.
    pub inspected: (u32, String, Vec<crate::gear::GearItem>),
    /// The running nano programs.
    pub nanos: Vec<crate::ncu::NanoInfo>,
    /// The nanos on the selected target and on the fight target (`None` without one).
    pub target_nanos: [Option<Vec<crate::ncu::NanoInfo>>; 2],
    pub ncu_preview: std::sync::Mutex<Option<crate::ncu::NcuWindow>>,
    pub chat_preview: std::sync::Mutex<Option<crate::chatwindow::ChatWindow>>,
    pub gear_open: bool,
    /// Hotbars shown by a headless preview (a live window keeps its own in the `Ui`).
    pub preview_hotbars: Hotbars,
    /// The travel list the server sent for this playfield.
    pub destinations: Option<mao_net::destinations::DestinationList>,
    /// Whether a headless preview shows the Whom-Pah window.
    pub whompah_open: bool,
    /// A mission window a headless preview shows.
    pub mission_preview: std::sync::Mutex<Option<crate::mission::MissionWindow>>,
    /// A mail window a headless preview shows.
    pub mail_preview: std::sync::Mutex<Option<crate::mailbox::MailWindow>>,
    /// A shop window a headless preview shows.
    pub shop_preview: std::sync::Mutex<Option<crate::shop::ShopWindow>>,
    /// The mission journal and the planet map a headless preview shows.
    pub mission_log_preview: std::sync::Mutex<Option<crate::missionlog::MissionLog>>,
    pub planet_preview: std::sync::Mutex<Option<crate::planetwindow::PlanetWindow>>,
    /// An NPC chat window a headless preview shows.
    pub npc_chat_preview: std::sync::Mutex<Option<crate::npcchat::NpcChatWindow>>,
    /// An Action window a headless preview shows.
    pub actions_preview: std::sync::Mutex<Option<crate::actions::ActionsWindow>>,
    /// A map a headless preview shows.
    pub map_preview: std::sync::Mutex<Option<crate::automap::AutoMap>>,
    /// A Stats window a headless preview shows.
    pub stats_preview: std::sync::Mutex<Option<crate::stats::StatsWindow>>,
    pub skills_preview: std::sync::Mutex<Option<crate::skills::SkillsWindow>>,
    /// The client's own tool windows as a headless preview shows them.
    pub extras_preview: std::sync::Mutex<Option<crate::extras::Extras>>,
    /// What the controller shows over the game (`gamepad.rs`): its wheel of windows, a held trigger's slots, pointer mode.
    pub pad: crate::gamepad::Shown,
    /// What the last frame drew (parts), shown beside the frame rate.
    pub draw_info: String,
    /// The renderer's figures for the performance overlay (`perf.rs`).
    pub gpu: crate::perf::GpuInfo,
}

impl Hud {
    /// A feedback line for the chat window (the viewer hands it over before the frame is drawn).
    pub fn say(&mut self, text: impl Into<String>) {
        self.told.push(text.into());
    }
}

/// What the options window asks the window to do.
/// What the target frame shows.
#[derive(Clone, Debug, PartialEq)]
pub struct TargetBar {
    /// The control center's hostile bar (the one fought) or friendly one (the selection): `CCTargetControl_c`'s +0x154.
    pub hostile: bool,
    /// It is the selected target (the one fought is too when it is the selection).
    pub selected: bool,
    /// Its header (`TargetHeader_c`): "Selection", "Nano Target", "Fighting Target" or "Nano & Fighting Target".
    pub title: String,
    /// The name's colour (the one fought 0xff4444, else white) and the health bar's (`N3Msg_Consider`'s for a character).
    pub name_colour: u32,
    pub fill: u32,
    /// Whom it fights (`N3Msg_GetTargetTarget`), with the option `Targetstarget` (FUN_100741d8).
    pub target_of: Option<String>,
    /// Whom a click on the target's target selects (`TargetTargetButton_c`'s press, GUI.dll 0x10073b8e): that character,
    /// when Gamecode's `N3Msg_CanClickTargetTarget` lets it (`net::can_click_target_target`), else nothing.
    pub target_of_select: Option<u32>,
    pub name: String,
    pub level: Option<i64>,
    /// Health and its maximum (0 when the maximum is not known).
    pub hp: Option<(i64, i64)>,
    pub distance: f32,
    pub kind: crate::automap::DotKind,
}

#[derive(Default)]
pub struct Requests {
    /// Info pages asked for by the shortcut bars (Shift + click on a shortcut).
    pub info_urls: Vec<String>,
    /// An item let go over the world (not over a window): its identity and where (physical pixels), to be used on what is there.
    pub use_on: Option<((u32, u32), (f32, f32))>,
    /// An item to put on the ground (the drop question's Yes): its identity and the place (x, height, z).
    pub item_drop: Option<((u32, u32), [f32; 3])>,
    /// A theme picked in the options window.
    pub theme: Option<String>,
    /// A skin folder typed in the options window.
    pub gui_dir: Option<String>,
    pub mode: Option<WindowMode>,
    pub size: Option<(u32, u32)>,
    /// A quality preset picked in the options window.
    pub preset: Option<crate::launchwindow::Preset>,
    pub save: bool,
    pub quit: bool,
    /// A hotbar slot clicked with the mouse.
    pub press: Option<usize>,
    /// A mission window command (request missions / accept one).
    pub mission: Option<crate::mission::Command>,
    /// A mail command (check the inbox, send).
    pub mail: Option<crate::mailbox::MailCommand>,
    /// A shop command (buy, close).
    pub shop: Option<crate::shop::ShopCommand>,
    /// What the NPC chat window sends (an answer, a description asked for, the window closed).
    pub npc_chat: Vec<crate::npcchat::Command>,
    /// "Deposit to Market"'s Send.
    pub market_send: Option<crate::marketsend::Deposit>,
    /// Feedback lines to show (text.mdb names).
    pub feedback: Vec<&'static str>,
    /// What the mission journal sends (a deletion), the waypoint it uploaded and the lines it tells.
    pub mission_log: Vec<crate::missionlog::Command>,
    pub waypoint: Option<(u32, [f32; 3])>,
    /// The mission the uploaded waypoint is of, and a mission whose waypoint is to go (a terminal's offer no longer
    /// selected).
    pub waypoint_of: Option<(u32, u32)>,
    pub waypoint_gone: Option<(u32, u32)>,
    pub lines: Vec<String>,
    /// Lines the chat window sends.
    pub chat: Vec<crate::chatwindow::Out>,
    /// Something taken from the open container.
    pub loot_take: Option<crate::loot::Take>,
    /// Items dragged onto a place of the inventory window: `(from, to)`.
    pub item_moves: Vec<(u32, u32)>,
    /// A running nano the player cancelled in the NCU window.
    pub cancel_nano: Option<u32>,
    /// The teleport target window closed: the row picked, or none.
    pub teleport: Option<crate::teleport::Answer>,
    /// What the battlestation's signup terminal asks of the server.
    pub signup: crate::signup::Ask,
    /// What the city controller's window asks for.
    pub city: Option<crate::cityterminal::Command>,
    /// A test script's `target@<id>`: the character to select.
    pub select_id: Option<u32>,
    /// A thing of the playfield's table to use (its kind and number): a test script's double click.
    pub use_object: Option<(u32, u32)>,
    /// A test script's `cast@<nano id>`: the nano program to run.
    pub cast_id: Option<u32>,
    /// A perk rank to train (true) or untrain.
    pub train_perk: Option<(u32, bool)>,
    /// Items chosen to use or to destroy in the inventory window's menu (by place).
    pub item_uses: Vec<u32>,
    pub item_deletes: Vec<u32>,
    /// Backpack items combined with others (tradeskill combines): (the item, the one it went on).
    pub item_combines: Vec<(u32, u32)>,
    /// Own items used on others of one's own (`UseItemOnItem`): each by its identity, (the item, the one it went on).
    pub item_use_ons: Vec<((u32, u32), (u32, u32))>,
    /// Two backpack stacks to make one: (the stack that stays, the one that goes into it).
    pub item_joins: Vec<(u32, u32)>,
    /// A backpack stack to split: (its place, how many to take off it).
    pub item_splits: Vec<(u32, u32)>,
    /// An action clicked in the Action window.
    pub action: Option<hotbar::Action>,
    /// A control center target button: 0 yourself, 1 the attack (GUI.dll 0x10073651).
    pub target: Option<u8>,
    /// The AGG/DEF slider let go at this value (stat 51).
    pub aggdef: Option<i32>,
    /// A place to walk to (world x, z), from the Whom-Pah window.
    pub goto: Option<[f32; 2]>,
    /// The hotbars were edited (to be saved).
    pub hotbars_changed: bool,
    /// The original's shortcut bars were edited or moved (to be saved).
    pub shortcuts_changed: bool,
}

/// One frame of interface, ready to paint.
pub struct Frame {
    /// The pointer egui wants (for the skin's pointers).
    pub cursor: egui::CursorIcon,
    jobs: Vec<egui::ClippedPrimitive>,
    textures: egui::TexturesDelta,
    pixels_per_point: f32,
}

static DEBUG_OVERLAY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether the developer overlay is on (the `debug_overlay` setting, or `MAO_DEBUG_HUD` in the environment).
pub fn debug_overlay() -> bool {
    DEBUG_OVERLAY.load(std::sync::atomic::Ordering::Relaxed) || std::env::var_os("MAO_DEBUG_HUD").is_some()
}

pub fn set_debug_overlay(on: bool) {
    DEBUG_OVERLAY.store(on, std::sync::atomic::Ordering::Relaxed);
}

pub struct Ui {
    ctx: egui::Context,
    state: egui_winit::State,
    renderer: egui_wgpu::Renderer,
    pub options_open: bool,
    pub gear_open: bool,
    pub whompah_open: bool,
    /// The windows last written to `open.ini`.
    open_seen: Vec<&'static str>,
    /// What a test script does with the interface (`script`): the events of each coming frame, oldest first.
    injected: std::collections::VecDeque<Vec<egui::Event>>,
    /// A test script's `usebag@<n>`: the inventory's n-th bag (from 1) is to be used (opened).
    script_bag: Option<usize>,
    /// A test script's `pginvite@<name>`: the friend to invite to one's private chat group.
    script_invite: Option<String>,
    /// A test script's `target@<id>`: the character to select as the target.
    script_target: Option<u32>,
    /// `useobject@<kind hex>;<number>`: a thing of the playfield's own table (a terminal) to use, as a double click on it.
    script_object: Option<(u32, u32)>,
    /// A test script's `cast@<nano id>`: the nano program to run.
    script_cast: Option<u32>,
    /// A test script's `useitem@<place or part of a name>`: the inventory item to use; `wear@<part of a name>;<place>`:
    /// the item to move to a place (a wear place, or 0x6f for any free one of the inventory).
    script_use: Option<String>,
    /// A test script's `useon@<words>;<kind>;<id>`: an inventory item (by place or name) used on a thing in the world, as a
    /// right click with the item in hand sends it once the click has found its target.
    script_use_on: Option<(String, (u32, u32))>,
    /// A test script's `give@<words>`: the item put in the trade with an NPC, as a drop on its bar.
    script_give: Option<String>,
    /// A test script's `tradeadd@<words>` (the item put into the open trade, as Ctrl + right click does) and
    /// `tradedecline@` (the trade declined).
    script_trade: Option<crate::shop::ShopCommand>,
    script_trade_add: Option<String>,
    script_move: Option<(String, u32)>,
    /// The duel challenge (`Hud::duel`'s count) already answered, and the one already told in the chat.
    duel_done: u32,
    duel_told: u32,
    pub mission: crate::mission::MissionWindow,
    pub mail: crate::mailbox::MailWindow,
    pub teleport: crate::teleport::TeleportWindow,
    pub signup: crate::signup::SignupWindow,
    pub laser: crate::laser::LaserWindow,
    pub battle: crate::battlestation::BattleWindow,
    pub tower: crate::towerbuild::TowerWindow,
    pub city_terminal: crate::cityterminal::CityTerminalWindow,
    pub shop: crate::shop::ShopWindow,
    pub npc_chat: crate::npcchat::NpcChatWindow,
    /// The mission journal (`mission_window`) and the planet map.
    pub mission_log: crate::missionlog::MissionLog,
    pub planet: crate::planetwindow::PlanetWindow,
    pub actions: crate::actions::ActionsWindow,
    pub automap: crate::automap::AutoMap,
    pub stats: crate::stats::StatsWindow,
    pub skills: crate::skills::SkillsWindow,
    pub team: crate::team::TeamWindow,
    pub pets: crate::pets::PetWindow,
    pub tradeskill: crate::tradeskill::TradeskillWindow,
    pub research: crate::research::ResearchWindow,
    pub vehicles: crate::vehicles::VehiclesWindow,
    /// This client's own tool windows (`extras.rs`: the damage meter, ...).
    pub extras: crate::extras::Extras,
    /// The faction standings (`faction_window`).
    pub faction: crate::factions::FactionWindow,
    /// The raid window (`raid_window`), the looking-for-team window (`lft_window`) and the knowledge board (`knowledge_window`).
    pub raid: crate::raid::RaidWindow,
    pub lft: crate::lft::LftWindow,
    pub knowledge: crate::knowledge::KnowledgeWindow,
    pub ncu: crate::ncu::NcuWindow,
    /// The nano target's and the fight target's NCU windows.
    pub target_ncu: [crate::ncu::TargetNcu; 2],
    pub friends: crate::friends::FriendsWindow,
    pub programs: crate::nanoprograms::ProgramsWindow,
    pub perks: crate::perks::PerksWindow,
    pub help: crate::help::HelpWindow,
    /// Tips (`tips.rs`).
    pub tips: crate::tips::Tips,
    /// The notice buttons of a new level (`notices.rs`).
    pub notices: crate::notices::Notices,
    /// The info view (GUI.dll's `InfoView_c`): item pages and help texts.
    pub info: crate::gui::infoview::InfoView,
    /// The in-game web page's window (the market's).
    pub browser: crate::browser::Browser,
    /// "Deposit to Market".
    pub market_send: crate::marketsend::MarketSendWindow,
    /// The skin's control center (`Views/ControlCenter.xml` and its menus), once the skin has loaded.
    pub control_center: Option<crate::gui::controlcenter::ControlCenter>,
    /// The skin's option panel (`OptionPanel/Root.xml`).
    pub option_panel: crate::gui::options::OptionPanel,
    /// The looks options' monitor: the helmet, the shoulder pads, the social tab and the PvP title (`visualflags`).
    pub visual_flags: crate::visualflags::Monitor,
    /// The containers' windows, by the container's identity: one's own backpacks' and every other open container's.
    pub bag_windows: std::collections::BTreeMap<(u32, u32), crate::loot::LootWindow>,
    pub chat: crate::chatwindow::ChatWindow,
    gear: crate::gear::GearWindow,
    /// The hotbars, and the clock their cooldowns run on.
    pub hotbars: Hotbars,
    /// The original's shortcut bars (`shortcutbar.rs`), shown unless the smart hotbars are chosen.
    pub shortcut_bars: crate::shortcutbar::ShortcutBars,
    clock: Instant,
    /// The action the options window is waiting for a key for.
    pub rebinding: Option<Action>,
    /// The colours in use, and the themes the options window offers.
    pub palette: Palette,
    themes: Vec<String>,
    last_frame: Instant,
    fps: f32,
    perf: crate::perf::Perf,
    /// The interface hidden by the hide-interface key (`Action::HideInterface`, this client's own), since when: the
    /// frame still runs (the windows keep up with the game) but nothing of it is painted but a short hint, and the
    /// mouse goes to the world.
    hidden: Option<Instant>,
}

/// How long the hint that the interface is hidden stays, and over how much of its end it fades.
const HIDDEN_HINT: (f32, f32) = (3.0, 1.0);

/// The hint's strength `seconds` after the interface was hidden: 1 at first, fading to nothing at the end.
fn hidden_hint_alpha(seconds: f32) -> f32 {
    ((HIDDEN_HINT.0 - seconds) / HIDDEN_HINT.1).clamp(0.0, 1.0)
}

/// The short line at the top of the screen that tells the interface is hidden and which key shows it, at `alpha`.
fn paint_hidden_hint(ctx: &egui::Context, text: &str, alpha: f32) {
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("hidden_hint")));
    let font = egui::FontId::proportional(14.0);
    let galley = painter.layout_no_wrap(text.to_string(), font, egui::Color32::WHITE.gamma_multiply(alpha));
    let screen = ctx.content_rect();
    let pad = egui::vec2(12.0, 6.0);
    let rect = egui::Rect::from_center_size(egui::pos2(screen.center().x, screen.top() + 24.0 + galley.size().y / 2.0), galley.size() + pad * 2.0);
    painter.rect_filled(rect, 4.0, egui::Color32::from_black_alpha((160.0 * alpha) as u8));
    painter.galley(rect.min + pad, galley, egui::Color32::WHITE);
}

/// Whether an input event is the pointer's (kept from the interface while it is hidden).
fn pointer_event(event: &egui::Event) -> bool {
    matches!(event, egui::Event::PointerMoved(_) | egui::Event::MouseMoved(_) | egui::Event::PointerButton { .. } | egui::Event::PointerGone | egui::Event::MouseWheel { .. } | egui::Event::Touch { .. } | egui::Event::Zoom(_))
}

/// Sets the interface's size (`zoom_factor`, the options' Interface size) for the frame `raw` starts, its screen given
/// in the points of the size before. egui's own `set_zoom_factor` takes effect a frame late and, for that frame, works
/// the screen out from the frame before's; on the first frame there is none, and egui's stand-in is a screen 10,000
/// points wide: at 200% every window placed by default on the first frame (the compass, the target bars, the docks)
/// was put for a screen 5,000 points wide and pushed to the right and bottom edges, where it stayed. Here the size
/// is set before the frame, and the frame's screen scaled from the old size's points to the new.
fn set_interface_size(ctx: &egui::Context, raw: &mut egui::RawInput, size: f32) {
    let old = ctx.zoom_factor();
    if (old - size).abs() <= 1e-3 || size <= 0.0 {
        return;
    }
    ctx.options_mut(|o| o.zoom_factor = size);
    if let Some(rect) = raw.screen_rect.as_mut() {
        let k = old / size;
        *rect = egui::Rect::from_min_max((rect.min.to_vec2() * k).to_pos2(), (rect.max.to_vec2() * k).to_pos2());
    }
}

/// An `esc_*` option's value in the game's LoginPrefs.xml (for when the skin's values are not loaded).
fn esc_default(name: &str) -> bool {
    !matches!(name, "esc_inventory" | "esc_npcchat" | "esc_nano")
}

/// The windows Escape may close, by their `chrome::window` names.
pub const ESCAPABLE: &[&str] = &[
    "Options", "Whom-Pah", "Browser", "Help", "Option panel", "loot", "Shop", "Perks", "Research",
    "Missions", "PlanetMap", "Info", "NPCChat", "Nano programs", "Inventory", "Wear", "Inspect", "Tradeskill", "ChatConfig",
    "Raid", "LFT", "CityTerminal", "CityTerminalBuy", "MechSelect", "TowerBuildMenu",
];

/// The `esc_*` option that lets Escape close a window (by its `chrome::window` name), which the original's window reads when
/// it is made and, when set, registers the window's close for Escape (`FUN_1005a90d` / `FUN_1004a443`): `Some(None)` for the
/// client's own windows, which it always closes, `None` for a window it never closes (the team, pet, faction, friends, mail,
/// stats, skills, NCU, actions, chat windows and the mission journal read none). `loot_kind` is the open container's kind,
/// `trading` whether the shop window is a trade with a player.
pub fn escape_option(name: &str, loot_kind: Option<u32>, trading: bool) -> Option<Option<&'static str>> {
    Some(Some(match name {
        "Options" | "Whom-Pah" | "Browser" | "Help" => return Some(None),
        "Option panel" => "esc_optionpanel",
        // (InventoryView_c FUN_100ccefe: a corpse; a bag that is not one's own, which is a chest (one's own backpacks have
        // their own windows and `esc_backpacks`: `Ui::close_with_escape`); the bank reads none)
        "loot" => match loot_kind {
            Some(crate::loot::CORPSE) => "esc_corpses",
            Some(crate::loot::BAG) => "esc_chests",
            _ => return None,
        },
        // (TradeView_c FUN_100e121e: `esc_trades` for a trade with a player, `esc_shops` for a shop)
        "Shop" => {
            if trading {
                "esc_trades"
            } else {
                "esc_shops"
            }
        }
        // (`DialogBox_c::Go`, 0x1012a871: a dialog's Escape is `SlotSelected(-1)`, its close)
        name if crate::chrome::DIALOGS.contains(&name) => "esc_dialogs",
        "Perks" => "esc_perkwindow",
        // (the vehicles window, FUN_100f3e80, and the tower build menu, FUN_1005cb45)
        "MechSelect" => "esc_vehicle",
        "TowerBuildMenu" => "esc_towerbuildmenu",
        "Research" => "esc_research",
        "Missions" => "esc_missionselection",
        "PlanetMap" => "esc_planetmap",
        "Info" => "esc_infoview",
        "NPCChat" => "esc_npcchat",
        "Nano programs" => "esc_nano",
        "Inventory" => "esc_inventory",
        // (WearView_c FUN_100e24b8 reads `esc_wear` for the wear window and for an inspection alike)
        "Wear" | "Inspect" => "esc_wear",
        "Tradeskill" => "esc_tradeskill",
        "ChatConfig" => "esc_chatconfig",
        // (FUN_10103127, FUN_100f0d2e, FUN_100e7847: each window's own option, read when it is made)
        "Raid" => "esc_raid",
        "LFT" => "esc_lft",
        "CityTerminal" | "CityTerminalBuy" => "esc_cityterminal",
        _ => return None,
    }))
}

/// The windows of [`ESCAPABLE`] Escape closes: those whose option (`esc`) is set, or that need none. (A pinned window
/// closed too: the pin is the fading's switch alone. Until 2026-11-18 it kept a window open.)
pub fn escape_closes(loot_kind: Option<u32>, trading: bool, esc: &dyn Fn(&str) -> bool) -> Vec<&'static str> {
    ESCAPABLE
        .iter()
        .chain(crate::chrome::DIALOGS)
        .copied()
        .filter(|name| escape_option(name, loot_kind, trading).is_some_and(|option| option.is_none_or(esc)))
        .collect()
}

/// When the timed logout began (`FlowControlModule_t::m_pcCampTimer`): set by the live loop, drawn as the "Logout" bar.
pub static CAMP: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);
/// How long the logout bar runs (`CampStartedMessage`'s `CreateTimer(40000, ..., "Logout", 0xffffff)`).
pub const CAMP_MS: u64 = 40_000;

/// The bar of a `TimerBar_c` (FUN_100519d6): a `PowerBar_t` (0x10020b9f, direction 1) of the skin's pictures 0x1a8
/// and 0x1a9 (AFCM's `GFX_GUI_TIMERBAR_EMPTY` and `_FULL`) in a window of their size tinted with the bar's colour
/// (`RenderWindow_t::SetColor`): the full picture's left part as far as `fill` reaches (`Recalculate` 0x100208f8: its
/// width times the level, cut to a whole pixel), the empty picture's own pixels after it; the label (a `TextLine_t` at
/// (0, 1) over the bar in black). Without the pictures a plain bar of the same kind. The bar's size.
pub fn timer_bar(ctx: &egui::Context, painter: &egui::Painter, at: egui::Pos2, fill: f32, colour: egui::Color32, label: &str) -> egui::Vec2 {
    let skin = crate::skin::skin(ctx);
    let pictures = skin.as_ref().and_then(|s| Some((s.get("GFX_GUI_TIMERBAR_FULL")?, s.get("GFX_GUI_TIMERBAR_EMPTY")?)));
    let size = match &pictures {
        Some((full, empty)) => {
            let size = full.size;
            let reach = (size.x * fill.clamp(0.0, 1.0)).trunc();
            let part = reach / size.x;
            painter.image(full.texture.id(), egui::Rect::from_min_size(at, egui::vec2(reach, size.y)), egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(part, 1.0)), colour);
            let rest = egui::Rect::from_min_max(egui::pos2(at.x + reach, at.y), egui::pos2(at.x + empty.size.x, at.y + empty.size.y));
            painter.image(empty.texture.id(), rest, egui::Rect::from_min_max(egui::pos2(reach / empty.size.x, 0.0), egui::pos2(1.0, 1.0)), colour);
            size
        }
        None => {
            let size = egui::vec2(128.0, 16.0);
            let bar = egui::Rect::from_min_size(at, size);
            painter.rect_filled(bar, 2.0, egui::Color32::from_black_alpha(170));
            painter.rect_filled(egui::Rect::from_min_size(bar.min + egui::vec2(1.0, 1.0), egui::vec2((size.x - 2.0) * fill, size.y - 2.0)), 1.0, colour);
            size
        }
    };
    if !label.is_empty() {
        let bar = egui::Rect::from_min_size(at, size);
        match crate::font::tooltip(ctx) {
            Some(font) => {
                font.paint(painter, egui::pos2(bar.center().x - font.width(label) * 0.5, bar.top() + 1.0), label, egui::Color32::BLACK);
            }
            None => {
                painter.text(bar.center(), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(11.0), egui::Color32::BLACK);
            }
        }
    }
    size
}

/// The logout timer (`CampStartedMessage`'s `CreateTimer(40000, ..., "Logout", 0xffffff)`: a [`timer_bar`] in white
/// labelled "Logout"), in the middle of the screen (at half the display less half the bar), running out over
/// [`CAMP_MS`].
fn camp_bar(ctx: &egui::Context, screen: egui::Rect, _palette: &Palette) {
    let Some(began) = *CAMP.lock().unwrap_or_else(|e| e.into_inner()) else { return };
    let left = 1.0 - (began.elapsed().as_millis() as f32 / CAMP_MS as f32).clamp(0.0, 1.0);
    let size = crate::skin::skin(ctx).and_then(|s| s.get("GFX_GUI_TIMERBAR_FULL")).map_or(egui::vec2(128.0, 16.0), |p| p.size);
    let at = screen.center() - size * 0.5;
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("camp-timer")));
    timer_bar(ctx, &painter, at, left, egui::Color32::WHITE, "Logout");
    ctx.request_repaint_after(std::time::Duration::from_millis(100));
}

/// The game's timer bars to draw (`TimerSystemModule_t`'s `GameTimerBar_c`s, [`crate::timers::TimerBars::shown`]): each bar's
/// place (0..20), its entry's kind (1 Attack, 2 Special, 3 Nano, 4 Item, 5 Reload, others a white bar with no label) and how
/// full it is. Set by the network thread each frame.
pub static TIMERS: std::sync::Mutex<Vec<(usize, u32, f32)>> = std::sync::Mutex::new(Vec::new());

/// The label and colour of a timer kind, as `StartTimerBar` picks them (the texts of category 10000; 0xRRGGBB).
fn timer_look(kind: u32) -> (String, u32) {
    let (name, fallback, colour) = match kind {
        1 => ("Timer_Attack", "Attack", 0xaaffaa),
        2 => ("Timer_Special", "Special", 0xaaffff),
        3 => ("Timer_Nano", "Nano", 0xffaaaa),
        4 => ("Timer_Item", "Item", 0xaaaaff),
        5 => ("Timer_Reload", "Reload", 0xffffff),
        // (any other kind: white and no label, `TimerBar_c` makes no text line for a null label)
        _ => return (String::new(), 0xffffff),
    };
    (crate::feedback::texts().and_then(|t| t.named(10000, name)).unwrap_or(fallback).to_string(), colour)
}

/// The game's timer bars ([`timer_bar`]s in their kind's colour with the label in black over it) at (40, (place + 2) × 20),
/// where the original puts them for good. This client's own: they are one group that a drag on any bar moves, the bars
/// kept in their places' order from its top left, and its place is kept (`timerbars` in `layout.ini`). Players named
/// the fixed attack, cast and use bars at the top left, far from where one watches health and nano, as a nuisance
/// (`docs/research/PLAYER_SCREENSHOTS.md`, C3). Until moved they stand where the original's do.
fn timer_bars(ctx: &egui::Context, screen: egui::Rect) {
    let timers = TIMERS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if timers.is_empty() {
        return;
    }
    let bar = crate::skin::skin(ctx).and_then(|s| s.get("GFX_GUI_TIMERBAR_FULL")).map_or(egui::vec2(128.0, 16.0), |p| p.size);
    let id = egui::Id::unique(TIMER_BARS);
    let place = crate::layout::pos(TIMER_BARS, screen.min + egui::vec2(40.0, 40.0));
    let area = egui::Area::new(id).movable(true).constrain(false).order(egui::Order::Foreground);
    // (a place asked for before the screen's size was known is put in place once it is, as the compass's)
    let area = if crate::layout::relocate(TIMER_BARS) { area.current_pos(place) } else { area.default_pos(place) };
    let last = timers.iter().map(|t| t.0).max().unwrap_or(0);
    crate::vitals::keep_reachable(ctx, id, area).show(ctx, |ui| {
        // (the group is as tall as its last bar; the area's own drag moves it, so the bars only take the pointer's hover)
        let (rect, response) = ui.allocate_exact_size(egui::vec2(bar.x, last as f32 * 20.0 + bar.y), egui::Sense::hover());
        for (place, kind, fill) in timers {
            let (label, colour) = timer_look(kind);
            let fill_colour = egui::Color32::from_rgb((colour >> 16) as u8, (colour >> 8) as u8, colour as u8);
            timer_bar(ctx, ui.painter(), rect.min + egui::vec2(0.0, place as f32 * 20.0), fill, fill_colour, &label);
        }
        if response.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::Grab);
        }
    });
    ctx.request_repaint_after(std::time::Duration::from_millis(100));
}

/// The timer bars' group's name in the layout (see [`timer_bars`]).
pub const TIMER_BARS: &str = "timerbars";

/// The notification window (`NotificationWindowModule_c`), while its module value `notification_window` is on (the game's
/// default; on too before the values have loaded), drawn as `NotificationWindowVisibility` says.
fn notification_layer(ctx: &egui::Context, store: Option<&crate::gui::dvalue::Store>, palette: &Palette) {
    let on = store.is_none_or(|s| s.get("notification_window").is_none() || s.get_bool("notification_window"));
    if on {
        crate::notifications::draw(ctx, ctx.content_rect(), store.is_some_and(|s| s.get_bool("NotificationWindowVisibility")), palette);
    }
}

fn rgb(c: [u8; 3]) -> egui::Color32 {
    egui::Color32::from_rgb(c[0], c[1], c[2])
}

fn lifted(c: [u8; 3], by: u8) -> egui::Color32 {
    egui::Color32::from_rgb(c[0].saturating_add(by), c[1].saturating_add(by), c[2].saturating_add(by))
}

/// Dresses the interface in a palette (a theme's GUIColors.xml).
/// The interface's size and the value its slider holds back, from what the slider shows this frame: while the slider
/// is dragged the size stays and the shown value is held; let go, the held value becomes the size; a value typed or
/// stepped without a drag is taken at once.
fn size_from_slider(size: f32, held: Option<f32>, shown: f32, dragged: bool, changed: bool) -> (f32, Option<f32>) {
    if dragged {
        (size, Some(shown))
    } else if let Some(held) = held {
        (held, None)
    } else if changed {
        (shown, None)
    } else {
        (size, None)
    }
}

fn theme(ctx: &egui::Context, p: &Palette) {
    let mut visuals = egui::Visuals::dark();
    let panel = egui::Color32::from_rgba_unmultiplied(p.panel[0], p.panel[1], p.panel[2], 215);
    visuals.window_fill = panel;
    visuals.panel_fill = panel;
    visuals.window_stroke = egui::Stroke::new(1.0, rgb(p.accent));
    visuals.override_text_color = Some(rgb(p.text));
    visuals.selection.bg_fill = rgb(p.accent.map(|v| (v as f32 * 0.4) as u8));
    visuals.selection.stroke = egui::Stroke::new(1.0, rgb(p.text_selected));
    visuals.hyperlink_color = rgb(p.accent);
    visuals.widgets.inactive.bg_fill = lifted(p.panel, 26);
    visuals.widgets.inactive.weak_bg_fill = lifted(p.panel, 26);
    visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, rgb(p.hover));
    visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0, rgb(p.hover));
    visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, lifted(p.panel, 60));
    ctx.set_visuals(visuals);
}

/// `camera_rotate_left` as "Camera rotate left".
fn pretty(name: &str) -> String {
    let mut s = name.replace('_', " ");
    if let Some(first) = s.get_mut(0..1) {
        first.make_ascii_uppercase();
    }
    s
}

/// Switches the interface to the theme and skin folders `settings` name: their colours, pictures, fonts and pointers (the
/// options' Theme box and Skin folder; the previews' `MAO_THEME_SWITCH`).
pub fn switch_theme(ctx: &egui::Context, settings: &Settings) -> Palette {
    let palette = theme::load(&settings.theme, &settings.aou_mod);
    theme(ctx, &palette);
    crate::skin::configure(ctx, crate::skin::dirs(&settings.gui_dir, &settings.theme, &settings.aou_mod));
    crate::pointer::reset();
    palette
}

impl Ui {
    pub fn new(window: &Window, gpu: &Gpu, format: wgpu::TextureFormat, settings: &Settings) -> Ui {
        let ctx = egui::Context::default();
        // (the interface is dark whatever the system's appearance: the colours below and the launcher's (`launchwindow::readable`)
        // are set on the dark style only, and egui follows the system's light mode by default, where its white popups and
        // windows took the launcher's light text and could hardly be read)
        ctx.options_mut(|o| o.theme_preference = egui::ThemePreference::Dark);
        // (a double click as Windows counts one, its default 500 ms: the original takes them from `WM_LBUTTONDBLCLK`; egui's
        // own 300 ms missed ordinary double clicks)
        ctx.options_mut(|o| o.input_options.max_double_click_delay = 0.5);
        let palette = theme::load(&settings.theme, &settings.aou_mod);
        theme(&ctx, &palette);
        crate::skin::configure(&ctx, crate::skin::dirs(&settings.gui_dir, &settings.theme, &settings.aou_mod));
        let state = egui_winit::State::new(ctx.clone(), egui::ViewportId::ROOT, window, Some(window.scale_factor() as f32), window.theme(), Some(gpu.device.limits().max_texture_dimension_2d as usize));
        // (the widest picture the card takes, not egui's own 2048: on a screen of two pixels to the point a skin's long strip, GFX_GUI_CONTROLCENTER_WING_LEFT, is 6000 across, and egui stops the program over a wider one)
        let renderer = egui_wgpu::Renderer::new(&gpu.device, format, egui_wgpu::RendererOptions::default());
        let mut ui = Ui { ctx, state, renderer, open_seen: Vec::new(), injected: Default::default(), script_bag: None, script_invite: None, script_target: None, script_object: None, script_cast: None, script_use: None, script_use_on: None, script_give: None, script_trade: None, script_trade_add: None, script_move: None, duel_done: 0, duel_told: 0, options_open: false, gear_open: false, whompah_open: false, mission: Default::default(), mail: Default::default(), teleport: Default::default(), signup: Default::default(), laser: Default::default(), battle: Default::default(), tower: Default::default(), city_terminal: Default::default(), shop: Default::default(), npc_chat: Default::default(), mission_log: Default::default(), planet: Default::default(), actions: Default::default(), automap: Default::default(), stats: Default::default(), skills: Default::default(), team: Default::default(), pets: Default::default(), tradeskill: Default::default(), research: Default::default(), vehicles: Default::default(), extras: Default::default(), faction: Default::default(), raid: Default::default(), lft: Default::default(), knowledge: Default::default(), ncu: Default::default(), target_ncu: [crate::ncu::TargetNcu::new(false), crate::ncu::TargetNcu::new(true)], friends: Default::default(), programs: Default::default(), perks: Default::default(), help: Default::default(), tips: Default::default(), notices: Default::default(), info: Default::default(), browser: Default::default(), market_send: Default::default(), control_center: None, option_panel: Default::default(), visual_flags: Default::default(), bag_windows: Default::default(), chat: Default::default(), gear: Default::default(), hotbars: hotbar::load(), shortcut_bars: crate::shortcutbar::load(), clock: Instant::now(), rebinding: None, palette, themes: theme::available(&settings.aou_mod), last_frame: Instant::now(), fps: 60.0, perf: Default::default(), hidden: None };
        // (the windows the player left open come back open; the first time, the planet map, open in the original's default
        // layout at the top left)
        for name in crate::layout::load_open().unwrap_or_else(|| vec!["map".to_string()]) {
            ui.set_window(&name, true);
        }
        // (`MAO_WEB_OPEN=dailyrewards|itemshop|petition`, a test hook: that web page open from the start, also in the
        // offline views, to measure what an open page costs a frame)
        if let Some(name) = crate::test_hooks::var("MAO_WEB_OPEN") {
            ui.set_window(&name, true);
        }
        ui.open_seen = ui.open_names();
        ui
    }

    /// The windows worth reopening next time (the ones the player opens by hand).
    fn open_names(&self) -> Vec<&'static str> {
        [(self.gear_open, "inventory"), (self.gear.wear_open(), "wear"), (self.stats.open, "stats"), (self.skills.open, "skills"), (self.ncu.open, "ncu"), (self.friends.open, "friends"), (self.programs.open, "programs"), (self.perks.open, "perks"), (self.help.open, "help"), (self.actions.open, "actions"), (self.mission.open, "missions"), (self.automap.overlay, "map")]
            .into_iter()
            .filter_map(|(open, name)| open.then_some(name))
            .collect()
    }

    /// Switches to the theme and skin folder the settings name (after `theme` or `gui_dir` changed): [`switch_theme`].
    pub fn switch_theme(&mut self, settings: &Settings) {
        self.palette = switch_theme(&self.ctx, settings);
    }

    /// Whether the hide-interface key has the interface hidden.
    pub fn is_hidden(&self) -> bool {
        self.hidden.is_some()
    }

    /// Hides the whole interface (the hide-interface key): a text field typed in lets go of the keyboard first, so the
    /// keys go to the game and not to a field no one sees.
    pub fn hide(&mut self) {
        if self.hidden.is_none() {
            if let Some(id) = self.ctx.memory(|m| m.focused()) {
                self.ctx.memory_mut(|m| m.surrender_focus(id));
            }
            self.hidden = Some(Instant::now());
        }
    }

    /// Shows the interface again; true when it was hidden.
    pub fn show(&mut self) -> bool {
        self.hidden.take().is_some()
    }

    /// Sets the window's pointer to the skin's picture of the one egui wants; over the world (no window under the pointer)
    /// the look of what is there (`world`, `pointer::world`).
    pub fn pointer(&self, event_loop: &winit::event_loop::ActiveEventLoop, window: &Window, cursor: egui::CursorIcon, world: Option<crate::pointer::Look>) {
        let world = world.filter(|_| !self.ctx.is_pointer_over_egui() && self.ctx.dragged_id().is_none());
        crate::pointer::apply(event_loop, window, &self.ctx, cursor, world);
    }

    /// Gives the interface a window event; true when it used the event (the
    /// pointer is over one of its windows) and the game should not.
    /// The keys held with a click or a key, Shift, Ctrl and Alt, as the window tells of them: the interface is told,
    /// and takes nothing by it. Until 2026-11-24 it was never told: the window's event for them was kept from it, and
    /// a key press reaches it only while a text field is typed in, so no Shift+click or Ctrl+click of a real keyboard
    /// was ever one to the interface (the user's Shift+click on an item, which took the item up where it should show
    /// its info). The scripted clicks of the live tests hand their keys over themselves, which hid it.
    pub fn held_keys(&mut self, window: &Window, event: &WindowEvent) {
        if matches!(event, WindowEvent::ModifiersChanged(_)) {
            let _ = self.state.on_window_event(window, event);
        }
    }

    pub fn event(&mut self, window: &Window, event: &WindowEvent) -> bool {
        // (the interface hidden: nothing of it is there to take a click or a key, `Ui::run` keeps the pointer from it)
        if self.hidden.is_some() {
            let _ = self.state.on_window_event(window, event);
            return false;
        }
        // (a key is the interface's only while a text field is typed in: egui takes the keyboard whenever any widget has
        // the focus, and its Tab moves the focus to the first button, after which every game key went to the interface)
        if matches!(event, WindowEvent::KeyboardInput { .. }) && !self.ctx.text_edit_focused() && !crate::gui::host::keyboard_taken() {
            if let Some(id) = self.ctx.memory(|m| m.focused()) {
                self.ctx.memory_mut(|m| m.surrender_focus(id));
            }
            return false;
        }
        // (a press on a window's edge starts egui's resize, but its grab reaches a few points outside the window, where egui
        // does not count the pointer as over it: without this the press went to the world, which locked the cursor for
        // mouse look and moved the camera instead)
        let on_edge = matches!(event, WindowEvent::MouseInput { state: winit::event::ElementState::Pressed, .. }) && self.ctx.input(|i| i.pointer.latest_pos()).is_some_and(|at| self.on_window_edge(at));
        self.state.on_window_event(window, event).consumed || on_edge
    }

    /// Whether `at` is within a shown window's resize grab, outside its area.
    fn on_window_edge(&self, at: egui::Pos2) -> bool {
        let style = self.ctx.global_style();
        let (side, corner) = (style.interaction.resize_grab_radius_side, style.interaction.resize_grab_radius_corner);
        // (the sides' grab, and the corners' wider one)
        let grabs = |r: egui::Rect| r.expand(side).contains(at) || [r.left_top(), r.right_top(), r.left_bottom(), r.right_bottom()].iter().any(|c| c.distance(at) <= corner);
        self.ctx.memory(|m| {
            let shown = m.areas().visible_layer_ids();
            shown.iter().filter(|l| l.order == egui::Order::Middle).filter_map(|l| m.area_rect(l.id)).any(|r| !r.contains(at) && grabs(r))
        })
    }

    /// Where the web page goes, in the window's physical pixels (x, y, width, height), while its window is open.
    #[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
    pub fn browser_bounds(&self) -> Option<(i32, i32, u32, u32)> {
        let r = self.browser.area?;
        let k = self.ctx.pixels_per_point();
        Some(((r.min.x * k).round() as i32, (r.min.y * k).round() as i32, (r.width() * k).round() as u32, (r.height() * k).round() as u32))
    }

    /// What is under the pointer (for the mouse log): the interface's layer there and the widget it is dragging.
    pub fn under_pointer(&self) -> String {
        let at = self.ctx.pointer_latest_pos();
        format!("layer {:?}, dragging {:?}", at.and_then(|p| self.ctx.layer_id_at(p)), self.ctx.dragged_id())
    }

    /// Escape: closes the windows that ask for it ([`escape_closes`]), each as its close button would the next time it is drawn
    /// (`chrome::close_soon`), and the tip window. A window whose pin is down stays, as in the original.
    pub fn close_with_escape(&mut self) {
        // (whatever is in hand goes back: an item, a split, a carried tab or rollup page. Every drag object's
        // `Cancel` is a slot of the Escape signal, `WindowController_c::BeginDrag` 0x10157842 / FUN_10158eea. The
        // key is the game's here and never the interface library's, so until 2026-11-25 the interface's own test
        // for it saw nothing from a real keyboard.)
        crate::gear::put_down();
        for window in self.bag_windows.values_mut() {
            window.put_back();
        }
        crate::docks::cancel_carry();
        self.chat.cancel_carry();
        let store = self.control_center.as_ref().map(|cc| &cc.store);
        let esc = |name: &str| match store.and_then(|s| s.get(name)) {
            Some(_) => store.is_some_and(|s| s.get_bool(name)),
            None => esc_default(name),
        };
        for name in escape_closes(None, self.shop.partner.is_some(), &esc) {
            crate::chrome::close_soon(name);
        }
        // (the containers' windows, each by its own name: a corpse's by `esc_corpses`, a chest's by `esc_chests`)
        for window in self.bag_windows.values().filter(|w| w.open && !w.own) {
            if let (Some(Some(option)), Some(temp)) = (escape_option("loot", window.kind(), false), window.temp) {
                let name = format!("TempContainer_{temp}");
                if esc(option) {
                    crate::chrome::close_soon(&name);
                }
            }
        }
        // (one's own backpacks, each a window of its own: `esc_backpacks`, FUN_100ccefe)
        if esc("esc_backpacks") {
            for (identity, _) in self.bag_windows.iter().filter(|(_, w)| w.open && w.own) {
                crate::chrome::close_soon(&format!("Container_{}x{}", identity.0, identity.1));
            }
        }
        if esc("esc_tips") {
            self.tips.close();
        }
    }

    /// Whether the window of that name is shown (the names of [`Ui::set_window`]).
    pub fn window_open(&self, name: &str) -> bool {
        if let Some(open) = self.extras.is_open(name) {
            return open;
        }
        match name {
            "inventory" => self.gear_open,
            "wear" => self.gear.wear_open(),
            "skills" => self.skills.open,
            "perks" => self.perks.open,
            "help" => self.help.open,
            "assistant" => crate::helpwindow::is_open(),
            "stats" => self.stats.open,
            "ncu" => self.ncu.open,
            "programs" => self.programs.open,
            "actions" => self.actions.open,
            "missions" | "mission" => self.mission_log.open,
            "tracker" | "missiontracker" | "mission tracker" => self.mission_log.tracker_open,
            "missionselection" => self.mission.open,
            "friends" => self.friends.open,
            "factions" | "faction" => self.faction.open,
            "raid" => self.raid.open,
            "team" => self.team.open,
            "vehicles" | "vehicle" => self.vehicles.open,
            "chatconfig" => self.chat.config.open,
            "lft" | "findteam" => self.lft.open,
            "knowledge" => self.knowledge.open,
            "pets" | "pet" => self.pets.open,
            "tradeskill" => self.tradeskill.open,
            "research" => self.research.open,
            "map" | "planetmap" => self.planet.open,
            "pfmap" | "map_window" => self.automap.pf_open,
            "automap" | "overlay" => self.automap.overlay,
            "optionpanel" => self.option_panel.open,
            "itemshop" => self.browser.showing(crate::browser::Mode::ItemStore),
            "petition" => self.browser.showing(crate::browser::Mode::Petition),
            "dailyrewards" => self.browser.showing(crate::browser::Mode::DailyRewards),
            _ => false,
        }
    }

    /// A step of a test script (`MAO_CAMERA_SCRIPT`'s `<what>@<argument>`), done to the interface as the mouse and the
    /// keys would: `open@<window>` and `close@<window>`; `click@<x>;<y>`, `rclick@...`, `dclick@...` and `move@...` at a
    /// place given in the screenshot's pixels; `sclick@...` and `srclick@...` with Shift held, `cclick@...` and
    /// `cdclick@...` (a double click) with Ctrl held; `type@<line>` into the chat's input (then `key@Enter` sends it);
    /// `text@<letters>` into whatever takes the keys; `key@<Enter|Escape|Tab|Up|Down|Backspace>`; `drag@<x>;<y>;<x>;<y>`
    /// presses at the first place and lets go at the second; `usebag@<n>` uses the inventory's n-th bag; `pginvite@<name>` invites a character of the friends list to one's private chat group; `target@<id>` selects the character with that id; `cast@<nano id>` runs a nano program of the character's; `useitem@<place or part of its name>` uses an inventory item and `wear@<part of its name>;<place>` moves one to a place; `teamreply@yes` (or `no`) answers a team invitation and `teamleave@` leaves the team. False
    /// for a step it does not know.
    pub fn script(&mut self, step: &str) -> bool {
        let Some((what, argument)) = step.split_once('@') else { return false };
        let at = || -> Option<egui::Pos2> {
            let (x, y) = argument.split_once(';')?;
            let k = self.ctx.pixels_per_point();
            Some(egui::pos2(x.trim().parse::<f32>().ok()? / k, y.trim().parse::<f32>().ok()? / k))
        };
        // (the keys held with a click: Shift for `s...`, Ctrl for `c...`)
        let held = match what {
            "sclick" | "srclick" => egui::Modifiers::SHIFT,
            "cclick" | "cdclick" => egui::Modifiers::CTRL,
            _ => egui::Modifiers::NONE,
        };
        let press = |pos: egui::Pos2, button: egui::PointerButton, pressed: bool| egui::Event::PointerButton { pos, button, pressed, modifiers: held };
        match what {
            "open" | "close" => return self.set_window(argument, what == "open"),
            "move" | "click" | "rclick" | "dclick" | "sclick" | "srclick" | "cclick" | "cdclick" => {
                let Some(pos) = at() else { return false };
                let button = if matches!(what, "rclick" | "srclick") { egui::PointerButton::Secondary } else { egui::PointerButton::Primary };
                // (the pointer comes to rest a frame before the button goes down, and each press and release has its frame)
                self.injected.push_back(vec![egui::Event::PointerMoved(pos)]);
                // (the keys go down as the pointer comes to rest and up a frame after the click: the windows read them from
                // the frame, not from the click)
                self.injected.push_back(if held.is_none() { vec![egui::Event::PointerMoved(pos)] } else { vec![egui::Event::PointerMoved(pos), egui::Event::ModifiersChanged(held)] });
                for _ in 0..match what {
                    "move" => 0,
                    "dclick" | "cdclick" => 2,
                    _ => 1,
                } {
                    self.injected.push_back(vec![press(pos, button, true)]);
                    self.injected.push_back(vec![press(pos, button, false)]);
                }
                if !held.is_none() {
                    self.injected.push_back(vec![egui::Event::ModifiersChanged(egui::Modifiers::NONE)]);
                }
            }
            // (`market@`: the market's page as a market terminal's use opens it, for a test away from a terminal)
            "market" => self.browser.show_page(crate::browser::request(crate::browser::Mode::Market)),
            // (`rhold@x;y`: the right button held at a place for about a second, then let go)
            "rhold" => {
                let Some(pos) = at() else { return false };
                self.injected.push_back(vec![egui::Event::PointerMoved(pos)]);
                self.injected.push_back(vec![egui::Event::PointerMoved(pos)]);
                self.injected.push_back(vec![press(pos, egui::PointerButton::Secondary, true)]);
                for _ in 0..90 {
                    self.injected.push_back(vec![egui::Event::PointerMoved(pos)]);
                }
                self.injected.push_back(vec![press(pos, egui::PointerButton::Secondary, false)]);
            }
            "usebag" => self.script_bag = Some(argument.trim().parse().unwrap_or(1)),
            // (`scanbags@`: the item finder's "Look into my bags")
            "scanbags" => crate::itemindex::ask_scan(),
            "pginvite" => self.script_invite = Some(argument.trim().to_string()),
            "target" => self.script_target = argument.trim().parse().ok(),
            "useobject" => self.script_object = argument.split_once(';').and_then(|(kind, id)| Some((u32::from_str_radix(kind.trim().trim_start_matches("0x"), 16).ok()?, id.trim().parse().ok()?))),
            "cast" => self.script_cast = argument.trim().parse().ok(),
            "useitem" => self.script_use = Some(argument.trim().to_string()),
            "give" => self.script_give = Some(argument.trim().to_string()),
            "tradeadd" => self.script_trade_add = Some(argument.trim().to_string()),
            "tradedecline" => self.script_trade = Some(crate::shop::ShopCommand::Close),
            "tradeconfirm" => self.script_trade = Some(crate::shop::ShopCommand::Confirm),
            "traderemove" => match argument.split_once(';').and_then(|(kind, place)| Some((u32::from_str_radix(kind.trim(), 16).ok()?, u32::from_str_radix(place.trim(), 16).ok()?))) {
                // (`traderemove@6c;0`: the item named by these two words, hexadecimal, as one's own)
                Some((kind, place)) => self.script_trade = Some(crate::shop::ShopCommand::Remove([0xc350, 0, kind, place])),
                None => crate::shop::SCRIPT_REMOVE.store(true, std::sync::atomic::Ordering::Relaxed),
            },
            "giveaccept" => {
                if let Some(t) = self.npc_chat.trade.as_mut() {
                    t.script_accept = true;
                }
            }
            "useon" => {
                let number = |t: &str| t.trim().strip_prefix("0x").map_or_else(|| t.trim().parse().ok(), |h| u32::from_str_radix(h, 16).ok());
                let parts: Vec<&str> = argument.split(';').collect();
                self.script_use_on = match parts[..] {
                    [words, kind, id] => number(kind).zip(number(id)).map(|onto| (words.trim().to_string(), onto)),
                    _ => None,
                };
            }
            "wear" => self.script_move = argument.split_once(';').and_then(|(name, to)| Some((name.trim().to_string(), to.trim().parse().ok()?))),
            "teamleave" => crate::team::send(crate::team::Command::Leave),
            // (the answer to a team invitation that is waiting, as its box's Yes or No)
            "teamreply" => {
                if let Some((id, _)) = crate::team::with(|t| t.invite.take()) {
                    crate::team::send(crate::team::Command::Reply(id, argument.trim() == "yes"));
                } else {
                    eprintln!("script: no team invitation to answer");
                }
            }
            "drag" => {
                let k = self.ctx.pixels_per_point();
                let v: Vec<f32> = argument.split(';').filter_map(|t| t.trim().parse::<f32>().ok()).map(|p| p / k).collect();
                let [x1, y1, x2, y2] = v[..] else { return false };
                let (from, to) = (egui::pos2(x1, y1), egui::pos2(x2, y2));
                self.injected.push_back(vec![egui::Event::PointerMoved(from)]);
                self.injected.push_back(vec![egui::Event::PointerMoved(from)]);
                self.injected.push_back(vec![press(from, egui::PointerButton::Primary, true)]);
                // (the pointer on its way, a few frames of it, then at rest before the button comes up)
                for step in 1..=8 {
                    self.injected.push_back(vec![egui::Event::PointerMoved(from + (to - from) * (step as f32 / 8.0))]);
                }
                self.injected.push_back(vec![egui::Event::PointerMoved(to)]);
                self.injected.push_back(vec![press(to, egui::PointerButton::Primary, false)]);
            }
            "type" => self.chat.type_text(argument),
            "text" => self.injected.push_back(vec![egui::Event::Text(argument.to_string())]),
            "key" => {
                let key = match argument {
                    "Enter" => egui::Key::Enter,
                    "Escape" => egui::Key::Escape,
                    "Tab" => egui::Key::Tab,
                    "Up" => egui::Key::ArrowUp,
                    "Down" => egui::Key::ArrowDown,
                    "Backspace" => egui::Key::Backspace,
                    _ => return false,
                };
                for pressed in [true, false] {
                    self.injected.push_back(vec![egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE }]);
                }
            }
            _ => return false,
        }
        true
    }

    /// A new level's notice set (`notices.rs`, `notices::IP` ...): its button shows unless the preference
    /// `ShowIPPerkbutton` is off (or, for research, the research window is open).
    pub fn notice(&mut self, which: usize) {
        let shown = self.control_center.as_ref().and_then(|cc| cc.store.get("ShowIPPerkbutton")).is_none_or(|v| v.as_bool());
        self.notices.set(which, shown, self.research.open);
    }

    /// Shows or hides a window by name (`/open`, `/close`); an empty name with `open` false hides them all. False for an unknown name.
    pub fn set_window(&mut self, name: &str, open: bool) -> bool {
        let name = name.trim().to_lowercase();
        if name.is_empty() {
            if open {
                return false;
            }
            self.gear_open = false;
            self.gear.set_wear_open(false);
            self.whompah_open = false;
            self.stats.open = false;
            self.skills.open = false;
            self.ncu.open = false;
            self.friends.open = false;
            self.programs.open = false;
            self.perks.open = false;
            self.help.open = false;
            self.actions.open = false;
            self.mission.open = false;
            self.mission_log.open = false;
            self.planet.open = false;
            self.mail.open = false;
            self.automap.overlay = false;
            for window in self.bag_windows.values_mut().filter(|w| !w.own) {
                window.open = false;
            }
            self.extras.close_all();
            return true;
        }
        // (this client's own tool windows)
        if let Some(flag) = self.extras.window(&name) {
            *flag = open;
            return true;
        }
        // (`checkrewards_window`, the menus' "Pending Rewards": no window, the server is asked for what is waiting,
        // `BrowserModule_c::SlotCheckRewardsActivated` 0x1010a9e1)
        if matches!(name.as_str(), "checkrewards" | "pending rewards" | "pendingrewards") {
            if open {
                crate::net::request_claims(true);
            }
            return true;
        }
        // (`/bank close`: the container window while it shows the bank; nothing opens it by name)
        if name == "bank" {
            if !open {
                for window in self.bag_windows.values_mut().filter(|w| w.kind() == Some(crate::loot::BANK)) {
                    window.open = false;
                }
            }
            return !open;
        }
        // (the help assistant, which keeps its own window: `helpwindow.rs`)
        if matches!(name.as_str(), "assistant" | "guides" | "ask") {
            crate::helpwindow::set_open(open);
            return true;
        }
        // (BrowserModule_c's windows: the web pages)
        let web = match name.as_str() {
            "itemshop" | "item shop" => Some(crate::browser::Mode::ItemStore),
            "petition" => Some(crate::browser::Mode::Petition),
            "dailyrewards" | "daily rewards" => Some(crate::browser::Mode::DailyRewards),
            _ => None,
        };
        if let Some(mode) = web {
            if open && !self.browser.showing(mode) {
                self.browser.show_page(crate::browser::request(mode));
            } else if !open && self.browser.showing(mode) {
                self.browser.open = false;
            }
            return true;
        }
        // (the containers' windows: each is shut by name; nothing opens one)
        if matches!(name.as_str(), "loot" | "container") {
            if !open {
                for window in self.bag_windows.values_mut().filter(|w| !w.own) {
                    window.open = false;
                }
            }
            return true;
        }
        if name == "wear" {
            self.gear.set_wear_open(open);
            return true;
        }
        let flag: &mut bool = match name.as_str() {
            "inventory" | "items" | "gear" => &mut self.gear_open,
            "stats" => &mut self.stats.open,
            "skills" => &mut self.skills.open,
            "team" => &mut self.team.open,
            "pets" | "pet" => &mut self.pets.open,
            "tradeskill" => &mut self.tradeskill.open,
            "research" => &mut self.research.open,
            "factions" | "faction" => &mut self.faction.open,
            "raid" => &mut self.raid.open,
            "lft" | "findteam" | "looking for team" => &mut self.lft.open,
            "knowledge" | "reference" => &mut self.knowledge.open,
            "ncu" | "nanos" => &mut self.ncu.open,
            "friends" => &mut self.friends.open,
            "programs" | "nano programs" => &mut self.programs.open,
            "perks" => &mut self.perks.open,
            "help" => &mut self.help.open,
            "actions" => &mut self.actions.open,
            "missions" | "mission" => &mut self.mission_log.open,
            "tracker" | "missiontracker" | "mission tracker" => &mut self.mission_log.tracker_open,
            "missionselection" | "mission selection" => &mut self.mission.open,
            "mail" => &mut self.mail.open,
            "signup" => &mut self.signup.open,
            "laser" | "lasertarget" => &mut self.laser.open,
            "battlestation" => &mut self.battle.open,
            "towerbuild" | "buildmenu" => &mut self.tower.open,
            "vehicles" | "vehicle" => &mut self.vehicles.open,
            "map" | "planetmap" | "planet map" => &mut self.planet.open,
            "pfmap" | "pf map" | "map_window" => &mut self.automap.pf_open,
            "automap" | "overlay" => &mut self.automap.overlay,
            "chat" => &mut self.chat.open,
            "chatconfig" | "chat config" => &mut self.chat.config.open,
            "whompah" | "whom-pah" | "travel" => &mut self.whompah_open,
            "optionpanel" | "option panel" => &mut self.option_panel.open,
            "options" | "client settings" => &mut self.options_open,
            _ => return false,
        };
        *flag = open;
        true
    }

    /// Shows a window by name, as [`Ui::set_window`] does, but for the option panel, which is the skin's: without
    /// one, the client's own settings window, as the options key (the search bar's and the controller's wheel's).
    pub fn show_named(&mut self, name: &str) {
        if name == "optionpanel" {
            let dirs: Vec<std::path::PathBuf> = crate::skin::skin(&self.ctx).map(|s| s.dirs().into_iter().map(|d| d.to_path_buf()).collect()).unwrap_or_default();
            if crate::gui::options::skin_has_panel(&dirs) {
                self.option_panel.open = true;
            } else {
                self.options_open = true;
            }
        } else {
            self.set_window(name, true);
        }
    }

    /// Does what the search bar chose (`search.rs`).
    fn search_do(&mut self, deed: crate::search::Do, settings: &mut Settings, requests: &mut Requests) {
        use crate::search::Do;
        let on_off = |on: bool| if on { "on" } else { "off" };
        match deed {
            Do::Window(name) => self.show_named(&name),
            Do::Info(url) => self.info.show_url(&url),
            Do::Cast(id) => requests.cast_id = Some(id),
            Do::UseItem(place) => requests.item_uses.push(place),
            Do::Type(line) => self.chat.type_text(&line),
            Do::Run(line) => {
                let out = self.chat.run_unkept(&line);
                self.chat.outs.extend(out);
            }
            Do::Switch(name) => {
                if let Some(on) = crate::search::switch(settings, name) {
                    let title = crate::search::SETTINGS.iter().find(|s| s.1 == name).map_or(name, |s| s.0);
                    requests.save = true;
                    requests.lines.push(format!("{title}: now {}.", on_off(on)));
                }
            }
            Do::SwitchOption { var, label } => {
                if let Some(cc) = self.control_center.as_mut() {
                    let on = !cc.store.get_bool(&var);
                    cc.store.set_user(&var, crate::gui::variant::Variant::Bool(on));
                    requests.lines.push(format!("{label}: now {}.", on_off(on)));
                }
            }
            Do::OptionPage(page) => self.option_panel.show_page(page),
            Do::Place(playfield) => self.planet.show_place(playfield),
        }
    }

    /// The options key (F10, `optionpanel_window`): the skin's option panel when the skin has one, else (and from the
    /// panel's "Client settings") the client's own settings window.
    pub fn toggle_options(&mut self) {
        let dirs: Vec<std::path::PathBuf> = crate::skin::skin(&self.ctx).map(|s| s.dirs().into_iter().map(|d| d.to_path_buf()).collect()).unwrap_or_default();
        if crate::gui::options::skin_has_panel(&dirs) {
            self.option_panel.open = !self.option_panel.open;
        } else {
            self.options_open = !self.options_open;
            self.rebinding = None;
        }
    }

    /// Seconds on the hotbars' clock.
    pub fn now(&self) -> f64 {
        self.clock.elapsed().as_secs_f64()
    }

    /// Lays the interface out for one frame.
    /// `project` finds where a world point lands on the screen (0..1 from the top left).
    pub fn run(&mut self, window: &Window, settings: &mut Settings, hud: &Hud, project: &dyn Fn(Vec3) -> Option<[f32; 2]>) -> (Frame, Requests) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f32().max(1e-4);
        self.last_frame = now;
        self.fps += (1.0 / dt - self.fps) * 0.05;
        if settings.perf_overlay {
            self.perf.frame(dt, hud.gpu.gpu_ms);
        }
        let perf = &self.perf;
        let names = self.open_names();
        if names != self.open_seen {
            crate::layout::save_open(&names);
            self.open_seen = names;
        }
        let states: Vec<&str> = ["inventory", "stats", "ncu", "programs", "actions", "missions", "friends", "map"].into_iter().filter(|n| self.window_open(n)).collect();
        let cc_open: Vec<(&str, bool)> = crate::gui::controlcenter::WINDOWS.iter().map(|(_, n)| (*n, if *n == "options" { self.options_open } else { self.window_open(n) })).collect();
        let mut menu_click: Option<&'static str> = None;
        let mut raw = self.state.take_egui_input(window);
        // (a test script's clicks and keys, a frame's worth at a time)
        if let Some(events) = self.injected.pop_front() {
            raw.events.extend(events);
        }
        // (the interface hidden: the pointer is gone from its point of view, so no hidden window is hovered, pressed or
        // scrolled; the keys still reach it as they do, only while a text field is typed in, which hiding ended)
        if self.hidden.is_some() {
            raw.events.retain(|e| !pointer_event(e));
            raw.events.push(egui::Event::PointerGone);
        }
        let hint = self.hidden.map(|since| hidden_hint_alpha(since.elapsed().as_secs_f32())).filter(|a| *a > 0.0).map(|alpha| {
            let key = settings.keymap.saved_keys(Action::HideInterface);
            let key = key.split(", ").find(|k| *k != crate::settings::INACTIVE).unwrap_or("");
            let text = if key.is_empty() { "The interface is hidden: the hide_interface key shows it again (Escape too)".to_string() } else { format!("The interface is hidden: {key} shows it again (Escape too)") };
            (text, alpha)
        });
        let hidden = self.hidden.is_some();
        let mut requests = Requests::default();
        // (a test script's bags: used as the inventory's menu uses an item)
        if let Some(name) = self.script_invite.take() {
            match hud.friends.iter().find(|f| f.name.eq_ignore_ascii_case(&name)) {
                Some(friend) => self.chat.outs.push(crate::chatwindow::Out::PrivateInvite { id: friend.id }),
                None => eprintln!("script: {name} is not in the friends list"),
            }
        }
        requests.select_id = self.script_target.take();
        requests.use_object = self.script_object.take();
        requests.cast_id = self.script_cast.take();
        // (an item by its place's number, or the first of the inventory whose name has the words)
        let named = |words: &str| -> Option<u32> {
            words.parse().ok().or_else(|| {
                let found = hud.gear.iter().find(|g| g.name.to_lowercase().contains(&words.to_lowercase())).map(|g| g.slot);
                if found.is_none() {
                    eprintln!("script: no item named {words:?} among {:?}", hud.gear.iter().map(|g| (g.slot, g.name.as_str())).collect::<Vec<_>>());
                }
                found
            })
        };
        if let Some(words) = self.script_use.take() {
            requests.item_uses.extend(named(&words));
        }
        if let Some(words) = self.script_trade_add.take() {
            self.script_trade = named(&words).map(crate::shop::ShopCommand::Sell);
        }
        if let Some(command) = self.script_trade.take() {
            requests.shop = Some(command);
        }
        if let Some(words) = self.script_give.take() {
            let slot = named(&words);
            match self.npc_chat.trade.as_mut() {
                Some(t) => t.script_give = slot,
                None => eprintln!("script: no trade with an NPC is open to give {words:?} in"),
            }
        }
        if let Some((words, onto)) = self.script_use_on.take() {
            requests.item_use_ons.extend(named(&words).map(|slot| (mao_net::inventory::place_identity(slot), onto)));
        }
        if let Some((words, to)) = self.script_move.take() {
            requests.item_moves.extend(named(&words).map(|from| (from, to)));
        }
        if let Some(nth) = self.script_bag.take() {
            let bags: Vec<&crate::gear::GearItem> = hud.gear.iter().filter(|g| g.bag).collect();
            eprintln!("script: {} bags in the inventory; using number {nth}", bags.len());
            requests.item_uses.extend(bags.get(nth.saturating_sub(1)).map(|g| g.slot));
        }
        // (the search bar opened: it is told what there is to find, `search.rs`)
        if self.extras.search.wants_entries() {
            let options = self.option_panel.listed(&self.ctx, self.control_center.as_ref().map(|cc| &cc.store));
            // (the playfields on the planet map the window shows, each name once)
            let mut places: Vec<(u32, String)> = match (crate::planetmaps::for_window(crate::planetmaps::expansion_playfield(hud.playfield)), crate::net::playfield_names()) {
                (Some(map), Some(names)) => map.places.keys().filter_map(|pf| names.get(pf).filter(|n| !n.is_empty()).map(|n| (*pf, n.clone()))).collect(),
                _ => Vec::new(),
            };
            places.sort_by(|a, b| (&a.1, a.0).cmp(&(&b.1, b.0)));
            places.dedup_by(|a, b| a.1 == b.1);
            let sources = crate::search::Sources {
                character: &hud.character_name,
                carried: hud.gear.iter().map(|g| (g.slot, g.item_id, g.high_id, g.quality, g.count as u32, g.name.as_str(), g.bag)).collect(),
                known: crate::itemindex::all(),
                now: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()),
                programs: hud.programs.iter().map(|p| (p.id, p.name.as_str())).collect(),
                friends: hud.friends.iter().filter(|f| !f.recent).map(|f| (f.name.as_str(), f.online)).collect(),
                options,
                places,
            };
            let entries = crate::search::build(&sources, settings);
            self.extras.search.set_entries(entries);
        }
        let mut search_deed: Option<crate::search::Do> = None;
        let (options_open, rebinding, fps, palette, themes) = (&mut self.options_open, &mut self.rebinding, self.fps, &self.palette, &self.themes);
        let (gear_open, gear, whompah_open) = (&mut self.gear_open, &mut self.gear, &mut self.whompah_open);
        let (mission, mail, shop, actions, automap, stats_window, skills_window, ncu_window, chat_window) = (&mut self.mission, &mut self.mail, &mut self.shop, &mut self.actions, &mut self.automap, &mut self.stats, &mut self.skills, &mut self.ncu, &mut self.chat);
        let team_window = &mut self.team;
        let teleport_window = &mut self.teleport;
        let signup_window = &mut self.signup;
        let laser_window = &mut self.laser;
        let battle_window = &mut self.battle;
        let tower_window = &mut self.tower;
        let city_terminal = &mut self.city_terminal;
        let pet_window = &mut self.pets;
        let tradeskill_window = &mut self.tradeskill;
        let research_window = &mut self.research;
        let vehicles_window = &mut self.vehicles;
        let faction_window = &mut self.faction;
        let extras = &mut self.extras;
        let (raid_window, lft_window, knowledge_window) = (&mut self.raid, &mut self.lft, &mut self.knowledge);
        let (friends_window, programs_window, perks_window, help_window) = (&mut self.friends, &mut self.programs, &mut self.perks, &mut self.help);
        let info_view = &mut self.info;
        let tips = &mut self.tips;
        let notices = &mut self.notices;
        let npc_chat = &mut self.npc_chat;
        let (mission_log, planet) = (&mut self.mission_log, &mut self.planet);
        let browser = &mut self.browser;
        let market_send = &mut self.market_send;
        let control_center = &mut self.control_center;
        let target_ncu = &mut self.target_ncu;
        let duel_done = &mut self.duel_done;
        let duel_told = &mut self.duel_told;
        let bag_windows = &mut self.bag_windows;
        let option_panel = &mut self.option_panel;
        let visual_flags = &mut self.visual_flags;
        let mut cc_windows: Vec<(&'static str, bool)> = Vec::new();
        let (hotbars, clock_now) = (&mut self.hotbars, self.clock.elapsed().as_secs_f64());
        let shortcut_bars = &mut self.shortcut_bars;
        let remember_started = crate::prof::lap("ui-begin", now);
        crate::layout::remember(&self.ctx);
        let rollup_started = crate::prof::lap("ui-remember", remember_started);
        crate::rollup::begin_frame();
        // (the options' slider: `zoom_factor` multiplies the window's own scale)
        set_interface_size(&self.ctx, &mut raw, settings.ui_scale);
        crate::gui::host::begin_frame();
        let layout_started = crate::prof::lap("ui-host", rollup_started);
        // (`MAO_PROFILE`: the windows timed in groups, `ui-w-*`, and egui's own end of the pass after them)
        let mut closure_end = std::time::Instant::now();
        let output = self.ctx.run_ui(raw, |ui| {
            let mut wt = std::time::Instant::now();
            let ctx = ui.ctx().clone();
            // (away from the keyboard, `afk.rs`: the frame's input is looked at before anything typed or clicked is
            // carried out. The `AutoAFK` setting is on in the game's own settings; a game master, stat 215, does not
            // go away by itself)
            let auto_afk = control_center.as_ref().and_then(|cc| cc.store.get("AutoAFK")).is_none_or(|v| v.as_bool());
            let game_master = hud.stats.get(&215).is_some_and(|v| *v != 0);
            chat_window.away_input(&ctx, auto_afk, game_master);
            // (the character's stats, for the tips of the windows that are not handed them)
            crate::gear::set_reader(&hud.stats);
            crate::gear::set_reader_perks(&hud.perk_state.owned);
            crate::missing::set_enabled(settings.missing_in_tips);
            // (a stack being split by the mouse: its count follows the mouse, before the windows look)
            crate::gear::count_frame(&ctx);
            // (the macros pressed and the running script's next line, carried out as if typed)
            chat_window.script_frame(ctx.input(|i| i.stable_dt));
            // (the search bar, before the windows: Enter, Escape and the arrows are its own while it is up)
            search_deed = extras.search.show(&ctx, palette);
            let hud_started = std::time::Instant::now();
            hud_layer(&ctx, hud, project, fps, settings.mode, palette);
            crate::gamepad::draw(&ctx, palette, &hud.pad);
            crate::prof::lap("ui-hud", hud_started);
            if settings.perf_overlay {
                perf.show(&ctx, &hud.gpu, palette);
            }
            wt = crate::prof::lap("ui-w-start", wt);
            notification_layer(&ctx, control_center.as_ref().map(|cc| &cc.store), palette);
            let booths: Vec<[f32; 2]> = hud.labels.iter().map(|l| [l.world.x, l.world.y]).collect();
            let notum_wars = hud.stats.get(&389).is_some_and(|e| e & 1 != 0);
            automap.set_land_control(hud.land_map.as_ref(), hud.lc_district.as_ref());
            automap.placing = tower_window.placing();
            // (the original's playfield map window; this client's own round corner map and overlay as a setting)
            if settings.own_map {
                automap.show(&ctx, hud.position.map(|p| ([p[0], p[2]], hud.heading)), hud.camera_yaw, &hud.map_dots, &booths, &hud.towers, notum_wars, &hud.location, palette);
            }
            automap.pf_window(&ctx, hud.position.map(|p| ([p[0], p[2]], hud.heading)), &hud.pf_dots, &hud.towers, notum_wars, palette);
            wt = crate::prof::lap("ui-w-map", wt);
            // (made again after a switch of theme or skin folder: the old one is the old skin's views, menus and docks)
            if control_center.as_ref().is_some_and(|cc| cc.stale()) {
                *control_center = None;
            }
            if control_center.is_none() && crate::skin::skin(&ctx).is_some() {
                *control_center = crate::gui::controlcenter::ControlCenter::load(&ctx);
            }
            let mut shortcut_bars_shown = true;
            // (no control center: the rollup column from the screen's top; with one, from its dock's, set below)
            if control_center.is_none() {
                crate::rollup::set_dock(None);
            }
            if let Some(cc) = control_center.as_mut() {
                let out = cc.show(&ctx, palette, &hud.stats, &|n| cc_open.iter().any(|(m, on)| *m == n && *on));
                cc_windows = out.windows;
                // (the original's "wait for vertical sync" is this client's own setting of that: it follows the option)
                if let Some(wait) = out.changed.iter().find(|c| c.0 == "WaitForVertSync").map(|c| c.1 != 0.0)
                    && settings.vsync != wait
                {
                    settings.vsync = wait;
                    settings.save();
                }
                // (the original's view distance is a share of 1000: the camera's far plane, not under 50.2, N3.dll
                // 0x1001fc91. It sets this client's own view distance, which goes further when set in the launcher.)
                if let Some(share) = out.changed.iter().find(|c| c.0 == "ViewDistance").map(|c| c.1 as f32) {
                    settings.view_distance = (share * 1000.0).max(50.2);
                    settings.save();
                }
                // (and its character distance, 5 to 80 and 70 for anything else, N3.dll 0x1001f964, this client's own)
                if let Some(metres) = out.changed.iter().find(|c| c.0 == "DisplayCharViewDistance").map(|c| c.1 as f32) {
                    settings.char_distance = if (5.0..=80.0).contains(&metres) { metres.round() } else { 70.0 };
                    settings.save();
                }
                // (the option panel's "Number of shortcut bars" and "Lock shortcut bars" are this client's settings of them,
                // `NumHotbars` and `LockHotbars`, which FUN_100d9e5f reads: until 2026-11-21 they set values nothing read,
                // and a bar added there never came. The other way too: the settings into the values, which the panel
                // shows.)
                if crate::shortcutbar::follow_options(&out.changed, &mut settings.hotbars, &mut settings.lock_hotbars) {
                    settings.save();
                }
                {
                    use crate::gui::variant::Variant;
                    if cc.store.get("NumHotbars").map(Variant::as_double) != Some(f64::from(settings.hotbars)) {
                        cc.store.set("NumHotbars", Variant::from(i32::from(settings.hotbars)));
                    }
                    if cc.store.get("LockHotbars").map(Variant::as_bool) != Some(settings.lock_hotbars) {
                        cc.store.set("LockHotbars", Variant::from(settings.lock_hotbars));
                    }
                }
                // (and its "Hide/show shortcut bars", `shortcutbar_window`)
                shortcut_bars_shown = cc.store.get("shortcutbar_window").is_none_or(|v| v.as_bool());
                for command in out.commands {
                    if let Some(line) = chat_window.run(&command) {
                        requests.chat.push(line);
                    }
                }
                // (a perk action picked in the perk menu: used as the Actions window uses one)
                if let Some(&template) = out.perks.last() {
                    let name = crate::actions::perk_menu().into_iter().find(|p| p.0 == template).map(|p| p.1).unwrap_or_default();
                    requests.action = Some(hotbar::Action::Special { id: template, name, icon: None });
                }
                // (a menu entry's chat script dragged: a macro made, saved and carried as `/macro` does, GUI.dll
                // FUN_10065798 raising the shortcut bar's FUN_100d8c4a)
                for (name, command) in out.macros {
                    let id = crate::macros::create(&name, &command);
                    let name = crate::macros::get(id).map_or(name, |m| m.name);
                    chat_window.macro_made = Some((id, name));
                }
                let (storms, intensity, warning, seconds) = (&mut settings.modern_storms, &mut settings.storm_intensity, &mut settings.buff_warning, &mut settings.buff_warning_seconds);
                if option_panel.show(&ctx, palette, &mut cc.store, &hud.stats, &mut settings.keymap, &mut |ui, page| match page {
                    crate::gui::options::ENVIRONMENT => crate::precipitation::options(ui, storms, intensity),
                    crate::gui::options::BEHAVIOUR => crate::buffwatch::options(ui, warning, seconds),
                    _ => false,
                }) {
                    requests.save = true;
                }
                if std::mem::take(&mut option_panel.client_settings) {
                    *options_open = true;
                }
                // (the wings, bars and buttons where the skin's ControlCenter.xml docks them)
                // (the NCU in use: the server does not send stat 180 for one's own character, so, as the NCU window does, the
                // running nanos' costs are summed for the strip)
                let with_ncu;
                let stats = if hud.stats.contains_key(&180) || hud.nanos.is_empty() {
                    &hud.stats
                } else {
                    let mut stats = hud.stats.clone();
                    stats.insert(180, hud.nanos.iter().map(|n| i64::from(n.cost)).sum());
                    with_ncu = stats;
                    &with_ncu
                };
                let clicks = crate::vitals::show_docked(&ctx, hud.camera_yaw, stats, &hud.stat_parts, palette, &cc.docks);
                cc.raise(&ctx);
                // (the rollup column lives in its dock, under the mini toolbar)
                crate::rollup::set_dock(cc.docks.rollup);
                if let Some(t) = clicks.target {
                    menu_click = Some(t);
                }
                if clicks.aggdef.is_some() {
                    requests.aggdef = clicks.aggdef;
                }
            } else if let Some(w) = crate::vitals::show(&ctx, hud.camera_yaw, &hud.stats, &hud.stat_parts, palette, &|n| states.contains(&n), true) {
                menu_click = Some(w);
            }
            if settings.smart_hotbar {
                hotbar_layer(&ctx, hotbars, gear, &hud.gear, &*actions, clock_now, palette, &mut requests);
            } else if shortcut_bars_shown {
                shortcut_layer(&ctx, shortcut_bars, settings.hotbars as usize, settings.lock_hotbars, gear, &hud.gear, &*actions, palette, &mut requests);
            }
            wt = crate::prof::lap("ui-w-cc", wt);
            if stats_window.open {
                stats_window.show(&ctx, &hud.character_name, &hud.stats, &hud.stat_parts, palette);
            }
            // (what to do with an invitation to a private chat group: the option's, `ChatPGInviteAction`)
            wt = crate::prof::lap("ui-w-stats", wt);
            chat_window.invite_action = control_center.as_ref().and_then(|cc| cc.store.get("ChatPGInviteAction")).map_or(1, |v| v.as_int32());
            // (the warning when a line goes to a group the window does not show: on in the game's own settings)
            chat_window.warn_unshown = control_center.as_ref().and_then(|cc| cc.store.get("ChatWarnWhenSpeakingToUnsubGroups")).is_none_or(|v| v.as_bool());
            // (when a line of a fading chat window starts to go and how long it takes: 8 and 0.3 seconds in the game's settings)
            let seconds = |name: &str, or: f32| control_center.as_ref().and_then(|cc| cc.store.get(name)).map_or(or, |v| v.as_float());
            chat_window.fade_times = (seconds("ChatTextFadeDelay", 8.0), seconds("ChatTextFadeTime", 0.3));
            // (the names a sent line's `%t`, `%f` and `%m` stand for: the selection, the one fought, the character)
            chat_window.names = crate::chat_commands::Names {
                own: hud.character_name.clone(),
                target: hud.target_bars.iter().find(|b| b.selected).map(|b| b.name.clone()),
                fighting: hud.target_bars.iter().find(|b| b.hostile).map(|b| b.name.clone()),
            };
            wt = crate::prof::lap("ui-w-chat-settings", wt);
            if let Some(out) = chat_window.show(&ctx, palette) {
                requests.chat.push(out);
            }
            wt = crate::prof::lap("ui-w-chat-show", wt);
            chat_window.away_frame(&ctx, palette, auto_afk, game_master);
            // (a macro just made rides on the pointer until it is dropped on a hotbar slot or let go elsewhere:
            // the original begins a drag of it, FUN_100d8c4a)
            if let Some((id, name)) = chat_window.macro_made.take() {
                egui::DragAndDrop::set_payload(&ctx, hotbar::Action::Macro { id, name });
            }
            requests.chat.append(&mut chat_window.outs);
            // (a window's "?" button: its help page, `chrome::HELP_PAGES`)
            for url in crate::chrome::take_help() {
                info_view.show_url(&url);
            }
            for url in requests.info_urls.drain(..) {
                info_view.show_url(&url);
            }
            for url in chat_window.links.drain(..) {
                info_view.show_url(&url);
            }
            // (one's own backpacks and the other containers, each in a window of its own: shown when opened, and again when
            // opened anew; another's container numbered by the lowest number no other window up has, FUN_100cb7f9)
            wt = crate::prof::lap("ui-w-chat", wt);
            bag_windows.retain(|identity, _| hud.bags.iter().chain(hud.loot.iter()).any(|b| b.identity == *identity));
            // (a container is shown once: one that is one's own bag is not another's container too. Two views of one
            // identity each opened the window anew, every frame, and its close button did nothing.)
            for view in hud.bags.iter().chain(hud.loot.iter().filter(|l| !hud.bags.iter().any(|b| b.identity == l.identity))) {
                if bag_windows.get(&view.identity).is_none_or(|w| w.handle_seen != Some((view.handle, view.opened))) {
                    let temp = (!view.own && view.identity.0 != crate::loot::BANK).then(|| crate::loot::free_number(bag_windows.iter().filter(|(id, w)| w.open && **id != view.identity).filter_map(|(_, w)| w.temp)));
                    let window = bag_windows.entry(view.identity).or_default();
                    (window.handle_seen, window.open, window.temp, window.own) = (Some((view.handle, view.opened)), true, temp, view.own);
                }
                let Some(window) = bag_windows.get_mut(&view.identity).filter(|w| w.open) else { continue };
                if let Some(take) = window.show(&ctx, view, palette)
                    && !requests.loot_take.as_ref().is_some_and(|before| before.stands_over(&take))
                {
                    requests.loot_take = Some(take);
                }
                for url in window.infos.drain(..) {
                    info_view.show_url(&url);
                }
                requests.feedback.append(&mut window.feedback);
                for line in window.told.drain(..) {
                    chat_window.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, line));
                }
                for link in window.references.drain(..) {
                    chat_window.add_text(&link);
                }
                // (an inventory item in hand right-clicked on an item of the container: used on it)
                if let Some((from, place)) = window.used_on.take() {
                    let onto = if view.identity.0 == crate::loot::BANK { (0x69, place) } else { (0x6b, view.handle << 16 | (place & 0xffff)) };
                    requests.item_use_ons.push((mao_net::inventory::place_identity(from), onto));
                }
                // (an item of the container in hand right-clicked on another of it: used on it, each named as the
                // container's items are)
                if let Some((from, place)) = window.used_within.take() {
                    let named = |place: u32| if view.identity.0 == crate::loot::BANK { (0x69, place) } else { (0x6b, view.handle << 16 | (place & 0xffff)) };
                    requests.item_use_ons.push((named(from), named(place)));
                }
                if let (Some(place), Some(at)) = (window.dropped_out.take(), ctx.input(|i| i.pointer.interact_pos())) {
                    let k = ctx.pixels_per_point();
                    requests.use_on = Some(((0x6b, view.handle << 16 | (place & 0xffff)), (at.x * k, at.y * k)));
                    if let Some(i) = view.items.iter().find(|i| i.slot == place) {
                        crate::dropitem::let_go(crate::dropitem::Held { identity: (0x6b, view.handle << 16 | (place & 0xffff)), place: None, name: i.name.clone(), low: i.item_id, high: i.high_id, flags: i.flags, can: i.can });
                    }
                }
            }
            crate::loot::set_item_in_hand(bag_windows.values().any(|w| w.holds_item()));
            // (the bank's window shut by the player, by its close or by name: the server is told, FUN_100ca891's
            // `N3Msg_UseItem(0xdead)`)
            if crate::loot::bank_shut(bag_windows.iter().find(|(id, _)| id.0 == crate::loot::BANK).map(|(_, w)| w.open)) {
                crate::net::close_bank();
            }
            wt = crate::prof::lap("ui-w-bags", wt);
            if help_window.open {
                help_window.show(&ctx, &settings.keymap, palette);
            }
            // (the help assistant; its sources changed: the settings are written)
            if crate::helpwindow::show(&ctx, palette) {
                settings.save();
            }
            tips.watch(&hud.location, *gear_open, skills_window.open, shop.open, hud.stats.get(&60).copied().unwrap_or(0));
            for url in tips.show(&ctx, palette, dt) {
                info_view.show_url(&url);
            }
            // (a new level's notice buttons; a click opens its window, as the menus' values do)
            if let Some(window) = notices.frame(&ctx, [skills_window.open, perks_window.open, research_window.open]) {
                cc_windows.push((window, true));
            }
            info_view.show(&ctx, palette);
            for command in info_view.take_commands() {
                if let Some(out) = chat_window.run(&command) {
                    requests.chat.push(out);
                }
            }
            wt = crate::prof::lap("ui-w-help-tips-info", wt);
            if perks_window.open {
                if let Some(asked) = perks_window.show(&ctx, &hud.perk_state, &hud.stats, palette) {
                    requests.train_perk = Some(asked);
                }
            }
            if programs_window.open {
                if let Some(action) = programs_window.show(&ctx, &hud.programs, palette) {
                    requests.action = Some(action);
                }
                for url in programs_window.infos.drain(..) {
                    info_view.show_url(&url);
                }
            }
            if friends_window.open {
                let (outs, acts) = {
                    let around = crate::friends::Around {
                        ignored: &|name| chat_window.is_ignored(name),
                        mail: mail.open,
                        chat_open: chat_window.open,
                        unread: &|name| chat_window.unread(name),
                        tell_open: &|name| chat_window.tell_open(name),
                        invited: &|name| chat_window.invited(name),
                        windows: chat_window.window_names(),
                    };
                    friends_window.show(&ctx, &hud.friends, &around, palette)
                };
                requests.chat.extend(outs);
                for act in acts {
                    match act {
                        // (FUN_100a7ca7: the character's tell window)
                        crate::friends::Act::Tell(name) => chat_window.ask_tell(&name),
                        crate::friends::Act::CloseTell(name) => chat_window.close_tell(&name),
                        crate::friends::Act::Invitation(name) => chat_window.ask_invitation(&name),
                        crate::friends::Act::WindowMenu(pane, at) => chat_window.window_menu(&ctx, pane, at),
                        crate::friends::Act::Ignore(name) => chat_window.toggle_ignore(&name),
                        crate::friends::Act::Mail(name) => mail.message.compose(&name, ""),
                        crate::friends::Act::ChatWindow(open) => chat_window.open = open,
                    }
                }
            }
            if ncu_window.open {
                if let Some(nano) = ncu_window.show(&ctx, &hud.nanos, &hud.stats, palette) {
                    requests.cancel_nano = Some(nano);
                }
                if let Some(url) = ncu_window.info_url.take() {
                    info_view.show_url(&url);
                }
                // (what a right click on a nano says: taken off, or a hostile one that stays)
                for line in ncu_window.lines.drain(..) {
                    chat_window.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, line.to_string()));
                }
            }
            // (the looks options, bits of the character's stat 673, which the server keeps and makes the look from:
            // a box turned in the option panel is sent, `visualflags`)
            match control_center.as_mut().filter(|_| !hud.stats.is_empty()) {
                Some(cc) => {
                    let stat = hud.stats.get(&crate::visualflags::STAT).map_or(crate::visualflags::DEFAULT, |v| *v as u32);
                    match visual_flags.step(&mut cc.store, stat, hud.stats.get(&410).is_some_and(|v| *v != 0)) {
                        Some(crate::visualflags::Ask::Send(value)) => crate::net::text_command(mao_net::n3::ROLE_PLAY, value),
                        Some(crate::visualflags::Ask::Refused) => {
                            let line = crate::feedback::plain("Feedback_CantDoThisWhileFighting");
                            if !line.is_empty() {
                                chat_window.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, line));
                            }
                        }
                        None => {}
                    }
                }
                None => visual_flags.forget(),
            }
            // (the equipment's lock, a value of the original's: the game loop asks it before a move,
            // `net::equipment_locked`)
            crate::net::LOCK_EQUIPMENT.store(control_center.as_ref().is_some_and(|cc| cc.store.get_bool("LockEquipment")), std::sync::atomic::Ordering::Relaxed);
            crate::rollup::set_fade(control_center.as_ref().and_then(|cc| cc.store.get("cc_rollup_controller_fade_level")).map_or(0.0, |v| v.as_float()));
            // A duel challenge (GUI.dll `GuiSystem_c::DuelChallengeReceived` 0x100308ca and its neighbour for one's own,
            // 0x10030aae): the "Duel Challenge" box with the game's text, Accept and Reject for one received (closing it
            // rejects: `DuelChallengeReceivedResult` 0x10030330), Cancel for one sent, which is a refusal too
            // (`DuelChallengeSentResult` 0x10030353). Gamecode's side of a challenge received (FUN_1005bd68): with the
            // `AutoRejectDuel` option on, a refusal sent by itself and nothing shown; else the box and the same text
            // as a chat line.
            if let (serial, Some((received, name))) = (hud.duel.0, &hud.duel.1)
                && *duel_done != serial
            {
                let text = |name: &str, own: &str| crate::gui::xml::ldb_named(10000, name, own);
                let words = if *received { crate::gui::xml::ldb_named(110, "Feedback_DuelChallenge", "%s wants a duel with you.") } else { crate::gui::xml::ldb_named(110, "Feedback_DuelChallengeSent", "You asked %s for a duel.") };
                let words = mao_formats::ldb::format(&words, &[mao_formats::ldb::Arg::Text(name)]);
                if *received && *duel_told != serial {
                    *duel_told = serial;
                    if control_center.as_ref().is_some_and(|cc| cc.store.get_bool("AutoRejectDuel")) {
                        *duel_done = serial;
                        chat_window.outs.push(crate::chatwindow::Out::Duel(0x102));
                    } else {
                        chat_window.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, words.clone()));
                    }
                }
                let (accept, reject, cancel) = (text("MsgBox_Accept", "Accept"), text("MsgBox_Reject", "Reject"), text("MsgBox_Cancel", "Cancel"));
                let buttons: Vec<&str> = if *received { vec![accept.as_str(), reject.as_str()] } else { vec![cancel.as_str()] };
                if *duel_done != serial
                    && let Some(answer) = crate::chrome::dialog(&ctx, palette, "DuelChallenge", "Duel Challenge", &words, &buttons)
                {
                    *duel_done = serial;
                    chat_window.outs.push(crate::chatwindow::Out::Duel(if *received && answer == Some(0) { 1 } else { 2 }));
                }
            }
            // (the target NCU windows, `ControlCenterModule_c::CreateTargetMenus`: each while its option is on, which
            // closing it turns off)
            wt = crate::prof::lap("ui-w-perks-ncu", wt);
            for (k, window) in target_ncu.iter_mut().enumerate() {
                let option = if window.fight { "ShowFightTargetNCU" } else { "ShowNanoTargetNCU" };
                if !control_center.as_ref().is_some_and(|cc| cc.store.get_bool("cc_section1") && cc.store.get_bool(option)) {
                    continue;
                }
                if !window.show(&ctx, hud.target_nanos[k].as_deref(), palette)
                    && let Some(cc) = control_center.as_mut()
                {
                    cc.store.set_user(option, crate::gui::variant::Variant::Bool(false));
                }
                if let Some(url) = window.info_url.take() {
                    info_view.show_url(&url);
                }
            }
            wt = crate::prof::lap("ui-w-target-ncu", wt);
            if skills_window.open {
                skills_window.show(&ctx, &hud.character_name, &hud.stats, &hud.stat_parts, palette);
            }
            wt = crate::prof::lap("ui-w-skills", wt);
            team_window.show(&ctx, palette);
            pet_window.show_buttons = settings.pet_buttons;
            crate::pets::set_remembering(settings.remember_pet_names);
            if pet_window.show(&ctx, &crate::pets::get(), palette, &mut settings.fixed_pet_buttons, &mut settings.remember_pet_names) {
                settings.pet_buttons = pet_window.show_buttons;
                requests.save = true;
            }
            if let Some(url) = pet_window.info_url.take() {
                info_view.show_url(&url);
            }
            wt = crate::prof::lap("ui-w-team-pets", wt);
            faction_window.show(&ctx, &hud.stats, palette);
            for url in extras.show(&ctx, palette) {
                info_view.show_url(&url);
            }
            // (the view over all bags, a click on a heading: the inventory's window, or a bag's: one whose list the client has is
            // shown, another is used as a right click on it uses it, which opens it)
            for deed in extras.allbags.asked.drain(..) {
                match deed {
                    crate::allbags::Deed::Inventory => *gear_open = true,
                    crate::allbags::Deed::Open(place) => {
                        let bag = hud.gear.iter().find(|g| g.slot == place && g.bag).map(|g| g.container);
                        match bag.filter(|c| hud.bags.iter().any(|b| b.identity == *c)).and_then(|c| bag_windows.get_mut(&c)) {
                            Some(window) => window.open = true,
                            None if bag.is_some() => requests.item_uses.push(place),
                            None => {}
                        }
                    }
                    crate::allbags::Deed::Info(_) => {}
                }
            }
            if extras.implants.open {
                let worn: Vec<(u32, Vec<(u32, i64)>)> = hud.gear.iter().filter(|g| (0x21..=0x2d).contains(&g.slot)).map(|g| (g.slot, g.effects.clone())).collect();
                extras.implants.show(&ctx, palette, &hud.stats, &worn);
            }
            if extras.healer.open {
                let stat = |k: u32| hud.stats.get(&k).copied().unwrap_or(0);
                let bars = ((stat(27), stat(1)), (stat(214), stat(221)));
                for deed in extras.healer.show(&ctx, palette, &hud.programs, hud.selected, &hud.character_name, bars) {
                    match deed {
                        crate::healer::Deed::Select(who) => crate::team::send(crate::team::Command::Select(who)),
                        // (the member is made the target first, as a click in the team window does, and the nano is
                        // cast at it as the nano programs window casts: the connection takes the selection first)
                        crate::healer::Deed::Cast { target, nano } => {
                            if hud.selected != Some(target) {
                                crate::team::send(crate::team::Command::Select(target));
                            }
                            requests.cast_id = Some(nano);
                        }
                    }
                }
            }
            // (the warning before a long nano program on the character ends, `buffwatch.rs`: a line on the notification
            // strip and here in the chat)
            for line in crate::buffwatch::frame(&hud.nanos, settings.buff_warning.then_some(settings.buff_warning_seconds)) {
                chat_window.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, line));
            }
            raid_window.lock_bars = control_center.as_ref().and_then(|cc| cc.store.get("LockRaidBars")).is_some_and(|v| v.as_bool());
            raid_window.show(&ctx, palette);
            lft_window.show(&ctx, palette);
            // ("Send tell": the chosen character's tell window)
            if let Some(name) = lft_window.tell.take() {
                chat_window.ask_tell(&name);
            }
            for url in knowledge_window.show(&ctx, gear, &hud.gear, palette) {
                info_view.show_url(&url);
            }
            wt = crate::prof::lap("ui-w-faction-extras", wt);
            if actions.open {
                actions.show(&ctx, gear, &hud.perk_actions, hud.specials.as_deref(), palette);
                if let Some(a) = actions.clicked.take() {
                    requests.action = Some(a);
                }
                for url in actions.infos.drain(..) {
                    info_view.show_url(&url);
                }
            }
            if *whompah_open {
                whompah_window(&ctx, whompah_open, hud, palette, &mut requests);
            }
            if mission.open {
                let command = mission.show(&ctx, gear, palette);
                if command.what != 0 {
                    requests.mission = Some(command);
                }
                if let Some(url) = mission.info_url.take() {
                    info_view.show_url(&url);
                }
            }
            // (a selected offer's place goes to the map and the compass, and away again with the selection or the window)
            match mission.mark() {
                Some(crate::mission::Mark::Upload { id, playfield, place }) => {
                    (requests.waypoint, requests.waypoint_of) = (Some((playfield, place)), Some(id));
                    requests.lines.extend(crate::missionlog::upload_lines(playfield, hud.playfield));
                }
                Some(crate::mission::Mark::Remove { id }) => {
                    // (one uploaded this very frame and not yet with the viewer goes here)
                    if requests.waypoint.is_some() && crate::missionlog::waypoint_goes(requests.waypoint_of, id) {
                        (requests.waypoint, requests.waypoint_of) = (None, None);
                    }
                    requests.waypoint_gone = Some(id);
                }
                None => {}
            }
            crate::shop::set_trading(shop.open);
            if shop.open {
                if let Some(command) = shop.show(&ctx, gear, &hud.gear, palette) {
                    requests.shop = Some(command);
                }
                if let Some(url) = shop.info_url.take() {
                    info_view.show_url(&url);
                }
            }
            // (the compass's yellow indicator: the waypoint's bearing when it is in this playfield)
            let waypoint = requests.waypoint.or(hud.waypoint);
            if let Ok(mut b) = crate::vitals::WAYPOINT_BEARING.lock() {
                *b = match (waypoint, hud.position) {
                    (Some((pf, w)), Some(p)) if pf == hud.playfield => Some((w[0] - p[0]).atan2(w[2] - p[2])),
                    _ => None,
                };
            }
            // (the journal, then this client's own mission tracker: what either did)
            for shown in [mission_log.show(&ctx, palette, hud.playfield), mission_log.tracker(&ctx, palette, hud.playfield)] {
                requests.mission_log.extend(shown.commands);
                if shown.waypoint.is_some() {
                    (requests.waypoint, requests.waypoint_of) = (shown.waypoint, shown.waypoint_of);
                }
                requests.lines.extend(shown.lines);
                if let Some(url) = shown.info {
                    info_view.show_url(&url);
                }
            }
            // (this client's own: the mission terminal the item of the mission whose waypoint is up goes back to, a
            // blue indicator on the compass when it is in this playfield and a blue dot on the maps)
            let terminal = mission_log.terminal_of(requests.waypoint_of.or(hud.waypoint_of).filter(|_| requests.waypoint.or(hud.waypoint).is_some()));
            crate::missionlog::set_terminal_mark(terminal);
            if let Ok(mut b) = crate::vitals::TERMINAL_BEARING.lock() {
                *b = match (terminal, hud.position) {
                    (Some((pf, t)), Some(p)) if pf == hud.playfield => Some((t[0] - p[0]).atan2(t[2] - p[2])),
                    _ => None,
                };
            }
            crate::automap::set_terminal_here(terminal.filter(|t| t.0 == hud.playfield).map(|t| [t.1[0], t.1[2]]));
            wt = crate::prof::lap("ui-w-actions-mission-shop", wt);
            planet.show(&ctx, palette, hud.playfield, crate::planetmaps::expansion_playfield(hud.playfield), hud.position, hud.heading, requests.waypoint.or(hud.waypoint));
            if npc_chat.open {
                // (the credits the trade bar's V gives at most: stat 61, FUN_10057cc6)
                npc_chat.credits = hud.stats.get(&61).copied().unwrap_or(0);
                requests.npc_chat.extend(npc_chat.show(&ctx, palette, &hud.gear, gear));
                if let Some(url) = npc_chat.info_url.take() {
                    info_view.show_url(&url);
                }
            }
            if mail.open || mail.message.open {
                if let Some(command) = mail.show(&ctx, gear, &hud.gear, palette) {
                    requests.mail = Some(command);
                }
                // (what the game says of a mail goes to the chat window, as its feedback lines do)
                for line in mail.said.drain(..) {
                    chat_window.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, line));
                }
            }
            if teleport_window.open {
                requests.teleport = teleport_window.show(&ctx, palette);
            }
            laser_window.show(&ctx, palette);
            battle_window.show(&ctx, palette, hud.position);
            if let Some(build) = automap.tower_menu.take() {
                tower_window.toggle(build);
            }
            {
                let out = tower_window.show(&ctx, palette, &hud.gear, hud.position, crate::actions::skill_lock_left(crate::towerbuild::LOCK).map(|l| l.0), &mut |icon| gear.texture(&ctx, icon));
                for line in out.lines {
                    chat_window.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, line));
                }
                for command in out.commands {
                    if let Some(line) = chat_window.run(&command) {
                        requests.chat.push(line);
                    }
                }
                requests.item_uses.extend(out.use_item);
            }
            if signup_window.open {
                let (lines, ask) = signup_window.show(&ctx, palette, &hud.stats);
                for line in lines {
                    chat_window.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, line));
                }
                requests.signup = ask;
            }
            if city_terminal.session.is_some() {
                requests.city = city_terminal.show(&ctx, palette, automap.ground_texture(), hud.stats.get(&33).copied());
            }
            // (the items that wait on its map are locked in the inventory; none when the window is gone)
            crate::gear::set_city_locks(city_terminal.map.locked());
            let inspect = gear.show_inspect(&ctx, &hud.inspected, &hud.stats, palette);
            for url in inspect.infos {
                info_view.show_url(&url);
            }
            // (an inspected item's link for the chat's line: its menu's "Create Reference")
            for link in inspect.references {
                chat_window.add_text(&link);
            }
            wt = crate::prof::lap("ui-w-planet-npc-mail", wt);
            if *gear_open || gear.wear_open() {
                let events = gear.show(&ctx, gear_open, &hud.gear, &hud.stats, palette);
                if crate::gear::traced() && !(events.uses.is_empty() && events.combines.is_empty() && events.infos.is_empty() && events.moves.is_empty()) {
                    eprintln!("items: uses {:?}, used on {:?}, moves {:?}, infos {:?}", events.uses, events.combines, events.moves, events.infos);
                }
                if crate::gear::traced() && !(events.joins.is_empty() && events.splits.is_empty() && events.feedback.is_empty()) {
                    eprintln!("items: joins {:?}, splits {:?}, told {:?}", events.joins, events.splits, events.feedback);
                }
                requests.item_moves.extend(events.moves);
                // (stacks joined and split, and what the game says of one it does not make)
                requests.item_joins.extend(events.joins);
                requests.item_splits.extend(events.splits);
                requests.feedback.extend(events.feedback);
                for line in events.told {
                    chat_window.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, line));
                }
                // (a bag's use opens its window; the use of a bag whose window is up closes that window instead, and
                // of one whose window was closed here shows it again: nothing is sent for either, the client knows
                // what is in a bag it has opened. Worn or carried alike. Where the original closes a backpack on its
                // second use was not found: its `InventoryGUIModule_c::CloseContainer` is called when a bag is taken up)
                // (a bag taken up is closed: the original's pick-up handler, FUN_100cc6e8, calls `CloseContainer`)
                if let Some(place) = crate::gear::held()
                    && let Some(bag) = hud.gear.iter().find(|g| g.slot == place && g.bag).map(|g| g.container)
                    && let Some(window) = bag_windows.get_mut(&bag)
                {
                    window.open = false;
                }
                for place in events.uses {
                    let bag = hud.gear.iter().find(|g| g.slot == place && g.bag).map(|g| g.container).filter(|c| hud.bags.iter().any(|b| b.identity == *c));
                    match bag.and_then(|c| bag_windows.get_mut(&c)) {
                        Some(window) => {
                            window.open = !window.open;
                            if crate::gear::traced() {
                                eprintln!("items: the bag at place {place}: its window {}", if window.open { "shown again" } else { "closed" });
                            }
                        }
                        // (an item that goes into the tower build menu is not used: the interface's `N3Msg_UseItem`
                        // opens the menu with it, `towerbuild.rs`)
                        None => {
                            let item = hud.gear.iter().find(|g| g.slot == place);
                            let tower = item.and_then(|i| crate::net::item_template_stat(i.item_id, 388));
                            match item.filter(|i| crate::towerbuild::kind_of(i, tower).is_some()) {
                                Some(item) => {
                                    let line = tower_window.insert(item, tower, crate::actions::skill_lock_left(crate::towerbuild::LOCK).map(|l| l.0));
                                    tower_window.pending.extend(line);
                                }
                                None => requests.item_uses.push(place),
                            }
                        }
                    }
                }
                requests.item_deletes.extend(events.deletes);
                requests.item_combines.extend(events.combines);
                requests.item_use_ons.extend(events.use_ons.iter().map(|&(from, onto)| (mao_net::inventory::place_identity(from), mao_net::inventory::place_identity(onto))));
                for url in events.infos {
                    info_view.show_url(&url);
                }
                // (an item's link for the chat's line: the menu's "Create Reference")
                for link in events.references {
                    chat_window.add_text(&link);
                }
                // (not into a shop that only sells: `shop.rs`, the buy-only shops)
                if shop.open
                    && !(shop.buy_only && shop.partner.is_none())
                    && let Some(&slot) = events.trade_adds.last()
                {
                    requests.shop = Some(crate::shop::ShopCommand::Sell(slot));
                }
            }
            // (an item let go over the ground: the box that asks, and what its answer does)
            match crate::dropitem::take_command() {
                Some(crate::dropitem::Command::Drop { item, position }) => requests.item_drop = Some((item, position)),
                Some(crate::dropitem::Command::Refused(name)) => requests.feedback.push(name),
                Some(crate::dropitem::Command::Delete(item)) => match (item.place, item.identity) {
                    (Some(place), _) => requests.item_deletes.push(place),
                    (None, (0x6b, id)) => requests.loot_take = Some(crate::loot::Take::Delete { handle: id >> 16, place: id & 0xffff, low: item.low, high: item.high }),
                    _ => {}
                },
                None => {}
            }
            wt = crate::prof::lap("ui-w-gear", wt);
            browser.show(&ctx, palette);
            if market_send.open {
                let cash = hud.stats.get(&61).copied().unwrap_or(0);
                let (deposit, feedback) = market_send.show(&ctx, gear, &hud.gear, cash, palette);
                requests.market_send = deposit;
                if let Some(name) = feedback {
                    requests.feedback.push(name);
                }
            }
            research_window.show(&ctx, &hud.perk_state, &hud.stats, palette);
            for line in vehicles_window.show(&ctx, &hud.perk_state, &hud.stats, palette) {
                chat_window.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, line));
            }
            if let Some(url) = tradeskill_window.show(&ctx, gear, &hud.gear, &hud.stats, palette) {
                info_view.show_url(&url);
            }
            wt = crate::prof::lap("ui-w-browser-research", wt);
            if *options_open {
                options_window(&ctx, options_open, rebinding, settings, &mut requests, palette, themes);
                if !*options_open {
                    *rebinding = None;
                }
            }
            // (a window's tab carried and put down, `docks.rs`, once every window has drawn its tabs)
            wt = crate::prof::lap("ui-w-options", wt);
            // (the rollup column over every window, `rollup::raise`)
            crate::rollup::raise(&ctx);
            crate::docks::end_frame(&ctx, palette);
            crate::prof::lap("ui-w-docks", wt);
            // (the interface hidden: everything the windows painted is let go, and the hint is all there is)
            if hidden {
                ctx.graphics_mut(|layers| *layers = Default::default());
                if let Some((text, alpha)) = &hint {
                    paint_hidden_hint(&ctx, text, *alpha);
                }
            }
            closure_end = std::time::Instant::now();
        });
        crate::prof::add("ui-w-egui-end", closure_end.elapsed());
        crate::chrome::end_frame();
        // (an inventory item let go over the world, not over a window, is used on what is there: by either button,
        // `gear::letting_go_on_world`)
        let on_world = crate::gear::letting_go_on_world(&self.ctx) && !self.ctx.is_pointer_over_egui();
        if let Some(dragged) = crate::gear::held()
            && on_world
            && let Some(at) = self.ctx.input(|i| i.pointer.interact_pos())
        {
            let k = self.ctx.pixels_per_point();
            let identity = mao_net::inventory::place_identity(dragged);
            requests.use_on = Some((identity, (at.x * k, at.y * k)));
            if let Some(i) = hud.gear.iter().find(|i| i.slot == dragged) {
                crate::dropitem::let_go(crate::dropitem::Held { identity, place: Some(dragged), name: i.name.clone(), low: i.item_id, high: i.high_id, flags: i.flags, can: i.can });
            }
        }
        // (the hand is empty once the item is let go, wherever; Escape puts it back, and so does the inventory
        // window going, which is where the item in hand is drawn. A split in hand the same: it is used on nothing in
        // the world (`letting_go` is not true of it), and let go anywhere but on an empty cell it is given up)
        if on_world || crate::gear::hand_opening(&self.ctx) || self.ctx.input(|i| i.key_pressed(egui::Key::Escape)) || !(self.window_open("inventory") || self.window_open("wear")) {
            crate::gear::put_down();
        }
        crate::gear::end_frame();
        for (w, on) in cc_windows {
            self.set_window(w, on);
        }
        if let Some(deed) = search_deed {
            self.search_do(deed, settings, &mut requests);
        }
        if let Some(n) = menu_click.and_then(|n| ["target_self", "target_next", "camera_1st", "camera_3rd", "camera_lock", "camera_rubber", "camera_trail"].iter().position(|t| *t == n)) {
            requests.target = Some(n as u8);
        } else if menu_click == Some("options") {
            self.toggle_options();
        } else if let Some(name) = menu_click {
            let now = self.window_open(name);
            self.set_window(name, !now);
        }
        let cursor = output.platform_output.cursor_icon;
        self.state.handle_platform_output(window, output.platform_output);
        let tessellate_started = crate::prof::lap("ui-layout", layout_started);
        let jobs = self.ctx.tessellate(output.shapes, output.pixels_per_point);
        crate::prof::lap("ui-tessellate", tessellate_started);
        (Frame { cursor, jobs, textures: output.textures_delta, pixels_per_point: output.pixels_per_point }, requests)
    }

    /// Lays out a custom interface (the launcher's form) for one frame: `build` draws into the context.
    pub fn run_custom(&mut self, window: &Window, build: &mut dyn FnMut(&egui::Context)) -> Frame {
        let raw = self.state.take_egui_input(window);
        crate::gui::host::begin_frame();
        let output = self.ctx.run_ui(raw, |ui| {
            let ctx = ui.ctx().clone();
            build(&ctx);
        });
        let cursor = output.platform_output.cursor_icon;
        self.state.handle_platform_output(window, output.platform_output);
        let jobs = self.ctx.tessellate(output.shapes, output.pixels_per_point);
        Frame { cursor, jobs, textures: output.textures_delta, pixels_per_point: output.pixels_per_point }
    }

    /// Paints a frame over what is already in `target`.
    pub fn paint(&mut self, gpu: &Gpu, target: &wgpu::TextureView, size: (u32, u32), frame: Frame) {
        self.paint_over(gpu, target, size, frame, wgpu::LoadOp::Load);
    }

    /// Paints the interface over what `target` holds, or (`LoadOp::Clear`) as all the frame there is: the launcher's
    /// window, whose frame is then one pass and one submission.
    pub fn paint_over(&mut self, gpu: &Gpu, target: &wgpu::TextureView, size: (u32, u32), frame: Frame, load: wgpu::LoadOp<wgpu::Color>) {
        let screen = egui_wgpu::ScreenDescriptor { size_in_pixels: [size.0, size.1], pixels_per_point: frame.pixels_per_point };
        for (id, deltas) in &frame.textures.set {
            for delta in deltas {
                self.renderer.update_texture(&gpu.device, &gpu.queue, *id, delta);
            }
        }
        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let extra = self.renderer.update_buffers(&gpu.device, &gpu.queue, &mut encoder, &frame.jobs, &screen);
        {
            let mut pass = encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("interface"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: target, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load, store: wgpu::StoreOp::Store } })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                })
                .forget_lifetime();
            self.renderer.render(&mut pass, &frame.jobs, &screen);
        }
        gpu.queue.submit(extra.into_iter().chain(Some(encoder.finish())));
        for id in &frame.textures.free {
            self.renderer.free_texture(id);
        }
        // (epaint checks at drop that the deltas were handled; they were, above)
        let mut frame = frame;
        frame.textures.clear();
    }
}

/// Paints the interface over `target` with no window behind it (a headless
/// preview): the heads-up display, and the options window when asked.
pub fn paint_headless(gpu: &Gpu, target: &wgpu::TextureView, format: wgpu::TextureFormat, size: (u32, u32), settings: &mut Settings, hud: &Hud, project: &dyn Fn(Vec3) -> Option<[f32; 2]>, options: bool) {
    let ctx = egui::Context::default();
    let mut palette = theme::load(&settings.theme, &settings.aou_mod);
    let themes = theme::available(&settings.aou_mod);
    // (MAO_THEME_SWITCH=<theme>[@frame]: the theme switched to at that frame (8 when not given) the way the options' Theme box
    // switches it in the game, for a picture of the interface after a switch)
    let theme_switch: Option<(String, usize)> = std::env::var("MAO_THEME_SWITCH").ok().map(|v| match v.split_once('@') {
        Some((name, at)) => (name.to_string(), at.trim().parse().unwrap_or(8)),
        None => (v, 8),
    });
    theme(&ctx, &palette);
    crate::skin::configure(&ctx, crate::skin::dirs(&settings.gui_dir, &settings.theme, &settings.aou_mod));
    crate::font::set_enabled(settings.original_font);
    let mut renderer = egui_wgpu::Renderer::new(&gpu.device, format, egui_wgpu::RendererOptions::default());
    // (MAO_UI_SCALE=<factor>: the interface at that size, as the options' Interface size sets it, `Ui::run`'s zoom factor;
    // 1 without it, whatever the settings say, so the pictures do not depend on the player's setting. MAO_CLICK and
    // MAO_DRAG stay in pixels.)
    let scale = std::env::var("MAO_UI_SCALE").ok().and_then(|s| s.trim().parse::<f32>().ok()).filter(|s| (0.25..=4.0).contains(s)).unwrap_or(1.0);
    let screen = egui_wgpu::ScreenDescriptor { size_in_pixels: [size.0, size.1], pixels_per_point: scale };
    let (mut open, mut rebinding, mut requests) = (options, None, Requests::default());
    let (mut gear_open, mut gear) = (hud.gear_open, crate::gear::GearWindow::default());
    // (the previews show the wear window beside the inventory)
    gear.set_wear_open(gear_open);
    if let Ok(tab) = std::env::var("MAO_GEAR_TAB") {
        gear.select_tab(&tab);
    }
    // (MAO_CITY_LOCKS=<place>,…: inventory places locked as the city controller's map locks them, for a picture)
    if let Ok(places) = std::env::var("MAO_CITY_LOCKS") {
        crate::gear::set_city_locks(places.split(',').filter_map(|p| p.trim().parse().ok()).collect());
    }
    let mut hotbars = hud.preview_hotbars.clone();
    let mut preview_mission = hud.mission_preview.lock().ok().and_then(|mut m| m.take());
    let mut preview_mail = hud.mail_preview.lock().ok().and_then(|mut m| m.take());
    // (MAO_UI_PREVIEW=teleport: the teleport target window with two made-up rows)
    let mut preview_teleport = (std::env::var("MAO_UI_PREVIEW").as_deref() == Ok("teleport")).then(crate::teleport::TeleportWindow::sample);
    // (MAO_UI_PREVIEW=laser: the laser target window with two made-up tags; =battlestation: the battlestation's view
    // with three made-up points and a score; =towerbuild: the tower build menu with the first backpack item as a
    // tower, MAO_TOWER_FLAGS=<hex>: the checklist's answer)
    let mut preview_laser = (std::env::var("MAO_UI_PREVIEW").as_deref() == Ok("laser")).then(crate::laser::LaserWindow::sample);
    // (MAO_UI_PREVIEW=lft: the looking-for-team window with three made-up characters found)
    let mut preview_lft = (std::env::var("MAO_UI_PREVIEW").as_deref() == Ok("lft")).then(crate::lft::LftWindow::sample);
    // (MAO_UI_PREVIEW=raid: the raid window with a made-up raid of three teams, and three raid bars)
    let mut preview_raid = (std::env::var("MAO_UI_PREVIEW").as_deref() == Ok("raid")).then(crate::raid::RaidWindow::sample);
    let mut preview_battle = (std::env::var("MAO_UI_PREVIEW").as_deref() == Ok("battlestation")).then(crate::battlestation::BattleWindow::sample);
    let mut preview_tower: Option<crate::towerbuild::TowerWindow> = None;
    let preview_tower_wanted = std::env::var("MAO_UI_PREVIEW").as_deref() == Ok("towerbuild");
    // (MAO_UI_PREVIEW=vehicles: the vehicles window)
    let mut preview_vehicles = (std::env::var("MAO_UI_PREVIEW").as_deref() == Ok("vehicles")).then(|| {
        let mut w = crate::vehicles::VehiclesWindow::default();
        w.open = true;
        w
    });
    // (MAO_UI_PREVIEW=signup: the battlestation's signup terminal; MAO_SIGNUP_PLACE=<n>: the server's word on the place)
    let mut preview_signup = (std::env::var("MAO_UI_PREVIEW").as_deref() == Ok("signup")).then(|| {
        let mut w = crate::signup::SignupWindow::default();
        w.open = true;
        if let Some(place) = std::env::var("MAO_SIGNUP_PLACE").ok().and_then(|p| p.parse().ok()) {
            w.set_place(place);
        }
        w
    });
    // (MAO_UI_PREVIEW=cityterminal: the city controller's window on a made-up session; MAO_CITY_TAB picks its tab)
    let mut preview_city = (std::env::var("MAO_UI_PREVIEW").as_deref() == Ok("cityterminal")).then(crate::cityterminal::CityTerminalWindow::sample);
    let mut preview_shop = hud.shop_preview.lock().ok().and_then(|mut m| m.take());
    let mut preview_npc_chat = hud.npc_chat_preview.lock().ok().and_then(|mut m| m.take());
    let mut preview_mission_log = hud.mission_log_preview.lock().ok().and_then(|mut m| m.take());
    let mut preview_planet = hud.planet_preview.lock().ok().and_then(|mut m| m.take());
    let mut preview_actions = hud.actions_preview.lock().ok().and_then(|mut m| m.take());
    let mut preview_map = hud.map_preview.lock().ok().and_then(|mut m| m.take());
    let mut preview_stats = hud.stats_preview.lock().ok().and_then(|mut m| m.take());
    let mut preview_skills = hud.skills_preview.lock().ok().and_then(|mut m| m.take());
    let mut preview_extras = hud.extras_preview.lock().ok().and_then(|mut m| m.take());
    let mut preview_ncu = hud.ncu_preview.lock().ok().and_then(|mut m| m.take());
    let mut preview_chat = hud.chat_preview.lock().ok().and_then(|mut m| m.take());
    let mut preview_friends = hud.friends_preview.lock().ok().and_then(|mut m| m.take());
    let mut preview_programs = hud.programs_preview.lock().ok().and_then(|mut m| m.take());
    let mut preview_perks = hud.perks_preview.lock().ok().and_then(|mut m| m.take());
    let mut preview_loot = hud.loot_preview.lock().ok().and_then(|mut m| m.take());
    // MAO_UI_PREVIEW=view MAO_VIEW=<file in the skin's Views>: that file's window, made by the GUI.dll view system (`gui/`).
    let mut preview_view: Option<crate::gui::window::XmlWindow> = None;
    let mut preview_cc: Option<crate::gui::controlcenter::ControlCenter> = None;
    // MAO_UI_PREVIEW=optionpanel: the skin's option panel (MAO_OPTION_PAGE=<n> picks a page).
    let mut preview_panel = crate::gui::options::OptionPanel::default();
    preview_panel.open = std::env::var("MAO_UI_PREVIEW").as_deref() == Ok("optionpanel");
    // (MAO_UI_PREVIEW=marketsend: "Deposit to Market", the first two backpack items in it)
    // (MAO_UI_PREVIEW=team: the team window on a sample team)
    let mut preview_team = (std::env::var("MAO_UI_PREVIEW").as_deref() == Ok("team")).then(|| { let mut w = crate::team::TeamWindow::default(); w.open = true; w });
    // (MAO_UI_PREVIEW=pets: the pet window on the 2026-10-31 capture's two pets, one selected, and a healer away)
    let mut preview_pets = (std::env::var("MAO_UI_PREVIEW").as_deref() == Ok("pets")).then(|| { let mut w = crate::pets::PetWindow::default(); w.open = true; w });
    let pet_sample = [
        crate::pets::Pet { id: (0xc350, 0x7b1e6d64), name: "Ravening M-60".into(), health: (17402, 23203), in_play: true, selected: true, family: Some(0x5f), pet_type: Some(12), flash: -1, nano: Some((2100, 3000)) },
        crate::pets::Pet { id: (0xc350, 0x7b1e6d65), name: "Widowmaker Battle Drone".into(), health: (69609, 69609), in_play: true, selected: false, family: Some(0x5f), pet_type: Some(10), flash: -1, nano: None },
        crate::pets::Pet { id: (0xc350, 0x7b1e6d66), name: "Healing pet".into(), health: (0, 0), in_play: false, selected: false, family: Some(0x60), pet_type: Some(15), flash: -1, nano: Some((500, 900)) },
    ];
    // (MAO_UI_PREVIEW=popup: a menu with every kind of entry, its sub-menus open (MAO_POPUP_AT=x,y for its place))
    let mut preview_popup = (std::env::var("MAO_UI_PREVIEW").as_deref() == Ok("popup")).then(|| {
        use crate::gui::popup::Entry;
        let at = std::env::var("MAO_POPUP_AT").ok().and_then(|v| { let (x, y) = v.split_once(',')?; Some(egui::pos2(x.trim().parse().ok()?, y.trim().parse().ok()?)) }).unwrap_or(egui::pos2(300.0, 200.0));
        let teams = vec![Entry::text("Free for all", true), Entry::text("Random looter", true), Entry::submenu("Team 1", true, vec![Entry::text("Somebody", true), Entry::text("Somebody away", false)]), Entry::submenu("Team 2", true, vec![Entry::text("Another", true)])];
        let look = vec![Entry::marked("Normal", true, false), Entry::marked("Borderless", true, true), Entry::separator(), Entry::slider(0.0, 1.0, 0.3), Entry::slider(0.0, 1.0, 0.8)];
        let entries = vec![Entry::text("Look at Item", true), Entry::text("Create Reference", true), Entry::text("Delete Item", false), Entry::separator(), Entry::marked("List Mode", true, true), Entry::marked("Show Hidden", true, false), Entry::separator(), Entry::submenu("Visual", true, look), Entry::submenu("Looter", true, teams)];
        let mut menu = crate::gui::popup::PopupMenu::new(entries, at, Some(8), 0);
        let path: Vec<usize> = std::env::var("MAO_POPUP_PATH").ok().map_or(vec![8, 2], |v| v.split('/').filter_map(|k| k.parse().ok()).collect());
        menu.open_path(&path, 0);
        menu
    });
    // (MAO_UI_PREVIEW=tip: the tip window on the tips triggered)
    let mut preview_tips = (std::env::var("MAO_UI_PREVIEW").as_deref() == Ok("tip")).then(crate::tips::Tips::default);
    // (MAO_UI_PREVIEW=factions: the faction window on sample standings)
    let mut preview_factions = (std::env::var("MAO_UI_PREVIEW").as_deref() == Ok("factions")).then(|| { let mut w = crate::factions::FactionWindow::default(); w.open = true; w });
    let faction_sample: std::collections::BTreeMap<u32, i64> = [(566, 1200), (567, 40000), (568, -12000), (569, -45000), (570, 0), (571, 7500), (572, -300)].into_iter().collect();
    // (MAO_UI_PREVIEW=infopage MAO_INFO_URL=<url>: the info view on that page, a `text://` one for a text;
    // MAO_INFO_URL=org: a made-up organization's page as `/org info` is answered)
    let mut preview_info = (std::env::var("MAO_UI_PREVIEW").as_deref() == Ok("infopage")).then(|| {
        let mut view = crate::gui::infoview::InfoView::default();
        let url = match std::env::var("MAO_INFO_URL").unwrap_or_default().as_str() {
            "org" => {
                let area = |name: &str, level, kind| mao_net::n3::OrgArea { playfield: 0, name: name.to_string(), level, kind };
                let sample = mao_net::n3::OrgInfo { organization: (0xdeaa, 1), name: "The Testers".into(), description: "A made-up organization for a picture.".into(), objective: "To be looked at.".into(), history: "Founded for this preview.".into(), governing_form: "Republic".into(), leader: "Somebody".into(), rank: "Member".into(), areas: vec![area("Site 4", 120, 4), area("Site 9", 60, 2)] };
                format!("text://{}", crate::net::org_info_page(&sample))
            }
            other => other.to_string(),
        };
        view.show_url(&url);
        view
    });
    // (MAO_UI_PREVIEW=inspect: the inspect window)
    let mut preview_inspect = (std::env::var("MAO_UI_PREVIEW").as_deref() == Ok("inspect")).then(crate::gear::GearWindow::default);
    // (MAO_UI_PREVIEW=tradeskill: the tradeskill window after the 2026-10-30 capture's combine)
    // (MAO_UI_PREVIEW=research: the research window on the data main.rs sets for it; MAO_RESEARCH_TAB picks the tab)
    let mut preview_research = (std::env::var("MAO_UI_PREVIEW").as_deref() == Ok("research")).then(|| { let mut w = crate::research::ResearchWindow::default(); w.open = true; w.select_tab(std::env::var("MAO_RESEARCH_TAB").ok().and_then(|t| t.parse().ok()).unwrap_or(0)); w });
    let mut preview_tradeskill = (std::env::var("MAO_UI_PREVIEW").as_deref() == Ok("tradeskill")).then(crate::tradeskill::preview);
    let mut preview_deposit = crate::marketsend::MarketSendWindow::default();
    if std::env::var("MAO_UI_PREVIEW").as_deref() == Ok("marketsend") {
        preview_deposit.show_window();
        for (place, item) in preview_deposit.slots.iter_mut().zip(hud.gear.iter().filter(|i| i.slot >= 64)) {
            *place = Some(item.slot);
        }
    }
    if let Some(n) = std::env::var("MAO_OPTION_PAGE").ok().and_then(|v| v.parse().ok()) {
        preview_panel.select(n);
    }
    // (`MAO_OPTION_TAB=<n>`: the option window's tab, for a picture)
    if let Some(n) = std::env::var("MAO_OPTION_TAB").ok().and_then(|v| v.parse().ok()) {
        preview_panel.select_tab(n);
    }
    let mut last = None;
    // Several frames: the first lays out and uploads the fonts, and the windows
    // fade in over the next ones; the last is what is drawn.
    // (MAO_CLICK's clicks take five frames each)
    let clicks = std::env::var("MAO_CLICK").map_or(0, |v| v.split(';').count());
    // (MAO_DRAG=x1,y1,x2,y2 drags from the one point to the other after the clicks: pressed, moved over four frames,
    // released)
    let drag: Option<[f32; 4]> = std::env::var("MAO_DRAG").ok().and_then(|v| v.split(',').map(|n| n.trim().parse().ok()).collect::<Option<Vec<f32>>>()).and_then(|v| v.try_into().ok());
    let drag_start = 4 + 5 * clicks;
    for frame in 0..(12usize).max(4 + 5 * clicks + 4).max(if drag.is_some() { drag_start + 10 } else { 0 }).max(theme_switch.as_ref().map_or(0, |(_, at)| at + 12)) {
        // MAO_HOVER=x,y puts the pointer there (pixels) so a tooltip shows in the picture.
        let mut events: Vec<egui::Event> = std::env::var("MAO_HOVER").ok().and_then(|v| { let (x, y) = v.split_once(',')?; Some(egui::Event::PointerMoved(egui::pos2(x.trim().parse::<f32>().ok()? / scale, y.trim().parse::<f32>().ok()? / scale))) }).into_iter().collect();
        // (MAO_CLICK_KEYS=shift|ctrl: the key held through MAO_CLICK's clicks, for a picture of what Shift+click opens)
        let held_keys = match std::env::var("MAO_CLICK_KEYS").as_deref() {
            Ok("shift") => egui::Modifiers::SHIFT,
            Ok("ctrl") => egui::Modifiers::CTRL,
            _ => egui::Modifiers::NONE,
        };
        if frame == 0 && held_keys != egui::Modifiers::NONE {
            events.push(egui::Event::ModifiersChanged(held_keys));
        }
        // MAO_CLICK=x,y[;x,y...] clicks there (pixels), one click every fifth frame from the fourth (frames between for what
        // it opened to appear and take the mouse), to open menus for a picture.
        if let Ok(v) = std::env::var("MAO_CLICK") {
            let clicks: Vec<egui::Pos2> = v.split(';').filter_map(|c| { let (x, y) = c.split_once(',')?; Some(egui::pos2(x.trim().parse().ok()?, y.trim().parse().ok()?)) }).collect();
            if frame >= 4 && (frame - 4) % 5 < 2 {
                if let Some(&pos) = clicks.get((frame - 4) / 5) {
                    let pos = egui::pos2(pos.x / scale, pos.y / scale);
                    let pressed = (frame - 4) % 5 == 0;
                    events.push(egui::Event::PointerMoved(pos));
                    events.push(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: held_keys });
                }
            }
        }
        if let Some([x1, y1, x2, y2]) = drag
            && (drag_start..=drag_start + 5).contains(&frame)
        {
            let k = (frame - drag_start) as f32 / 5.0;
            let pos = egui::pos2((x1 + (x2 - x1) * k) / scale, (y1 + (y2 - y1) * k) / scale);
            events.push(egui::Event::PointerMoved(pos));
            if frame == drag_start || frame == drag_start + 5 {
                events.push(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: frame == drag_start, modifiers: Default::default() });
            }
        }
        // MAO_TYPE=text types it after the clicks (into the field a click gave the keyboard); a `|` presses Left once.
        if let Ok(v) = std::env::var("MAO_TYPE")
            && frame == 4 + 5 * clicks + 1
        {
            for (k, part) in v.split('|').enumerate() {
                if k > 0 {
                    events.push(egui::Event::Key { key: egui::Key::ArrowLeft, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() });
                }
                if !part.is_empty() {
                    events.push(egui::Event::Text(part.to_string()));
                }
            }
        }
        if let Some((to, _)) = theme_switch.as_ref().filter(|(_, at)| *at == frame) {
            settings.theme = to.clone();
            palette = switch_theme(&ctx, settings);
        }
        let mut raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(size.0 as f32 / ctx.zoom_factor(), size.1 as f32 / ctx.zoom_factor()))), time: Some(frame as f64 * 0.1), events, max_texture_side: Some(gpu.device.limits().max_texture_dimension_2d as usize), ..Default::default() };
        set_interface_size(&ctx, &mut raw, scale);
        if std::env::var_os("MAO_HOVER").is_some() {
            ctx.global_style_mut(|style| { style.interaction.tooltip_delay = 0.0; style.interaction.show_tooltips_only_when_still = false; });
        }
        let output = ctx.run_ui(raw, |ui| {
            let ctx = ui.ctx().clone();
            crate::gear::set_reader(&hud.stats);
            crate::gear::set_reader_perks(&hud.perk_state.owned);
            crate::missing::set_enabled(settings.missing_in_tips);
            crate::gear::count_frame(&ctx);
            hud_layer(&ctx, hud, project, 60.0, settings.mode, &palette);
            crate::gamepad::draw(&ctx, &palette, &hud.pad);
            notification_layer(&ctx, preview_cc.as_ref().map(|cc| &cc.store), &palette);
            if preview_cc.as_ref().is_some_and(|cc| cc.stale()) {
                preview_cc = None;
            }
            if preview_cc.is_none() && crate::skin::skin(&ctx).is_some() {
                preview_cc = crate::gui::controlcenter::ControlCenter::load(&ctx);
            }
            match preview_cc.as_mut() {
                Some(cc) => {
                    cc.show(&ctx, &palette, &hud.stats, &|_| false);
                    let (storms, intensity, warning, seconds) = (&mut settings.modern_storms, &mut settings.storm_intensity, &mut settings.buff_warning, &mut settings.buff_warning_seconds);
                    preview_panel.show(&ctx, &palette, &mut cc.store, &hud.stats, &mut settings.keymap, &mut |ui, page| match page {
                        crate::gui::options::ENVIRONMENT => crate::precipitation::options(ui, storms, intensity),
                        crate::gui::options::BEHAVIOUR => crate::buffwatch::options(ui, warning, seconds),
                        _ => false,
                    });
                    let docked = crate::vitals::show_docked(&ctx, hud.camera_yaw, &hud.stats, &hud.stat_parts, &palette, &cc.docks);
                    // (the AGG/DEF slider let go, for a preview's MAO_DRAG)
                    if let Some(v) = docked.aggdef {
                        eprintln!("aggdef let go at {v}");
                    }
                    cc.raise(&ctx);
                    crate::rollup::set_dock(cc.docks.rollup);
                }
                None => {
                    crate::vitals::show(&ctx, hud.camera_yaw, &hud.stats, &hud.stat_parts, &palette, &|_| false, true);
                }
            }
            // (MAO_UI_PREVIEW=shortcutbar: the original's shortcut bar as a first run fills it, MAO_HOTBARS=<n> bars of it;
            // MAO_HOTBAR_UPRIGHT=1 the second upright)
            if std::env::var("MAO_UI_PREVIEW").as_deref() == Ok("shortcutbar") {
                let mut bars = crate::shortcutbar::ShortcutBars::first_run(Some(1));
                bars.bars[1].vertical = std::env::var_os("MAO_HOTBAR_UPRIGHT").is_some();
                bars.bars[1].page = 3;
                let count = std::env::var("MAO_HOTBARS").ok().and_then(|n| n.parse().ok()).unwrap_or(1);
                let actions = preview_actions.take().unwrap_or_default();
                shortcut_layer(&ctx, &mut bars, count, false, &mut gear, &hud.gear, &actions, &palette, &mut requests);
                preview_actions = Some(actions);
            } else {
                hotbar_layer(&ctx, &mut hotbars, &mut gear, &hud.gear, &crate::actions::ActionsWindow::default(), 1.5, &palette, &mut requests);
            }
            if hud.whompah_open {
                whompah_window(&ctx, &mut true, hud, &palette, &mut requests);
            }
            if let Some(window) = preview_mission.as_mut() {
                window.show(&ctx, &mut gear, &palette);
            }
            if std::env::var("MAO_UI_PREVIEW").as_deref() == Ok("view") {
                if preview_view.is_none() {
                    let file = std::env::var("MAO_VIEW").unwrap_or_else(|_| "TipView.xml".into());
                    preview_view = crate::gui::window::XmlWindow::load(&ctx, "view", &file, &file);
                    // MAO_DROPDOWN_ITEMS=a;b;c: the entries of every drop-down and combo box in the view
                    if let (Some(w), Ok(items)) = (preview_view.as_mut(), std::env::var("MAO_DROPDOWN_ITEMS")) {
                        for node in w.tree.nodes.iter_mut() {
                            if let Some(d) = node.control.as_any_mut().downcast_mut::<crate::gui::dropdown::DropdownMenu>() {
                                for item in items.split(';') {
                                    d.append(item);
                                }
                            }
                            if let Some(c) = node.control.as_any_mut().downcast_mut::<crate::gui::combobox::ComboBox>() {
                                c.items.extend(items.split(';').enumerate().map(|(k, s)| (s.to_string(), k as i32)));
                            }
                        }
                        w.tree.relayout = true;
                    }
                    // MAO_VIEW_TEXT=<markup>: put into the view named BrowserView (the info and tip views' text)
                    if let (Some(w), Ok(text)) = (preview_view.as_mut(), std::env::var("MAO_VIEW_TEXT")) {
                        if let Some(id) = w.tree.find(w.root, "BrowserView") {
                            if let Some(t) = w.tree.control_mut::<crate::gui::controls::TextView>(id) {
                                t.set_text(&text);
                            }
                        }
                    }
                }
                if let Some(window) = preview_view.as_mut() {
                    window.show(&ctx, &palette);
                }
            }
            if let Some(window) = preview_stats.as_mut() {
                window.show(&ctx, &hud.character_name, &hud.stats, &hud.stat_parts, &palette);
            }
            if let Some(team) = preview_team.as_mut() {
                team.show(&ctx, &palette);
            }
            if preview_popup.is_some() {
                crate::chrome::menu_path(&ctx, &palette, "preview-popup", &mut preview_popup);
            }
            if let Some(window) = preview_pets.as_mut() {
                let (mut fixed, mut remember) = (false, true);
                window.show(&ctx, &pet_sample, &palette, &mut fixed, &mut remember);
            }
            if let Some(window) = preview_factions.as_mut() {
                window.show(&ctx, &faction_sample, &palette);
            }
            if let Some(window) = preview_inspect.as_mut() {
                window.show_inspect(&ctx, &hud.inspected, &hud.stats, &palette);
            }
            if let Some(tips) = preview_tips.as_mut() {
                tips.show(&ctx, &palette, 0.0);
            }
            // (MAO_UI_PREVIEW=assistant: the help assistant's window, `helpwindow.rs`)
            crate::helpwindow::show(&ctx, &palette);
            if let (Some(window), Some(view)) = (preview_loot.as_mut(), hud.loot.first()) {
                window.show(&ctx, view, &palette);
            }
            if let Some(window) = preview_perks.as_mut() {
                window.show(&ctx, &hud.perk_state, &hud.stats, &palette);
            }
            if let Some(window) = preview_programs.as_mut() {
                window.show(&ctx, &hud.programs, &palette);
            }
            if let Some(window) = preview_friends.as_mut() {
                // (`MAO_FRIENDS=Name:1u`: a character with a tell not read, `Name:1o` one whose tell window is open, `Name:ri` one
                // whose invitation waits)
                let marks = |mark: char| -> Vec<String> { std::env::var("MAO_FRIENDS").unwrap_or_default().split(',').filter_map(|e| e.split_once(':')).filter(|(_, m)| m.contains(mark)).map(|(n, _)| n.trim().to_string()).collect() };
                let (unread, open, invited) = (marks('u'), marks('o'), marks('i'));
                let around = crate::friends::Around {
                    ignored: &|name| name == "Ignored",
                    mail: true,
                    chat_open: true,
                    unread: &|name| u32::from(unread.iter().any(|n| n == name)),
                    tell_open: &|name| open.iter().any(|n| n == name),
                    invited: &|name| invited.iter().any(|n| n == name),
                    windows: vec!["Default Window".to_string(), "Combat".to_string()],
                };
                window.show(&ctx, &hud.friends, &around, &palette);
            }
            if let Some(view) = preview_info.as_mut() {
                view.show(&ctx, &palette);
            }
            if let Some(window) = preview_chat.as_mut() {
                window.show(&ctx, &palette);
                window.away_frame(&ctx, &palette, false, false);
            }
            if let Some(window) = preview_ncu.as_mut() {
                for target in window.target_preview.iter_mut().flatten() {
                    target.show(&ctx, Some(&hud.nanos), &palette);
                }
                window.show(&ctx, &hud.nanos, &hud.stats, &palette);
            }
            if let Some(tools) = preview_extras.as_mut() {
                let _ = tools.show(&ctx, &palette);
                if tools.healer.open {
                    let stat = |k: u32| hud.stats.get(&k).copied().unwrap_or(0);
                    let _ = tools.healer.show(&ctx, &palette, &hud.programs, Some(2), &hud.character_name, ((stat(27), stat(1)), (stat(214), stat(221))));
                }
                // (MAO_SEARCH_REAL=1: the bar over the settings of the skin's option panel and what the preview's
                // character has, in place of the made-up things)
                if tools.search.wants_entries() && std::env::var_os("MAO_SEARCH_REAL").is_some() {
                    let sources = crate::search::Sources {
                        character: &hud.character_name,
                        carried: hud.gear.iter().map(|g| (g.slot, g.item_id, g.high_id, g.quality, g.count as u32, g.name.as_str(), g.bag)).collect(),
                        programs: hud.programs.iter().map(|p| (p.id, p.name.as_str())).collect(),
                        friends: hud.friends.iter().filter(|f| !f.recent).map(|f| (f.name.as_str(), f.online)).collect(),
                        options: preview_panel.listed(&ctx, preview_cc.as_ref().map(|cc| &cc.store)),
                        ..Default::default()
                    };
                    tools.search.set_entries(crate::search::build(&sources, settings));
                }
                let _ = tools.search.show(&ctx, &palette);
                tools.implants.show(&ctx, &palette, &hud.stats, &[]);
            }
            if let Some(window) = preview_skills.as_mut() {
                window.show(&ctx, &hud.character_name, &hud.stats, &hud.stat_parts, &palette);
            }
            // (MAO_TERMINAL=pf,x,z: the mission terminal's marker, for a picture of the compass and the maps)
            if let Some(t) = std::env::var("MAO_TERMINAL").ok().and_then(|v| {
                let p: Vec<f32> = v.split(',').filter_map(|n| n.trim().parse().ok()).collect();
                (p.len() == 3).then(|| (p[0] as u32, [p[1], 0.0, p[2]]))
            }) {
                crate::missionlog::set_terminal_mark(Some(t));
                crate::automap::set_terminal_here((t.0 == hud.playfield).then_some([t.1[0], t.1[2]]));
                if let (Ok(mut b), Some(p)) = (crate::vitals::TERMINAL_BEARING.lock(), hud.position) {
                    *b = (t.0 == hud.playfield).then(|| (t.1[0] - p[0]).atan2(t.1[2] - p[2]));
                }
            }
            if let Some(map) = preview_map.as_mut() {
                let at = hud.position.unwrap_or([0.0; 3]);
                map.set_land_control(hud.land_map.as_ref(), hud.lc_district.as_ref());
                map.show(&ctx, Some(([at[0], at[2]], hud.heading)), hud.camera_yaw, &hud.map_dots, &[], &hud.towers, true, &hud.location, &palette);
                // (MAO_PF_MAP=1: the original's playfield map window with the made-up characters, by their side)
                if std::env::var_os("MAO_PF_MAP").is_some() {
                    map.pf_open = true;
                    let dots: Vec<([f32; 2], crate::automap::PfKind)> = hud.map_dots.iter().zip([crate::automap::PfKind::Clan, crate::automap::PfKind::Monster, crate::automap::PfKind::Omni, crate::automap::PfKind::Team]).map(|(d, k)| (d.0, k)).collect();
                    map.pf_window(&ctx, Some(([at[0], at[2]], hud.heading)), &dots, &hud.towers, true, &palette);
                }
            }
            if let Some(window) = preview_actions.as_mut() {
                window.show(&ctx, &mut gear, &hud.perk_actions, hud.specials.as_deref(), &palette);
            }
            if let Some(window) = preview_mission_log.as_mut() {
                let shown = window.show(&ctx, &palette, hud.playfield);
                for line in shown.lines {
                    eprintln!("mission log: {line}");
                }
                if let Some(w) = shown.waypoint {
                    eprintln!("mission log: waypoint {w:?}");
                }
                // (the tracker, and the terminal's marker of the mission picked in it as if its waypoint were up)
                window.tracker(&ctx, &palette, hud.playfield);
                if window.tracker_open {
                    let terminal = window.terminal_of(window.picked());
                    crate::missionlog::set_terminal_mark(terminal);
                    if let Ok(mut b) = crate::vitals::TERMINAL_BEARING.lock() {
                        *b = match (terminal, hud.position) {
                            (Some((pf, t)), Some(p)) if pf == hud.playfield => Some((t[0] - p[0]).atan2(t[2] - p[2])),
                            _ => None,
                        };
                    }
                    crate::automap::set_terminal_here(terminal.filter(|t| t.0 == hud.playfield).map(|t| [t.1[0], t.1[2]]));
                }
            }
            if let Some(window) = preview_planet.as_mut() {
                window.show(&ctx, &palette, hud.playfield, crate::planetmaps::expansion_playfield(hud.playfield), hud.position, hud.heading, hud.waypoint);
                // (the tiles come from a thread: give it time between the frames)
                std::thread::sleep(std::time::Duration::from_millis(150));
            }
            if let Some(window) = preview_npc_chat.as_mut() {
                for command in window.show(&ctx, &palette, &hud.gear, &mut gear) {
                    eprintln!("npc chat command: {command:?}");
                }
            }
            if let Some(window) = preview_shop.as_mut()
                && let Some(command) = window.show(&ctx, &mut gear, &hud.gear, &palette)
            {
                eprintln!("shop command: {command:?}");
            }
            if let Some(window) = preview_research.as_mut() {
                window.show(&ctx, &hud.perk_state, &hud.stats, &palette);
            }
            if let Some((window, items)) = preview_tradeskill.as_mut() {
                let _ = window.show(&ctx, &mut gear, items, &hud.stats, &palette);
            }
            if preview_deposit.open {
                let _ = preview_deposit.show(&ctx, &mut gear, &hud.gear, 1000, &palette);
            }
            if let Some(window) = preview_mail.as_mut() {
                window.show(&ctx, &mut gear, &hud.gear, &palette);
            }
            if let Some(window) = preview_teleport.as_mut() {
                window.show(&ctx, &palette);
            }
            if let Some(window) = preview_laser.as_mut() {
                window.show(&ctx, &palette);
            }
            if let Some(window) = preview_lft.as_mut() {
                window.show(&ctx, &palette);
            }
            if let Some(window) = preview_raid.as_mut() {
                window.show(&ctx, &palette);
            }
            if let Some(window) = preview_battle.as_mut() {
                window.show(&ctx, &palette, Some([900.0, 0.0, 1200.0]));
            }
            if preview_tower_wanted {
                let window = preview_tower.get_or_insert_with(|| {
                    let flags = std::env::var("MAO_TOWER_FLAGS").ok().and_then(|f| u32::from_str_radix(f.trim_start_matches("0x"), 16).ok()).unwrap_or(0x1004);
                    match hud.gear.iter().find(|g| g.slot >= 64) {
                        Some(item) => crate::towerbuild::TowerWindow::sample(item, flags),
                        None => {
                            let mut w = crate::towerbuild::TowerWindow::default();
                            w.toggle(true);
                            w
                        }
                    }
                });
                window.show(&ctx, &palette, &hud.gear, None, None, &mut |icon| gear.texture(&ctx, icon));
            }
            if let Some(window) = preview_vehicles.as_mut() {
                window.show(&ctx, &hud.perk_state, &hud.stats, &palette);
            }
            if let Some(window) = preview_signup.as_mut() {
                window.show(&ctx, &palette, &[(0x29c, 1)].into_iter().collect());
            }
            if let Some(window) = preview_city.as_mut() {
                window.show(&ctx, &palette, None, None);
            }
            if gear_open || gear.wear_open() {
                let _ = gear.show(&ctx, &mut gear_open, &hud.gear, &hud.stats, &palette);
            }
            if open {
                options_window(&ctx, &mut open, &mut rebinding, settings, &mut requests, &palette, &themes);
            }
            // (the dock areas' frame, as the game's frames end with it: without it a dock area's window, the inventory's
            // for one, was drawn in the first frame only and never in the picture)
            crate::docks::end_frame(&ctx, &palette);
        });
        // (the item in hand as the game's frames end: put down by the click after the one that took it up, so that
        // MAO_CLICK can place an item by hand for a picture)
        if crate::gear::hand_opening(&ctx) {
            crate::gear::put_down();
        }
        crate::gear::end_frame();
        let mut textures = output.textures_delta;
        for (id, deltas) in &textures.set {
            for delta in deltas {
                renderer.update_texture(&gpu.device, &gpu.queue, *id, delta);
            }
        }
        // (applied: egui's debug build checks that a delta is not dropped unused)
        textures.clear();
        let jobs = ctx.tessellate(output.shapes, output.pixels_per_point);
        last = Some(jobs);
    }
    let jobs = last.unwrap_or_default();
    let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let extra = renderer.update_buffers(&gpu.device, &gpu.queue, &mut encoder, &jobs, &screen);
    {
        let mut pass = encoder
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("interface"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: target, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store } })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            })
            .forget_lifetime();
        renderer.render(&mut pass, &jobs, &screen);
    }
    gpu.queue.submit(extra.into_iter().chain(Some(encoder.finish())));
}

/// Where you are and the labels over the world.
/// The Whom-Pah window: the booths of this area (their labels say where each leads, once known), how
/// far they are, and a button that walks to one (the server zones a character that walks into a booth).
fn whompah_window(ctx: &egui::Context, open: &mut bool, hud: &Hud, palette: &Palette, requests: &mut Requests) {
    let mut is_open = *open;
    crate::chrome::window(ctx, palette, "Whom-Pah", "Whom-Pah", &mut is_open, |w| w.resizable(true).default_width(340.0).anchor(egui::Align2::RIGHT_CENTER, egui::vec2(-16.0, 0.0)), |ui| {
        let here = hud.position;
        let mut booths: Vec<(f32, &Label)> = hud.labels.iter().map(|l| (here.map_or(0.0, |p| ((l.world.x - p[0]).powi(2) + (l.world.y - p[2]).powi(2)).sqrt()), l)).collect();
        booths.sort_by(|a, b| a.0.total_cmp(&b.0));
        if booths.is_empty() {
            ui.label("No Whom-Pah booths in this area.");
        }
        for (distance, label) in booths {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(&label.text).strong());
                ui.label(egui::RichText::new(format!("{distance:.0} m")).weak());
                if crate::chrome::button(ui, palette, "Go", true).on_hover_text("Walk to the booth (any movement key stops)").clicked() {
                    requests.goto = Some([label.world.x, label.world.y]);
                }
            });
        }
    });
    *open = is_open;
}

/// A shortcut's picture: an item's as the inventory has it, a special action's as the Action window loaded it, else the
/// database's icon of the shortcut's own record (`shortcutbar::icon_id`: a nano program's, an item no longer carried, an
/// action whose window was never opened). Until 2026-11-21 nano programs had none here, and the actions only once their
/// window had been opened, so a bar showed their names' first letters.
fn shortcut_texture(ctx: &egui::Context, action: &hotbar::Action, gear: &mut GearWindow, items: &[GearItem], actions: &crate::actions::ActionsWindow) -> Option<egui::TextureId> {
    let loaded = match action {
        hotbar::Action::Item { icon: Some(id), .. } => items.iter().find_map(|i| i.icon.as_ref().filter(|ic| ic.id == *id)).cloned(),
        hotbar::Action::Special { id: template, icon, .. } => icon.and_then(|id| actions.icon_by_instance(id)).or_else(|| actions.template_icon(*template)).cloned(),
        _ => None,
    };
    if let Some(icon) = loaded {
        return Some(gear.texture(ctx, &icon));
    }
    let id = crate::shortcutbar::icon_id(action)?;
    crate::gui::pictures::picture(ctx, &format!("rdb://{id}")).map(|(texture, _)| texture)
}

/// The original's shortcut bars (`shortcutbar.rs`; GUI.dll `ShortcutBarView_c` FUN_100d9588, `ShortcutBarSpinner_c`
/// FUN_100db807): each bar is its primary toggle (`GFX_GUI_RADIOBUTTON_*`, 11 by 11), its control strip
/// (`GFX_GUI_TOOLBAR_CONTROL_H`, 32 by 38, upright `_V`) with the page buttons and the page number in yellow, `(page + 1) % 10`,
/// and its ten cells, 31 wide and 36 apart, two in from the edge, on `GFX_GUI_MULTILISTVIEW_SLOT_32_CLOSED`. The strip is
/// dragged to move the bar and double-clicked to turn it upright (neither while locked); the wheel over the bar turns its
/// pages. A cell takes a shortcut dropped on it, the one it held going into the hand; one dragged out leaves it (not while
/// locked); a click does it. Which page button goes which way is not known (their functions are not exported): here the
/// upper one goes back, as the wheel turned up does.
#[allow(clippy::too_many_arguments)]
fn shortcut_layer(ctx: &egui::Context, bars: &mut crate::shortcutbar::ShortcutBars, count: usize, locked: bool, gear: &mut GearWindow, items: &[GearItem], actions: &crate::actions::ActionsWindow, palette: &Palette, requests: &mut Requests) {
    use crate::shortcutbar::{BARS, SLOTS};
    let skin = crate::skin::skin(ctx);
    let screen = ctx.content_rect();
    let yellow = egui::Color32::from_rgb(255, 255, 0);
    // (the shortcut under the pointer and its tip's two texts)
    let mut tipped: Option<((usize, usize), (String, String))> = None;
    for b in 0..count.clamp(1, BARS) {
        let vertical = bars.bars[b].vertical;
        // (the strip, the toggle and the grid laid along the bar: 11 + 32 + 2 + 10 cells 36 apart less the last's spacing + 2)
        let length = 11.0 + 32.0 + 2.0 + SLOTS as f32 * 36.0 - 5.0 + 2.0;
        let size = if vertical { egui::vec2(38.0, length) } else { egui::vec2(length, 38.0) };
        // (no place kept: where the original's own file for the character has the bar (`Containers/ShortcutBar_<n>.xml`'s
        // `WindowFrame`, `aoprefs.rs`), else stacked up from the bottom left)
        let first = crate::layout::saved(&format!("ShortcutBar_{b}")).unwrap_or(egui::pos2(screen.left(), screen.bottom() - 250.0 - b as f32 * 40.0));
        let at = bars.bars[b].pos.map_or(first, |p| p.pos(screen));
        let at = egui::pos2(at.x.clamp(screen.left(), (screen.right() - size.x).max(screen.left())), at.y.clamp(screen.top(), (screen.bottom() - size.y).max(screen.top())));
        egui::Area::new(egui::Id::unique(("shortcutbar", b))).fixed_pos(at).order(egui::Order::Middle).show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
            let painter = ui.painter().clone();
            let along = |d: f32, w: f32, h: f32, across: f32| if vertical { egui::Rect::from_min_size(rect.min + egui::vec2(across, d), egui::vec2(h, w)) } else { egui::Rect::from_min_size(rect.min + egui::vec2(d, across), egui::vec2(w, h)) };
            // (the primary toggle)
            let radio = along(0.0, 11.0, 11.0, 13.5);
            let radio = egui::Rect::from_min_size(radio.min, egui::vec2(11.0, 11.0));
            let primary = bars.primary == b;
            let shown = skin.as_ref().is_some_and(|s| s.draw_in(&painter, if primary { "GFX_GUI_RADIOBUTTON_CHECKED" } else { "GFX_GUI_RADIOBUTTON_UNCHECKED" }, radio, egui::Color32::WHITE));
            if !shown {
                painter.circle(radio.center(), 5.0, egui::Color32::from_black_alpha(160), egui::Stroke::new(1.0, yellow));
                if primary {
                    painter.circle_filled(radio.center(), 2.5, yellow);
                }
            }
            if ui.interact(radio, egui::Id::unique(("shortcutbar-primary", b)), egui::Sense::click()).on_hover_text("The primary bar: the keys 1 to 0 press its slots").clicked() {
                bars.primary = b;
                requests.shortcuts_changed = true;
            }
            // (the control strip, its page buttons and the page number)
            let strip = if vertical { egui::Rect::from_min_size(rect.min + egui::vec2(0.0, 11.0), egui::vec2(38.0, 32.0)) } else { egui::Rect::from_min_size(rect.min + egui::vec2(11.0, 0.0), egui::vec2(32.0, 38.0)) };
            if !skin.as_ref().is_some_and(|s| s.draw_in(&painter, if vertical { "GFX_GUI_TOOLBAR_CONTROL_V" } else { "GFX_GUI_TOOLBAR_CONTROL_H" }, strip, egui::Color32::WHITE)) {
                painter.rect_filled(strip, 3.0, egui::Color32::from_black_alpha(170));
            }
            let strip_response = ui.interact(strip, egui::Id::unique(("shortcutbar-strip", b)), egui::Sense::click_and_drag());
            for (back, name) in [(true, if vertical { "LEFT" } else { "UP" }), (false, if vertical { "RIGHT" } else { "DOWN" })] {
                let at = match (vertical, back) {
                    (false, true) => egui::vec2(11.0, 1.0),
                    (false, false) => egui::vec2(11.0, 38.0 - 10.0 - 1.0),
                    (true, true) => egui::vec2(1.0, 11.0),
                    (true, false) => egui::vec2(38.0 - 10.0 - 1.0, 11.0),
                };
                let button = egui::Rect::from_min_size(strip.min + at, if vertical { egui::vec2(10.0, 16.0) } else { egui::vec2(16.0, 10.0) });
                let response = ui.interact(button, egui::Id::unique(("shortcutbar-page", b, back)), egui::Sense::click());
                let sprite = format!("GFX_GUI_TOOLBAR_BUTTON_{name}{}", if response.hovered() { "_HILITE" } else { "" });
                if !skin.as_ref().is_some_and(|s| s.draw_in(&painter, &sprite, button, egui::Color32::WHITE)) {
                    painter.text(button.center(), egui::Align2::CENTER_CENTER, if back { "-" } else { "+" }, egui::FontId::proportional(10.0), yellow);
                }
                if response.clicked() {
                    bars.wheel(b, back);
                    requests.shortcuts_changed = true;
                }
            }
            painter.text(strip.center(), egui::Align2::CENTER_CENTER, format!("{}", (bars.bars[b].page + 1) % 10), egui::FontId::proportional(11.0), yellow);
            // (the strip's mouse, FUN_100dbe17: the left button pressed on it moves the bar, locked or not; the right
            // button pressed on it turns the bar upright or flat, FUN_100db477, unless `LockHotbars`. Until
            // 2026-11-25 a double click turned it and a locked bar could not be moved.)
            if strip_response.dragged() {
                let moved = at + strip_response.drag_delta();
                bars.bars[b].pos = Some(crate::layout::Spot::on(moved, egui::Rect::from_min_size(moved, size), screen));
            }
            if strip_response.drag_stopped() {
                requests.shortcuts_changed = true;
            }
            if strip_turns(strip_response.hovered() && ui.input(|i| i.pointer.button_pressed(egui::PointerButton::Secondary)), locked) {
                bars.bars[b].vertical = !vertical;
                requests.shortcuts_changed = true;
            }
            // (the wheel over the bar turns its pages)
            if ui.rect_contains_pointer(rect) {
                let wheel: f32 = ui.input(|i| i.events.iter().filter_map(|e| if let egui::Event::MouseWheel { delta, .. } = e { Some(delta.y) } else { None }).sum());
                if wheel != 0.0 {
                    bars.wheel(b, wheel > 0.0);
                    requests.shortcuts_changed = true;
                }
            }
            // (the cells)
            for slot in 0..SLOTS {
                let cell = along(11.0 + 32.0 + 2.0 + slot as f32 * 36.0, 31.0, 31.0, 3.5);
                if let Some(s) = &skin {
                    s.draw_in(&painter, "GFX_GUI_MULTILISTVIEW_SLOT_32_CLOSED", cell.expand(3.5), egui::Color32::WHITE);
                    // (this client's own, WIN-181: a light layer under an item's icon on a skin whose slots are dark; an
                    // empty cell and the opaque nano and action icons keep the skin's own look)
                    if let Some(lift) = s.slot_lift().filter(|_| matches!(bars.shown(b, slot), Some(hotbar::Action::Item { .. }))) {
                        painter.rect_filled(cell, 2.0, lift);
                    }
                } else {
                    painter.rect_filled(cell, 2.0, egui::Color32::from_black_alpha(140));
                }
                let response = ui.interact(cell, egui::Id::unique(("shortcutbar-cell", b, slot)), egui::Sense::click_and_drag());
                let held = bars.shown(b, slot).cloned();
                if let Some(action) = held.as_ref().map(|a| actions.paired(a.clone())) {
                    // (a time left: the icon full for the share gone, faded for the rest, and the time over it, `IconTimers`)
                    let lock = match &action {
                        hotbar::Action::Special { id, .. } => crate::actions::lock_left(*id),
                        hotbar::Action::Item { id, .. } => crate::actions::item_lock_left(*id),
                        hotbar::Action::Nano { id, .. } => crate::actions::nano_lock_left(*id),
                        _ => None,
                    };
                    if lock.is_some() {
                        ctx.request_repaint_after(std::time::Duration::from_millis(250));
                    }
                    match shortcut_texture(ctx, &action, gear, items, actions) {
                        Some(texture) => {
                            let done = crate::actions::lock_share(lock).unwrap_or(1.0).clamp(0.0, 1.0);
                            let split = cell.left() + cell.width() * done;
                            let uv = |a: f32, b: f32| egui::Rect::from_min_max(egui::pos2(a, 0.0), egui::pos2(b, 1.0));
                            painter.image(texture, egui::Rect::from_min_max(cell.min, egui::pos2(split, cell.bottom())), uv(0.0, done), egui::Color32::WHITE);
                            painter.image(texture, egui::Rect::from_min_max(egui::pos2(split, cell.top()), cell.max), uv(done, 1.0), egui::Color32::from_gray(80));
                        }
                        // (a macro: `GFX_GUI_ICON_MACRO` with its name over it in yellow, FUN_100402e8)
                        None if matches!(action, hotbar::Action::Macro { .. }) => {
                            if let Some(s) = &skin {
                                s.draw_in(&painter, "GFX_GUI_ICON_MACRO", cell, egui::Color32::WHITE);
                            }
                            let galley = painter.layout(action.name().to_string(), egui::FontId::proportional(9.0), yellow, cell.width() - 2.0);
                            let top = cell.center() - galley.size() * 0.5;
                            painter.with_clip_rect(cell).galley(egui::pos2(top.x.max(cell.left() + 1.0), top.y.max(cell.top() + 1.0)), galley, yellow);
                        }
                        None => {
                            painter.text(cell.center(), egui::Align2::CENTER_CENTER, action.name().chars().next().unwrap_or('?'), egui::FontId::proportional(16.0), yellow);
                        }
                    }
                    if let Some((left, _)) = lock.filter(|l| l.0 > 0.0) {
                        painter.text(cell.center(), egui::Align2::CENTER_CENTER, crate::shortcutbar::timer_text(left), egui::FontId::proportional(11.0), yellow);
                    }
                    // (the bar's tip: the item lists' own, short as shipped, `hotbar::tip`. Until 2026-11-25 the
                    // interface library's own tip with the plain name.)
                    if response.hovered() {
                        tipped = Some(((b, slot), hotbar::tip(
                            &action,
                            |id| crate::macros::get(id).map(|m| (m.name, m.command)),
                            |action| {
                                let db = crate::net::item_db()?;
                                crate::gear::with_reader(|stats| match action {
                                    hotbar::Action::Nano { id, .. } => crate::gui::iteminfo::nano_tip(&db, *id, stats).map(|t| t.0),
                                    hotbar::Action::Item { id, .. } => {
                                        let (high, ql) = items.iter().find(|i| i.item_id == *id).map_or((*id, 1), |i| (i.high_id, i.quality));
                                        crate::gui::iteminfo::item_title(&db, *id, high, ql, stats)
                                    }
                                    _ => None,
                                })
                            },
                        )));
                    }
                }
                if response.dnd_hover_payload::<hotbar::Action>().is_some() {
                    painter.rect_stroke(cell, 2.0, egui::Stroke::new(1.5, yellow), egui::StrokeKind::Inside);
                }
                // (a shortcut dropped on the cell takes it; the one it held goes into the hand, FUN_100d89bd and FUN_100d8837)
                if let Some(payload) = response.dnd_release_payload::<hotbar::Action>() {
                    if let Some(place) = bars.shown_mut(b, slot) {
                        // (the one pushed out is in hand next, on a locked bar as well: the drop handler,
                        // FUN_100d89bd, does not look at `LockHotbars`; only taking one up by the mouse does,
                        // FUN_100d8837)
                        let before = place.replace((*payload).clone());
                        if let Some(before) = before {
                            egui::DragAndDrop::set_payload(ctx, before);
                        }
                        requests.shortcuts_changed = true;
                    }
                } else {
                    // (the left button on a shortcut, `shortcutbar::cell_mouse`: held for `MouseButtonHoldDelay` it
                    // takes the shortcut up, moved or not; let go sooner it is a click, however the pointer moved
                    // meanwhile. Until 2026-11-25 the first movement took the shortcut up, so a flick of the mouse
                    // on a slot dragged it away where the original uses it.)
                    let press_id = egui::Id::unique("shortcut-cell-press");
                    let (now, pressed, released) = ui.input(|i| (i.time, i.pointer.primary_pressed(), i.pointer.primary_released()));
                    if pressed && response.is_pointer_button_down_on() && held.is_some() {
                        ctx.data_mut(|d| d.insert_temp(press_id, (b, slot, now, false)));
                    }
                    if let Some((pb, ps, since, done)) = ctx.data(|d| d.get_temp::<(usize, usize, f64, bool)>(press_id))
                        && (pb, ps) == (b, slot)
                    {
                        let what = if done { crate::shortcutbar::CellMouse::Nothing } else { crate::shortcutbar::cell_mouse(std::time::Duration::from_secs_f64((now - since).max(0.0)), released, response.contains_pointer(), locked) };
                        match what {
                            // (taken up: it leaves the cell, and is gone unless it is let go over a cell, FUN_100d8045)
                            crate::shortcutbar::CellMouse::PickUp => {
                                if let Some(taken) = bars.shown_mut(b, slot).and_then(Option::take) {
                                    egui::DragAndDrop::set_payload(ctx, taken);
                                    requests.shortcuts_changed = true;
                                }
                                ctx.data_mut(|d| d.insert_temp(press_id, (b, slot, since, true)));
                            }
                            crate::shortcutbar::CellMouse::Click => {
                                if let Some(action) = held {
                                    // (with Shift the click shows the shortcut's info and does not use it: the list's
                                    // qualifier signal, FUN_100d7fd3; a macro has no page and nothing happens)
                                    if ctx.input(|i| i.modifiers.shift) {
                                        requests.info_urls.extend(hotbar::info_url(&action, |id| items.iter().find(|i| i.item_id == id).map(|i| (i.high_id, i.quality))));
                                    } else {
                                        requests.action = Some(action);
                                    }
                                }
                            }
                            crate::shortcutbar::CellMouse::Nothing => {}
                        }
                        if released {
                            ctx.data_mut(|d| d.remove::<(usize, usize, f64, bool)>(press_id));
                        } else {
                            ctx.request_repaint();
                        }
                    }
                }
            }
            // (a press on a cell of this bar ends with the button, whatever took its release: a thing in hand let
            // go on the cell goes the drop's way above, and the press must not be left to count as a held one)
            let press_id = egui::Id::unique("shortcut-cell-press");
            if ui.input(|i| i.pointer.primary_released() || !i.pointer.primary_down()) && ctx.data(|d| d.get_temp::<(usize, usize, f64, bool)>(press_id)).is_some_and(|press| press.0 == b) {
                ctx.data_mut(|d| d.remove::<(usize, usize, f64, bool)>(press_id));
            }
        });
    }
    let source = egui::Id::unique("shortcut-tip");
    let (title, text) = tipped.as_ref().map_or(("", ""), |(_, (title, text))| (title.as_str(), text.as_str()));
    crate::gui::tooltip::show(ctx, palette, source, tipped.as_ref().map(|(cell, _)| source.with(cell)), title, text);
}

/// Whether a shortcut bar turns between flat and upright: the right button pressed on its control strip, unless the
/// bars are locked (GUI.dll FUN_100dbe17: button 2 and not `LockHotbars`).
pub fn strip_turns(right_pressed_on_strip: bool, locked: bool) -> bool {
    right_pressed_on_strip && !locked
}

/// The hotbar: tabs for the six bars and ten slots. A slot shows the action that would fire (its icon,
/// a cooldown sweep and the time left); a yellow frame means a press is queued. Left click presses,
/// right click edits the slot's list, and items dragged from the inventory window are added to it.
fn hotbar_layer(ctx: &egui::Context, bars: &mut Hotbars, gear: &mut GearWindow, items: &[GearItem], actions: &crate::actions::ActionsWindow, now: f64, palette: &Palette, requests: &mut Requests) {
    let accent = rgb(palette.accent);
    let bar = bars.current;
    // Drag it by its frame or the grip; the button beside the bar numbers turns it between horizontal and vertical.
    let screen = ctx.content_rect();
    let pos = bars.pos.map_or(egui::pos2(screen.center().x, screen.bottom() - 62.0), |p| p.pos(screen));
    let pos = egui::pos2(pos.x.clamp(screen.left() + 20.0, screen.right() - 20.0), pos.y.clamp(screen.top() + 60.0, screen.bottom()));
    let vertical = bars.vertical;
    let mut rotate = false;
    // With the skin: the original's slot frames (`MULTILISTVIEW_SLOT_32`, 38 px) and its big arrows to step through the bars.
    let skin = crate::skin::skin(ctx).filter(|s| s.has("GFX_GUI_MULTILISTVIEW_SLOT_32_CLOSED") && s.has("GFX_GUI_CONTROLCENTER_BIGARROW_LEFT_STATE1"));
    let slot_size = if skin.is_some() { 38.0 } else { 46.0 };
    let area = egui::Area::new(egui::Id::unique("hotbar")).pivot(egui::Align2::CENTER_BOTTOM).current_pos(pos).movable(true).show(ctx, |ui| {
        egui::Frame::new().fill(egui::Color32::from_black_alpha(if skin.is_some() { 90 } else { 130 })).corner_radius(4).inner_margin(if skin.is_some() { 3 } else { 6 }).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("::").weak()).on_hover_text("Drag the bar by here or its edge");
                if ui.small_button(if vertical { "=" } else { "||" }).on_hover_text("Turn the bar between horizontal and vertical").clicked() {
                    rotate = true;
                }
                match &skin {
                    Some(skin) => {
                        // the arrows step through the six bars; the number between them is the bar shown
                        for (side, step) in [("LEFT", hotbar::BARS - 1), ("RIGHT", 1)] {
                            let (rect, response) = ui.allocate_exact_size(egui::vec2(10.0, 20.0), egui::Sense::click());
                            let state = if response.is_pointer_button_down_on() { 3 } else if response.hovered() { 2 } else { 1 };
                            skin.draw_in(ui.painter(), &format!("GFX_GUI_CONTROLCENTER_BIGARROW_{side}_STATE{state}"), rect, accent);
                            if response.on_hover_text(if side == "LEFT" { "The bar before (Alt+1 to Alt+6 pick one)" } else { "The next bar" }).clicked() {
                                bars.current = (bars.current + step) % hotbar::BARS;
                            }
                            if side == "LEFT" {
                                ui.label(egui::RichText::new(format!("{}", bars.current + 1)).small().color(accent));
                            }
                        }
                    }
                    None => {
                        for b in 0..hotbar::BARS {
                            if ui.selectable_label(bars.current == b, format!("{}", b + 1)).clicked() {
                                bars.current = b;
                            }
                        }
                    }
                }
                if !vertical && debug_overlay() {
                    ui.label(egui::RichText::new("Alt+1-6 bars, 1-0 slots, drag items here, right-click to edit").small().weak());
                }
            });
            let direction = if vertical { egui::Direction::TopDown } else { egui::Direction::LeftToRight };
            ui.with_layout(egui::Layout::from_main_dir_and_cross_align(direction, egui::Align::Min), |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(if skin.is_some() { 1.0 } else { 3.0 }, if skin.is_some() { 1.0 } else { 3.0 });
                for slot in 0..hotbar::SLOTS {
                    let (rect, response) = ui.allocate_exact_size(egui::vec2(slot_size, slot_size), egui::Sense::click());
                    let queued = bars.is_queued(bar, slot);
                    // (a pair's half as the pair stands: the original's shortcut bar swaps it with the Action window's tile)
                    let shown = bars.slot(bar, slot).display(now).map(|d| (actions.paired(d.entry.action.clone()), d.entry.cooldown, d.remaining));
                    let count = bars.slot(bar, slot).entries.len();
                    let hovering = response.dnd_hover_payload::<hotbar::Action>().is_some();
                    let painter = ui.painter();
                    match &skin {
                        Some(skin) => {
                            skin.draw_in(painter, if shown.is_some() { "GFX_GUI_MULTILISTVIEW_SLOT_32_CLOSED" } else { "GFX_GUI_MULTILISTVIEW_SLOT_32_OPEN" }, rect, egui::Color32::WHITE);
                            // (this client's own, WIN-181: a light layer under an item's icon on a skin whose slots are dark)
                            if let Some(lift) = skin.slot_lift().filter(|_| matches!(&shown, Some((hotbar::Action::Item { .. }, _, _)))) {
                                painter.rect_filled(rect.shrink(4.0), 2.0, lift);
                            }
                        }
                        None => {
                            painter.rect_filled(rect, 3.0, egui::Color32::from_black_alpha(140));
                        }
                    }
                    let border = if queued { egui::Color32::YELLOW } else if hovering { accent } else if shown.is_some() { lifted(palette.panel, 90) } else { egui::Color32::from_white_alpha(30) };
                    if let Some((action, cooldown, remaining)) = &shown {
                        // (what the game has locked: a special's skill, the skill an item's use locks, the nano programs
                        // while one is cast or recharges. The slot is greyed for the time left, whatever its own wait.)
                        let lock = match action {
                            hotbar::Action::Special { id, .. } => crate::actions::lock_left(*id),
                            hotbar::Action::Item { id, .. } => crate::actions::item_lock_left(*id),
                            hotbar::Action::Nano { id, .. } => crate::actions::nano_lock_left(*id),
                            _ => None,
                        };
                        let longer = lock.filter(|l| l.0 > *remaining);
                        let (remaining, cooldown) = match &longer {
                            Some((left, total)) => (left, total),
                            None => (remaining, cooldown),
                        };
                        if lock.is_some() {
                            ctx.request_repaint_after(std::time::Duration::from_millis(100));
                        }
                        match shortcut_texture(ctx, action, gear, items, actions) {
                            Some(id) => {
                                ui.painter().image(id, rect.shrink(3.0), egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), if lock.is_some() { egui::Color32::from_gray(90) } else { egui::Color32::WHITE });
                            }
                            // (a macro's picture is its name in yellow, FUN_100402e8)
                            None if matches!(action, hotbar::Action::Macro { .. }) => {
                                let galley = ui.painter().layout(action.name().to_string(), egui::FontId::proportional(10.0), egui::Color32::YELLOW, rect.width() - 4.0);
                                let at = rect.center() - galley.size() * 0.5;
                                ui.painter().with_clip_rect(rect.shrink(1.0)).galley(egui::pos2(at.x.max(rect.left() + 2.0), at.y.max(rect.top() + 2.0)), galley, egui::Color32::YELLOW);
                            }
                            None => {
                                let letter = action.name().chars().next().unwrap_or('?');
                                ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, letter, egui::FontId::proportional(20.0), accent);
                            }
                        }
                        if *remaining > 0.0 {
                            // The cooldown sweeps down from the top as it runs out.
                            let fraction = (remaining / cooldown.max(0.1)).clamp(0.0, 1.0);
                            let cover = egui::Rect::from_min_max(rect.min, egui::pos2(rect.max.x, rect.min.y + rect.height() * fraction));
                            ui.painter().rect_filled(cover, 3.0, egui::Color32::from_black_alpha(170));
                            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, format!("{remaining:.1}"), egui::FontId::proportional(13.0), egui::Color32::WHITE);
                        }
                        if count > 1 {
                            ui.painter().text(rect.right_bottom() - egui::vec2(3.0, 2.0), egui::Align2::RIGHT_BOTTOM, format!("+{}", count - 1), egui::FontId::proportional(10.0), egui::Color32::LIGHT_GRAY);
                        }
                    }
                    if skin.is_none() || queued || hovering {
                        ui.painter().rect_stroke(rect, 3.0, egui::Stroke::new(if queued || hovering { 2.0 } else { 1.0 }, border), egui::StrokeKind::Inside);
                    }
                    ui.painter().text(rect.left_top() + egui::vec2(3.0, 2.0), egui::Align2::LEFT_TOP, format!("{}", (slot + 1) % 10), egui::FontId::proportional(10.0), egui::Color32::from_white_alpha(160));
                    let mut dropped = false;
                    // (`MAO_ITEM_TRACE`: where the bar's first slots are, in the window's pixels, told once and when it moves)
                    if crate::gear::traced() && slot < 3 {
                        let k = ctx.pixels_per_point();
                        let told = format!("{:.0};{:.0}", rect.center().x * k, rect.center().y * k);
                        let id = egui::Id::unique(("item-trace-hotbar", slot));
                        if ctx.data(|d| d.get_temp::<String>(id)).as_ref() != Some(&told) {
                            eprintln!("items: the hotbar's slot {} at {told}, holding {} actions", slot + 1, count);
                            ctx.data_mut(|d| d.insert_temp(id, told));
                        }
                    }
                    if let Some(payload) = response.dnd_release_payload::<hotbar::Action>() {
                        if crate::gear::traced() {
                            eprintln!("items: the hotbar's slot {} takes {:?}", slot + 1, payload.name());
                        }
                        // (a macro has no wait of its own)
                        bars.add(bar, slot, (*payload).clone(), if matches!(*payload, hotbar::Action::Macro { .. }) { 0.0 } else { 5.0 });
                        requests.hotbars_changed = true;
                        dropped = true;
                    }
                    // (the click that sets a macro down is not a press of the slot)
                    if response.clicked() && !dropped {
                        requests.press = Some(slot);
                    }
                    // (a macro says its name and its line, FUN_10042193)
                    let named = |a: &hotbar::Action| match a {
                        hotbar::Action::Macro { id, name } => crate::macros::get(*id).map_or("Broken macro".to_string(), |m| format!("{name}: {}", m.command)),
                        other => other.name().to_string(),
                    };
                    let tooltip: Vec<String> = bars.slot(bar, slot).entries.iter().enumerate().map(|(i, e)| format!("{}. {} ({:.0}s){}", i + 1, named(&e.action), e.cooldown, if e.ready_at > now { format!(", {:.1}s left", e.ready_at - now) } else { String::new() })).collect();
                    if !tooltip.is_empty() {
                        response.clone().on_hover_text(tooltip.join("\n"));
                    }
                    response.context_menu(|ui| {
                        ui.label(egui::RichText::new(format!("Bar {} slot {}: the first ready action fires", bar + 1, (slot + 1) % 10)).small());
                        let mut changed = false;
                        let (mut remove, mut up, mut down) = (None, None, None);
                        let entries = &mut bars.slot_mut(bar, slot).entries;
                        let last = entries.len().saturating_sub(1);
                        for (i, entry) in entries.iter_mut().enumerate() {
                            ui.horizontal(|ui| {
                                ui.label(format!("{}. {}", i + 1, entry.action.name()));
                                changed |= ui.add(egui::DragValue::new(&mut entry.cooldown).range(0.0..=3600.0).speed(0.1).suffix(" s")).changed();
                                if i > 0 && ui.small_button("^").clicked() {
                                    up = Some(i);
                                }
                                if i < last && ui.small_button("v").clicked() {
                                    down = Some(i);
                                }
                                if ui.small_button("x").clicked() {
                                    remove = Some(i);
                                }
                            });
                        }
                        if let Some(i) = up {
                            entries.swap(i, i - 1);
                            changed = true;
                        }
                        if let Some(i) = down {
                            entries.swap(i, i + 1);
                            changed = true;
                        }
                        if let Some(i) = remove {
                            entries.remove(i);
                            changed = true;
                        }
                        if ui.button("Add Attack").clicked() {
                            entries.push(hotbar::Entry::new(hotbar::Action::Attack, 2.0));
                            changed = true;
                            ui.close();
                        }
                        if ui.button("Clear slot").clicked() {
                            entries.clear();
                            changed = true;
                            ui.close();
                        }
                        if changed {
                            requests.hotbars_changed = true;
                            if bars.slot(bar, slot).entries.is_empty() {
                                bars.cleared(bar, slot);
                            }
                        }
                    });
                }
            });
        });
    });
    // A macro on the pointer (`/macro`): its name beside the pointer until it is dropped.
    if let Some(payload) = egui::DragAndDrop::payload::<hotbar::Action>(ctx)
        && let hotbar::Action::Macro { name, .. } = &*payload
        && let Some(at) = ctx.input(|i| i.pointer.latest_pos())
    {
        egui::Area::new(egui::Id::unique("macro-on-pointer")).order(egui::Order::Tooltip).interactable(false).fixed_pos(at + egui::vec2(12.0, 10.0)).show(ctx, |ui| {
            egui::Frame::new().fill(egui::Color32::from_black_alpha(190)).corner_radius(3).inner_margin(3).show(ui, |ui| {
                ui.label(egui::RichText::new(name).small().color(egui::Color32::YELLOW));
            });
        });
        ctx.request_repaint();
    }
    // Where the bar was dropped (or turned) is kept.
    let rect = area.response.rect;
    if area.response.dragged() || area.response.drag_stopped() {
        bars.pos = Some(crate::layout::Spot::on(egui::pos2(rect.center().x, rect.bottom()), rect, ctx.content_rect()));
        requests.hotbars_changed = area.response.drag_stopped();
    }
    if rotate {
        bars.vertical = !bars.vertical;
        bars.pos = Some(bars.pos.unwrap_or_else(|| crate::layout::Spot::on(egui::pos2(rect.center().x, rect.bottom()), rect, ctx.content_rect())));
        requests.hotbars_changed = true;
    }
    // While something is being dragged, say what to do with it (not for an inventory item in hand: a bar slot is
    // only one of the places it can go).
    if egui::DragAndDrop::has_payload_of_type::<hotbar::Action>(ctx) && crate::gear::held().is_none() {
        if let Some(pos) = ctx.pointer_interact_pos() {
            ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("drag-hint"))).text(pos + egui::vec2(14.0, 14.0), egui::Align2::LEFT_TOP, "Drop on a hotbar slot", egui::FontId::proportional(12.0), egui::Color32::WHITE);
        }
    }
}

fn hud_layer(ctx: &egui::Context, hud: &Hud, project: &dyn Fn(Vec3) -> Option<[f32; 2]>, fps: f32, mode: WindowMode, palette: &Palette) {
    let accent = rgb(palette.accent);
    let screen = ctx.content_rect();
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Background, egui::Id::unique("labels")));
    // (dead: the world fades to white under the labels and the windows)
    crate::whiteout::draw(ctx, &painter, screen);
    // (no tags over the Whom-Pah booths: each booth's own sign says where it leads, and the tags stood over them on
    // top of everything. The booths' labels still fill the Whom-Pah window and the corner map's dots.)
    // The fight lines' floating texts (`CombatText`): centred, rising, in the event's colour; one's own not in first person
    // (there the original's own text, `DamageTextMessage`, stands above the screen's top edge: see `CombatText`).
    for t in &hud.combat_texts {
        let age = t.born.elapsed().as_secs_f32();
        if age >= COMBAT_TEXT_LIFE || (t.own && hud.first_person) {
            continue;
        }
        let (middle, top) = combat_text_place(t.world, age);
        let (Some(m), Some(top)) = (project(middle), project(top)) else { continue };
        let size = ((m[1] - top[1]) * screen.height()).abs() * 2.0;
        if size < 1.0 {
            continue;
        }
        let colour = egui::Color32::from_rgba_unmultiplied((t.colour >> 16) as u8, (t.colour >> 8) as u8, t.colour as u8, (t.colour >> 24) as u8);
        let galley = painter.layout_no_wrap(t.text.clone(), egui::FontId::proportional(size), colour);
        let at = egui::pos2(screen.left() + m[0] * screen.width(), screen.top() + m[1] * screen.height());
        painter.galley(at - galley.size() * 0.5, galley, colour);
    }
    // The tags over the characters (`Indicator_t`): the selected one's, the fought one's, and with `ShowAllNames` everyone's.
    crate::nametag::draw(ctx, &painter, screen, &hud.nameplates, project, palette);
    camp_bar(ctx, screen, palette);
    timer_bars(ctx, screen);
    // (the error boxes: `chrome::alert`)
    crate::chrome::show_alerts(ctx, palette);
    crate::orgboxes::show(ctx, palette);
    crate::dropitem::show(ctx, palette);
    // (the loading screen over everything while the world comes in)
    crate::loading::draw(ctx, screen);
    let frame = || egui::Frame::new().fill(egui::Color32::from_black_alpha(130)).corner_radius(4).inner_margin(6);
    // (the location, the coordinates and the frame rate are for developers: the original shows none of them)
    if debug_overlay() {
    egui::Area::new(egui::Id::unique("info")).anchor(egui::Align2::LEFT_TOP, egui::vec2(8.0, 8.0)).interactable(false).show(ctx, |ui| {
        frame().show(ui, |ui| {
            if !hud.location.is_empty() {
                ui.label(egui::RichText::new(&hud.location).color(accent).strong());
            }
            if let Some([x, y, z]) = hud.position {
                ui.label(format!("{x:.0}, {z:.0}  (height {y:.1})"));
            }
        });
    });
    egui::Area::new(egui::Id::unique("fps")).anchor(egui::Align2::RIGHT_TOP, egui::vec2(-8.0, 8.0)).interactable(false).show(ctx, |ui| {
        frame().show(ui, |ui| {
            ui.label(format!("{fps:.0} fps  {}  (F10: options)", mode.name()));
            if !hud.draw_info.is_empty() {
                ui.label(egui::RichText::new(&hud.draw_info).small());
            }
        });
    });
    }
    // (ControlCenterModule_c::CreateTargetMenus: the friendly bar centred at a quarter of the width less 192, the hostile at
    // three quarters, 5 down)
    let skinned_target = match crate::skin::skin(ctx) {
        Some(skin) if skin.has("GFX_GUI_TARGET_HB_LEFT") && !hud.target_bars.is_empty() => {
            for bar in &hud.target_bars {
                let half = (screen.width() - 192.0) * 0.5;
                let x = screen.left() + if bar.hostile { half * 1.5 } else { half * 0.5 };
                target_frame(ctx, &skin, bar, egui::pos2(x, screen.top() + 5.0), palette);
            }
            true
        }
        _ => false,
    };
    if let (Some(target), false) = (&hud.target, skinned_target) {
        egui::Area::new(egui::Id::unique("target")).anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 36.0)).interactable(false).show(ctx, |ui| {
            frame().show(ui, |ui| {
                ui.label(egui::RichText::new("Target").small().color(accent));
                ui.label(egui::RichText::new(target).strong());
            });
        });
    }
}

/// The original's target frame under the compass: the name (with the level when known) between the frame's corners
/// (`GFX_GUI_CC_TARGET_FRAME_*`), and the health bar (`GFX_GUI_TARGET_HB_*`: end caps, groove and the sliding fill, tinted red for
/// an enemy, green for a friend, blue for a player), with the distance at its right.
fn target_frame(ctx: &egui::Context, skin: &crate::skin::Skin, bar: &TargetBar, top_centre: egui::Pos2, palette: &Palette) {
    let accent = rgb(palette.accent);
    let colour = |c: u32| egui::Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8);
    let (fill, text_color) = (colour(bar.fill), colour(bar.name_colour));
    let width = 200.0f32;
    // (each a window of its own the player can move, `CCFriendlyHealthBarConfig` / `CCHostileHealthBarConfig`, starting where
    // the original puts it)
    egui::Area::new(egui::Id::unique(("target", bar.hostile))).default_pos(top_centre - egui::vec2(width * 0.5, 0.0)).movable(true).show(ctx, |ui| {
        // (the header's title over the frame)
        let (title, _) = ui.allocate_exact_size(egui::vec2(width, 13.0), egui::Sense::hover());
        match crate::font::tooltip(ctx) {
            Some(font) => {
                font.paint(ui.painter(), egui::pos2(title.center().x - font.width(&bar.title) * 0.5, title.top()), &bar.title, accent);
            }
            None => {
                ui.painter().text(title.center_top(), egui::Align2::CENTER_TOP, &bar.title, egui::FontId::proportional(10.0), accent);
            }
        }
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 40.0), egui::Sense::hover());
        let painter = ui.painter();
        painter.rect_filled(rect, 3.0, egui::Color32::from_black_alpha(120));
        for (corner, at) in [("TL", rect.left_top()), ("TR", rect.right_top() - egui::vec2(12.0, 0.0)), ("BL", rect.left_bottom() - egui::vec2(0.0, 11.0)), ("BR", rect.right_bottom() - egui::vec2(12.0, 11.0))] {
            skin.draw(painter, &format!("GFX_GUI_CC_TARGET_FRAME_{corner}"), at, 1.0, accent);
        }
        let name = match bar.level {
            Some(level) => format!("{} ({level})", bar.name),
            None => bar.name.clone(),
        };
        match crate::font::shell(ctx) {
            Some(font) => {
                font.paint(painter, egui::pos2(rect.center().x - font.width(&name) * 0.5, rect.top() + 3.0), &name, text_color);
            }
            None => {
                painter.text(egui::pos2(rect.center().x, rect.top() + 4.0), egui::Align2::CENTER_TOP, name, egui::FontId::proportional(14.0), text_color);
            }
        }
        // the bar: caps at both ends, the groove between, the fill over the fraction of health left
        let (left, right, top) = (rect.left() + 14.0, rect.right() - 14.0, rect.bottom() - 15.0);
        skin.draw(painter, "GFX_GUI_TARGET_HB_LEFT", egui::pos2(left, top), 1.0, accent);
        skin.draw(painter, "GFX_GUI_TARGET_HB_RIGHT", egui::pos2(right - 9.0, top), 1.0, accent);
        let groove = egui::Rect::from_min_max(egui::pos2(left + 9.0, top), egui::pos2(right - 9.0, top + 11.0));
        skin.draw_in(painter, "GFX_GUI_TARGET_HB_BACKGROUND", groove, accent);
        let fraction = match bar.hp {
            Some((hp, max)) if max > 0 => (hp as f32 / max as f32).clamp(0.0, 1.0),
            Some(_) => 1.0,
            None => 0.0,
        };
        if fraction > 0.0 {
            let filled = egui::Rect::from_min_max(groove.min, egui::pos2(groove.left() + groove.width() * fraction, groove.bottom()));
            if !skin.draw_in(&painter.with_clip_rect(filled), "GFX_GUI_TARGET_HB_SLIDER", groove, fill) {
                painter.rect_filled(filled, 0.0, fill);
            }
        }
        // (the target's target under the bar; a click selects it when the original's button would, GUI.dll 0x10073b8e:
        // `AFCM::Send(0x1e, 0x126, identity)`, the select-target message)
        if let Some(of) = &bar.target_of {
            let line = egui::Rect::from_min_size(rect.left_bottom() + egui::vec2(0.0, 1.0), egui::vec2(width, 12.0));
            if let Some(who) = bar.target_of_select {
                let click = ui.interact(line, egui::Id::unique(("target_of", bar.hostile)), egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                if click.clicked() {
                    crate::team::send(crate::team::Command::Select(who));
                }
            }
            let painter = ui.painter();
            match crate::font::tooltip(ctx) {
                Some(font) => {
                    font.paint(painter, egui::pos2(line.center().x - font.width(of) * 0.5, line.top()), of, egui::Color32::WHITE);
                }
                None => {
                    painter.text(line.center_top(), egui::Align2::CENTER_TOP, of, egui::FontId::proportional(10.0), egui::Color32::WHITE);
                }
            }
        }
        let caption = match bar.hp {
            Some((hp, max)) if max > 0 => format!("{hp} / {max}   {:.0} m", bar.distance),
            Some((hp, _)) => format!("{hp}   {:.0} m", bar.distance),
            None => format!("{:.0} m", bar.distance),
        };
        match crate::font::chat(ctx) {
            Some(font) => {
                font.paint(painter, egui::pos2(rect.center().x - font.width(&caption) * 0.5, groove.top() - 1.0), &caption, egui::Color32::WHITE);
            }
            None => {
                painter.text(egui::pos2(rect.center().x, groove.center().y), egui::Align2::CENTER_CENTER, caption, egui::FontId::proportional(10.0), egui::Color32::WHITE);
            }
        }
    });
}

/// The desk (`viewer::desk`: the monitors and the one the game's window is on), told by the window whenever its mode
/// is set and whenever it is moved, for the options' picture of it.
static DESK: std::sync::Mutex<Option<crate::span::Desk>> = std::sync::Mutex::new(None);

/// Keeps the desk told. `true` when the window stands on another monitor than in the desk told before.
pub fn set_desk(desk: crate::span::Desk) -> bool {
    let mut kept = DESK.lock().unwrap_or_else(|e| e.into_inner());
    let moved = kept.as_ref().is_some_and(|before| before.own != desk.own);
    *kept = Some(desk);
    moved
}

/// The desk as told; with no window to tell it (a picture of the options), `MAO_MONITORS`' monitors.
fn desk() -> crate::span::Desk {
    if let Some(desk) = DESK.lock().unwrap_or_else(|e| e.into_inner()).clone() {
        return desk;
    }
    crate::span::Desk { screens: crate::span::pretended().unwrap_or_default(), names: Vec::new(), own: 0 }
}

/// The pages of the client's own options window.
const OPTION_TABS: [&str; 4] = ["Display", "Quality", "Interface", "Keys"];

fn options_window(ctx: &egui::Context, open: &mut bool, rebinding: &mut Option<Action>, settings: &mut Settings, requests: &mut Requests, palette: &Palette, themes: &[String]) {
    let mut is_open = *open;
    let mut close = false;
    crate::chrome::window(ctx, palette, "Options", "Options", &mut is_open, |w| w.resizable(true).default_width(520.0).anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)), |ui| {
        // (the pages, Display first; the one open is kept while the game runs. `MAO_OPTIONS_TAB=<0-3>` opens another
        // first, for pictures)
        let tab_id = egui::Id::unique("options-tab");
        let mut tab = ui.data(|d| d.get_temp::<usize>(tab_id)).unwrap_or_else(|| std::env::var("MAO_OPTIONS_TAB").ok().and_then(|v| v.parse().ok()).unwrap_or(0)).min(OPTION_TABS.len() - 1);
        ui.horizontal(|ui| {
            for (i, name) in OPTION_TABS.into_iter().enumerate() {
                if ui.selectable_label(tab == i, egui::RichText::new(name).size(15.0)).clicked() {
                    tab = i;
                }
            }
        });
        ui.data_mut(|d| d.insert_temp(tab_id, tab));
        // (a key waiting to be pressed is the Keys page's: leaving the page gives it up)
        if tab != 3 {
            *rebinding = None;
        }
        ui.separator();
        if tab == 0 {
            ui.heading("Window");
            ui.horizontal(|ui| {
                for mode in [WindowMode::Windowed, WindowMode::Borderless, WindowMode::Fullscreen] {
                    if ui.selectable_label(settings.mode == mode, mode.name()).clicked() && settings.mode != mode {
                        requests.mode = Some(mode);
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.label("Window size");
                ui.add(egui::DragValue::new(&mut settings.width).range(640..=7680).speed(8));
                ui.label("x");
                ui.add(egui::DragValue::new(&mut settings.height).range(480..=4320).speed(8));
                if crate::chrome::button(ui, palette, "Apply", true).clicked() {
                    requests.size = Some((settings.width, settings.height));
                }
            });
            ui.separator();
            ui.heading("Monitors");
            // (the monitors to play on, chosen in a picture of the desk: applied at once)
            if crate::deskpick::show(ui, &desk(), settings.mode, &mut settings.monitors, &mut settings.span_fill) {
                requests.mode = Some(settings.mode);
            }
            ui.separator();
            ui.heading("Frame rate");
            crate::chrome::checkbox(ui, palette, &mut settings.vsync, "Wait for the monitor's refresh (VSync)");
            ui.horizontal(|ui| {
                ui.label("Limit");
                egui::ComboBox::from_id_salt("options-limit").selected_text(crate::launchwindow::limit_name(settings.fps_limit, "None")).width(120.0).show_ui(ui, |ui| {
                    for fps in crate::launchwindow::FRAME_LIMITS {
                        ui.selectable_value(&mut settings.fps_limit, fps, crate::launchwindow::limit_name(fps, "None"));
                    }
                });
                ui.label("In the background");
                egui::ComboBox::from_id_salt("options-background").selected_text(crate::launchwindow::limit_name(settings.background_fps, "The same")).width(120.0).show_ui(ui, |ui| {
                    for fps in crate::launchwindow::BACKGROUND_LIMITS {
                        ui.selectable_value(&mut settings.background_fps, fps, crate::launchwindow::limit_name(fps, "The same"));
                    }
                });
            });
            ui.label(egui::RichText::new("The graphics device is chosen in the launcher's settings.").weak());
        }
        if tab == 1 {
            ui.horizontal(|ui| {
                for preset in crate::launchwindow::Preset::ALL {
                    if ui.selectable_label(preset.matches(settings), preset.name()).clicked() {
                        requests.preset = Some(preset);
                    }
                }
                ui.label(egui::RichText::new("(each sets the edges, the shadows, the scale, the distances and the costliest modern looks)").weak());
            });
            ui.horizontal(|ui| {
                ui.label("Edges");
                for (aa, label) in [(mao_render::Antialiasing::Off, "Off"), (mao_render::Antialiasing::Msaa, "MSAA 4x"), (mao_render::Antialiasing::Taa, "TAA"), (mao_render::Antialiasing::Fsr3, "FSR 3")] {
                    ui.radio_value(&mut settings.antialiasing, aa, label);
                }
                ui.label(egui::RichText::new("(TAA: smoother edges and less shimmer, a little softer; FSR 3: the same with the detail kept)").weak());
            });
            ui.horizontal(|ui| {
                ui.label("Shadows");
                for (value, label) in [(mao_render::Shadows::Off, "Off"), (mao_render::Shadows::Low, "Low"), (mao_render::Shadows::Medium, "Medium"), (mao_render::Shadows::High, "High")] {
                    ui.radio_value(&mut settings.shadows, value, label);
                }
            });
            ui.horizontal(|ui| {
                crate::chrome::checkbox(ui, palette, &mut settings.texture_compression, "Compressed textures");
                ui.label(egui::RichText::new("(a quarter of the video memory; for the textures loaded from now on, all of them after the next zone)").weak());
            });
            ui.horizontal(|ui| {
                ui.label("Drawing scale");
                egui::ComboBox::from_id_salt("options-scale").selected_text(crate::launchwindow::scale_name(settings.render_scale)).width(170.0).show_ui(ui, |ui| {
                    for (scale, _) in crate::launchwindow::SCALES {
                        ui.selectable_value(&mut settings.render_scale, scale, crate::launchwindow::scale_name(scale));
                    }
                });
                ui.label(egui::RichText::new("(below 100% the scene is drawn smaller and upscaled: with AMD FSR 3 under FSR 3 edges, else FSR 1)").weak());
            });
            if settings.render_scale < 0.999 {
                ui.horizontal(|ui| {
                    ui.label("Sharpening");
                    // (the setting counts stops down from the sharpest: shown the other way round, more to the right)
                    let mut sharpening = 2.0 - settings.sharpness.clamp(0.0, 2.0);
                    if ui.add(egui::Slider::new(&mut sharpening, 0.0..=2.0).step_by(0.05).show_value(false)).changed() {
                        settings.sharpness = 2.0 - sharpening;
                    }
                });
            }
            ui.horizontal(|ui| {
                ui.label("View distance");
                ui.add(egui::Slider::new(&mut settings.view_distance, 200.0..=4000.0).logarithmic(true).step_by(10.0));
            });
            ui.horizontal(|ui| {
                ui.label("Character distance");
                ui.add(egui::Slider::new(&mut settings.char_distance, 0.0..=400.0).step_by(5.0).custom_formatter(|v, _| if v < 1.0 { "all".to_string() } else { format!("{v:.0}") }));
            });
        }
        if tab == 2 {
            crate::chrome::checkbox(ui, palette, &mut settings.perf_overlay, "Show performance: frame rate, processor, memory and graphics card (/perf)");
            crate::chrome::checkbox(ui, palette, &mut settings.auto_loot, "Take everything from a corpse as soon as it opens");
            crate::chrome::checkbox(ui, palette, &mut settings.own_map, "The round corner map and its overlay (O); the square map window is in the Map menu either way");
            crate::chrome::checkbox(ui, palette, &mut settings.missing_in_tips, "An item's tip names what you are short of to wear, wield or use it");
            crate::chrome::checkbox(ui, palette, &mut settings.smart_hotbar, "Smart hotbars (this client's own: priority lists, queued presses) instead of the original's shortcut bars");
            if !settings.smart_hotbar {
                ui.horizontal(|ui| {
                    ui.label("Shortcut bars shown");
                    ui.add(egui::DragValue::new(&mut settings.hotbars).range(1..=10));
                    crate::chrome::checkbox(ui, palette, &mut settings.lock_hotbars, "Locked (not moved, turned or emptied)");
                });
            }
            if crate::chrome::checkbox(ui, palette, &mut settings.original_font, "The original's chat font (its own 9 px bitmap font)").changed() {
                crate::font::set_enabled(settings.original_font);
            }
            ui.horizontal(|ui| {
                ui.label("Interface size");
                // (the size is taken when the slider is let go: taken while it is dragged, the slider itself grew or shrank
                // under the pointer with every step and the value ran to one end, which is how a size of 200% got kept)
                let id = egui::Id::unique("interface-size-held");
                let held: Option<f32> = ui.data(|d| d.get_temp(id));
                let mut shown = held.unwrap_or(settings.ui_scale);
                let response = ui.add(egui::Slider::new(&mut shown, 0.6..=2.0).step_by(0.05).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)));
                match size_from_slider(settings.ui_scale, held, shown, response.dragged(), response.changed()) {
                    (size, None) => {
                        settings.ui_scale = size;
                        ui.data_mut(|d| d.remove::<f32>(id));
                    }
                    (_, Some(held)) => {
                        ui.data_mut(|d| d.insert_temp(id, held));
                    }
                }
            });
            // (the client's own colour filter for players who do not tell some colours apart: `mao_render::colourfilter`)
            ui.horizontal(|ui| {
                ui.label("Colour filter");
                egui::ComboBox::from_id_salt("colour-filter")
                    .selected_text(settings.colour_filter.label())
                    .show_ui(ui, |ui| {
                        for kind in mao_render::colourfilter::ColourVision::ALL {
                            ui.selectable_value(&mut settings.colour_filter, kind, kind.label());
                        }
                    })
                    .response
                    .on_hover_text("For players who do not tell some colours apart: the whole picture with the colours that eye loses moved into the ones it sees.");
                if settings.colour_filter != mao_render::colourfilter::ColourVision::Usual {
                    ui.add(egui::Slider::new(&mut settings.colour_strength, 0.1..=1.0).step_by(0.05).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)));
                }
            });
            ui.horizontal(|ui| {
                ui.label("Theme");
                egui::ComboBox::from_id_salt("theme").selected_text(&settings.theme).show_ui(ui, |ui| {
                    for name in themes {
                        if ui.selectable_label(&settings.theme == name, name).clicked() && &settings.theme != name {
                            requests.theme = Some(name.clone());
                        }
                    }
                });
                ui.label(egui::RichText::new("(the AOU mod's themes need its folder in the settings)").weak());
            });
            ui.horizontal(|ui| {
                ui.label("Skin folder");
                let edit = crate::chrome::text_edit(ui, palette, egui::TextEdit::singleline(&mut settings.gui_dir).desired_width(320.0).hint_text("a Gui/<skin> folder with Graphics.uvga; empty: the game's own"));
                if edit.lost_focus() {
                    requests.gui_dir = Some(settings.gui_dir.clone());
                }
            }).response.on_hover_text("The original's skins (the Gui folder under Funcom/Anarchy Online in your local app data, or the AOU mod's) are read as they are: what the folder lacks comes from the game's own pictures.");
        }
        if tab == 3 {
            ui.label("Click a key to change it, then press the new one (Esc cancels).");
            crate::chrome::scroll(ui, palette, egui::ScrollArea::vertical().max_height(300.0), |ui| {
                egui::Grid::new("keys").striped(true).num_columns(3).show(ui, |ui| {
                    for &(action, name, _) in ACTIONS {
                        ui.label(pretty(name));
                        let keys = settings.keymap.keys(action);
                        let text = if *rebinding == Some(action) {
                            "press a key...".to_string()
                        } else if keys.is_empty() {
                            "(none)".to_string()
                        } else {
                            keys
                        };
                        if ui.add_sized([180.0, 20.0], egui::Button::new(text)).clicked() {
                            *rebinding = Some(action);
                        }
                        if ui.small_button("x").on_hover_text("Unbind").clicked() {
                            settings.keymap.set(action, "");
                            requests.save = true;
                        }
                        ui.end_row();
                    }
                });
            });
        }
        ui.separator();
        ui.horizontal(|ui| {
            if crate::chrome::button(ui, palette, "Default keys", true).clicked() {
                settings.keymap = crate::settings::Keymap::default();
                requests.save = true;
            }
            if crate::chrome::button(ui, palette, "Save settings", true).clicked() {
                requests.save = true;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if crate::chrome::button(ui, palette, "Quit game", true).clicked() {
                    requests.quit = true;
                }
                if crate::chrome::button(ui, palette, "Resume", true).clicked() {
                    close = true;
                }
            });
        });
    });
    *open = is_open && !close;
}

#[cfg(test)]
mod tests {
    /// The hide-interface key's hint: whole for two seconds, fading over the third, then gone; Escape and the window
    /// keys bring the interface back, walking, the camera, the shortcut slots and the screenshot key do not.
    #[test]
    fn hidden_interface_hint_and_keys() {
        use crate::settings::Action;
        assert_eq!(super::hidden_hint_alpha(0.0), 1.0);
        assert_eq!(super::hidden_hint_alpha(2.0), 1.0);
        assert!((super::hidden_hint_alpha(2.5) - 0.5).abs() < 1e-6);
        assert_eq!(super::hidden_hint_alpha(3.5), 0.0);
        for shows in [Action::CloseWindows, Action::ChatInput, Action::InventoryWindow, Action::ToggleOptions, Action::SearchBar] {
            assert!(shows.shows_interface(), "{shows:?}");
        }
        for keeps in [Action::Forward, Action::CameraZoomIn, Action::NextHostileTarget, Action::HotbarSlot(0), Action::Screenshot, Action::HideInterface, Action::Attack] {
            assert!(!keeps.shows_interface(), "{keeps:?}");
        }
    }

    /// CMB-038: a floating fight text stands 1.5 above its place and rises 0.4 a second, 0.12 high.
    #[test]
    fn a_fight_text_rises_from_head_height() {
        let (middle, top) = super::combat_text_place(super::Vec3::new(1.0, 2.0, 3.0), 1.0);
        assert!((middle.z - 4.9).abs() < 1e-5 && (top.z - middle.z - 0.06).abs() < 1e-5 && middle.x == 1.0);
    }

    /// The interface size slider: nothing is taken while it is dragged, the value it stopped at when it is let go, a
    /// typed value at once.
    #[test]
    fn the_interface_size_waits_for_the_slider_to_be_let_go() {
        use super::size_from_slider;
        // (dragging from 100% over 130% to 150%: the size stays 100%)
        assert_eq!(size_from_slider(1.0, None, 1.3, true, true), (1.0, Some(1.3)));
        assert_eq!(size_from_slider(1.0, Some(1.3), 1.5, true, true), (1.0, Some(1.5)));
        // (let go)
        assert_eq!(size_from_slider(1.0, Some(1.5), 1.5, false, false), (1.5, None));
        // (typed, or nothing done)
        assert_eq!(size_from_slider(1.5, None, 0.8, false, true), (0.8, None));
        assert_eq!(size_from_slider(0.8, None, 0.8, false, false), (0.8, None));
    }

    use super::*;

    /// LoginPrefs.xml's defaults: Escape closes the windows that read an option set true, never the inventory, nano or NPC chat
    /// windows, nor the windows that read none.
    #[test]
    fn escape_closes_by_the_original_options() {
        let closes = escape_closes(None, false, &esc_default);
        for name in ["Options", "Help", "Option panel", "Shop", "perk-dialog", "team-invite", "Perks", "Research", "Missions", "PlanetMap", "Info", "Wear", "Inspect", "Tradeskill", "Raid", "LFT", "CityTerminal"] {
            assert!(closes.contains(&name), "{name}");
        }
        for name in ["Inventory", "Nano programs", "NPCChat", "loot", "Team", "PetWindow", "Faction", "Friends", "Mail", "MissionView", "Stats", "NCU", "Chat"] {
            assert!(!closes.contains(&name), "{name}");
        }
        // (the containers: a corpse and a chest by their options, the bank never)
        assert_eq!(escape_option("loot", Some(crate::loot::CORPSE), false), Some(Some("esc_corpses")));
        assert_eq!(escape_option("loot", Some(0xc749), false), Some(Some("esc_chests")));
        // (the raid, team search and city windows by theirs)
        let no_raid = |name: &str| name != "esc_raid";
        assert!(!escape_closes(None, false, &no_raid).contains(&"Raid"));
        assert!(escape_closes(None, false, &no_raid).contains(&"LFT"));
        assert_eq!(escape_option("loot", None, false), None);
        // (a trade with a player by `esc_trades`, a shop by `esc_shops`)
        assert_eq!(escape_option("Shop", None, true), Some(Some("esc_trades")));
        assert_eq!(escape_option("Shop", None, false), Some(Some("esc_shops")));
        let no_trades = |name: &str| name != "esc_trades";
        assert!(!escape_closes(None, true, &no_trades).contains(&"Shop"));
        assert!(escape_closes(None, false, &no_trades).contains(&"Shop"));
        // (an option turned on in the options closes that window too)
        assert!(escape_closes(None, false, &|_| true).contains(&"Inventory"));
        assert!(escape_closes(None, false, &|_| true).contains(&"Research"));
        // (every window Escape may close names an option of LoginPrefs.xml, or is the client's own)
        for name in ESCAPABLE.iter().chain(crate::chrome::DIALOGS) {
            assert!(escape_option(name, Some(crate::loot::CORPSE), false).is_some(), "{name}");
        }
        assert!(escape_closes(None, false, &|_| true).contains(&"remove-friend"));
    }
}
