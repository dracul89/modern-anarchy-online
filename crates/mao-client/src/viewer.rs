//! The viewer (a mesh or a playfield): headless to an image, or in a window.
//! In a plain viewer W/A/S/D move the view point, Q/E go down/up, Esc quits;
//! in the live window the keys come from [`crate::settings`] (`mao.ini`), and
//! F11 / Alt+Enter change the window mode.

use std::sync::Arc;

use mao_formats::model::Model;
use mao_render::wgpu;
use mao_render::{Camera, Gpu, Renderer, Scene};
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::{DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::{CursorGrabMode, Fullscreen, Window, WindowId};

use crate::settings::{Action, Binding, Settings, WindowMode};
use crate::ui::{Hud, Label, Ui};
use crate::Textures;

/// What the player is doing with the keyboard: forward held, and turning
/// (-1 left, 1 right).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Input {
    pub forward: bool,
    pub back: bool,
    pub jump: bool,
    /// Walk through props (toggled with C).
    pub noclip: bool,
    pub turn: i8,
    /// Sideways: -1 left, 1 right.
    pub strafe: i8,
    /// Counters that step each time the key is pressed (the live loop acts on a change):
    /// next/previous hostile, next/previous friendly target, attack.
    pub commands: [u8; 7],
    /// `/camp` (steps once a use).
    pub camp: u8,
    /// The walk/run toggle (steps once a press).
    pub walk_toggle: u8,
    /// The heading the character should face (the camera's, while the right mouse button steers).
    pub face: Option<f32>,
    /// A mouse look has moved since its button went down (`N3Msg_MovementChanged`'s mouse-look flag, set by the first
    /// motion of either button's look): the turn keys step sideways.
    pub looking: bool,
    /// An item used on something in the world: a counter that steps with each, the item's identity and the target's.
    pub use_on: (u8, (u32, u32), (u32, u32)),
    /// An item put on the ground: a counter that steps with each, the item's identity and the place (x, height, z).
    pub drop: (u8, (u32, u32), [f32; 3]),
    /// Flying: the vehicle's elevation (radians, nose up positive), set by the right button's vertical mouse movement.
    pub pitch: f32,
    /// A hotbar item to use: a counter that steps with each, and the inventory slot.
    pub fire: (u8, u32),
    /// A special action of the Action window to do (a counter that steps with each, and its id), and a social
    /// action or dance (the same).
    pub special: (u8, u32),
    pub social: (u8, u32),
    /// The control center's AGG/DEF slider let go: a counter that steps with each, and the value (stat 51).
    pub aggdef: (u8, i32),
    /// A place to walk to (a counter that steps with each, and the world's x, z).
    pub goto: (u8, [f32; 2]),
    /// A mission window command: a counter that steps with each, and the command.
    pub mission: (u8, crate::mission::Command),
    /// Something clicked in the world: a counter that steps with each click, its kind and id, and what the click asks.
    pub pick: (u8, u32, u32, crate::picking::Deed),
    /// "Deposit to Market"'s Send: a counter that steps with each, and what to deposit.
    pub market: (u8, crate::marketsend::Deposit),
    /// A nano program to cast: a counter that steps with each, and the program's id.
    pub cast: (u8, u32),
    /// An item to move: a counter that steps with each, the place it is in and the place it goes to.
    pub mv: (u8, u32, u32),
    /// An item to destroy: a counter that steps with each and the item's place.
    pub delete: (u8, u32),
    /// A backpack item used on another (a tradeskill combine): a counter that steps with each, the item and the one it went on.
    pub combine: (u8, u32, u32),
    /// Two backpack stacks to make one: a counter that steps with each, the stack that stays and the one that goes into it.
    pub join: (u8, u32, u32),
    /// A backpack stack to split: a counter that steps with each, the stack's place and how many to take off it.
    pub split: (u8, u32, u32),
    /// The same two inside a bag of one's own: a counter, the bag's handle, then the two places, or the place and
    /// the count.
    pub bag_join: (u8, u32, u32, u32),
    pub bag_split: (u8, u32, u32, u32),
    /// An item of a container window to destroy: a counter, the container's handle, the item's place, and its low
    /// and high template as the question showed it.
    pub bag_delete: (u8, u32, u32, u32, u32),
    /// An item of one's own backpack used where it is: a counter, the bag's handle and the item's place.
    pub bag_use: (u8, u32, u32),
    /// Follow the target (a counter that steps with each `/follow`).
    pub follow: u8,
    /// Say what is known of the target (a counter that steps with each `/inspect`).
    pub inspect: u8,
    /// Target the character itself (a counter that steps with each `/selectself`).
    pub select_self: u8,
    /// A test script's target: counted, and the character's id.
    pub select_id: (u8, u32),
    /// A running nano to cancel: a counter that steps with each and the nano's id.
    pub cancel: (u8, u32),
    /// The teleport target window's answer: a counter that steps with each, and the row picked (its number, playfield and
    /// identity) or none.
    pub grid: (u8, crate::teleport::Answer),
    /// What the battlestation's signup terminal asks: a counter that steps with each, and the request.
    pub signup: (u8, crate::signup::Ask),
    /// What the city controller's window asks for: a counter that steps with each, and the command.
    pub city: (u8, crate::cityterminal::Command),
    /// A perk rank to train or untrain: a counter that steps with each, the rank and whether to train it.
    pub train_perk: (u8, u32, bool),
    /// A command to the pets (`/pet`): a counter that steps with each, and the `PetCommand` number.
    pub pet: (u8, u32),
    /// `/duel`: counted, and what (0 challenge the target, 1 accept, 2 reject, 3 stop, 4 draw).
    pub duel: (u8, u32),
    /// `/petduel`: counted, and what (0 challenge the target, 1 accept, 2 reject, 3 stop).
    pub pet_duel: (u8, u32),
    /// How far characters are drawn (0: all), from the settings.
    pub char_distance: f32,
    /// The frame's view: the characters outside it are not skinned and sent (`sight.rs`). None before the first frame.
    pub view: Option<crate::sight::View>,
    /// Take everything from a corpse when it opens (a setting).
    pub auto_loot: bool,
    /// An item to take from the open container: a counter that steps with each, the container's handle and the item's place.
    pub take: (u8, u32, u32),
    /// An inventory item to put in the open container: a counter that steps with each, the container's identity and the item's place.
    pub put: (u8, u32, u32, u32),
    /// An item of one own backpack to put into another: a counter that steps with each, the handle of the backpack it
    /// is in, its place there and the other backpack's identity.
    pub across: (u8, u32, u32, u32, u32),
}

/// The sheets of the lightning's bolt and flashes (`newsun_frame01.png`, `dustcloud.png`).
const BOLT_SHEET: u16 = 0xb100;
const CLOUD_SHEET: u16 = 0xb101;

/// The overlay to draw and where the player's character is (the view
/// follows it).
#[derive(Default)]
pub struct Update {
    /// A new playfield to replace the one drawn (zoning).
    pub scene: Option<Model>,
    /// The scene is the playfield the character is in already, drawn again (a city's houses came): no new camera.
    pub keep_camera: bool,
    /// With a new playfield: its rooms when it is an interior (`Some(None)` when it has none), for the camera's attractors and
    /// the rooms' parts.
    pub interior: Option<Option<std::sync::Arc<crate::interior::Interior>>>,
    /// Which rooms the character can see into (one flag a room), when that changes.
    pub rooms_shown: Option<Vec<bool>>,
    /// The server put the character somewhere else in the playfield it is in (a teleport and the playfield's message
    /// again, as when it comes back to life): a new camera behind it, as for a playfield entered.
    pub new_camera: bool,
    pub model: Model,
    /// The player's own character, drawn separately so it can move smoothly between updates, and its speed
    /// (units a second, server coordinates) for the prediction.
    pub own_model: Model,
    pub own_velocity: [f32; 3],
    /// How fast the turn keys turn the character (radians a second, the way the heading grows), for the same prediction.
    pub own_turn: f32,
    /// Whether the mouse's steering turns the character now (not dead, stunned or in a stopped playfield): while it
    /// does, the window draws the body and the camera at the heading the mouse has steered to, between updates.
    pub own_steerable: bool,
    /// When the character was at `own`: the network thread's step that put it there (none: as the update arrives).
    pub own_time: Option<std::time::Instant>,
    /// The ground under the character while it is in the air: the window carries its height on between updates
    /// (`own_velocity`'s second number is how fast it rises), and a fall not through this.
    pub own_floor: Option<f32>,
    /// The characters' meshes, for their blob shadows (`blobshadow.rs`).
    pub casters: Vec<crate::blobshadow::Caster>,
    /// Which of `model`'s parts are which character's (by entity id), for the effects that tint a body (`Scene::set_tints`).
    pub character_parts: Vec<(u32, std::ops::Range<usize>)>,
    /// New cells of the map (fog of war), and the people about (for its dots).
    pub map: Option<crate::automap::MapPatch>,
    /// The character's name and stats, when they change.
    pub stats: Option<(String, std::collections::BTreeMap<u32, i64>, std::collections::BTreeMap<u32, crate::derived::Breakdown>)>,
    pub map_dots: Vec<([f32; 2], crate::automap::DotKind)>,
    /// The characters on the playfield map (`automap::PfKind`).
    pub pf_dots: Vec<([f32; 2], crate::automap::PfKind)>,
    /// The playfield's Notum Wars tower sites, when the list changes (zoning in, a tower destroyed or planted).
    pub towers: Option<Vec<mao_net::landcontrol::Tower>>,
    /// The playfield's land-control map, when it changes (zoning), and the character's district for the land-control
    /// view (name and level range), when it changes.
    pub land_map: Option<Option<std::sync::Arc<mao_formats::landcontrolmap::LandControlMap>>>,
    pub lc_district: Option<Option<(String, i32, i32)>>,
    /// The names to float over the characters and creatures near (Z-up position over the head).
    pub nameplates: Vec<crate::nametag::Tag>,
    /// The fight lines' floating texts (`ui::CombatText`): the character's place (Z up), the text, its colour (ARGB) and
    /// whether the character is one's own.
    pub combat_texts: Vec<([f32; 3], String, u32, bool)>,
    /// Who is under running nano programs: the character's id (0 for the player's own), whether it is the character itself, the feet
    /// (Z-up), its heading, the body (breed, sex, fatness) when known, and each program with its running effect. The whole list when it is given
    /// (an update without one leaves the last in place).
    pub auras: Option<Vec<(u32, bool, [f32; 3], f32, Option<(i32, i32, i32)>, Vec<(u32, mao_formats::gfx::Visual)>)>>,
    /// Cast effects to start: the caster, its cast template and the cast's length.
    pub bursts: Option<Vec<crate::effects::CastShow>>,
    /// Spells in flight and landing: the tracer's and the hit effect's spirals.
    pub shots: Option<Vec<crate::effects::Shot>>,
    /// Flare effects made alone at a place (Z up), as a sprung mine's blast (template 2100).
    pub flares: Vec<([f32; 3], mao_formats::gfx::Flare)>,
    /// Tracers made between two bodies' attach points (the tower sites' lightning).
    pub bolts: Vec<crate::effects::Bolt>,
    /// Kind-1006 flares made alone at a place (Z up), their colour already set: the flash of a character switched to fly mode
    /// (template 2000, FUN_1006e4f8).
    pub flare1s: Vec<([f32; 3], mao_formats::gfx::Flare1)>,
    /// Whole effects at a place (Z up), each by a number of its own: the effect scripts' meshes' universal effects, as
    /// the orbital strike. The effect itself comes the first time; after that only where it is now (and how its object is
    /// turned: its frame's x and z axes, Z up); `placed_gone` are those whose object has ended.
    pub placed: Vec<(u64, [f32; 3], [[f32; 3]; 2], Option<mao_formats::gfx::Visual>)>,
    pub placed_gone: Vec<u64>,
    /// The lightning's strikes to light (server coordinates, Y up) and their seeds (`lightning.rs`).
    pub strikes: Vec<([f32; 3], u32)>,
    /// With a new playfield: the feet of its waterfalls (server coordinates, Y up) and the fall effect (gfx 0x30d6) drawn at each,
    /// as Gamecode's FUN_100afc4c makes it from the environment's effect 2 (`liquid::fall_effects`); none for a playfield without.
    pub falls: Option<(Vec<[f32; 3]>, Option<mao_formats::gfx::Visual>)>,
    /// With a new playfield: its statels' own effects (`crate::statel_effects`: a campfire's fire, a chimney's smoke, a
    /// lamp's halo), each effect with the places it burns at (the viewer's world, Z up).
    pub statel_effects: Option<Vec<(mao_formats::gfx::Visual, Vec<crate::effects::Stand>)>>,
    /// With a new playfield: its lamps for the client's own lighting (`crate::lamps`).
    pub lamps: Option<Vec<mao_render::PointLight>>,
    /// The eye's jolts from strikes near (the quake's kick, `Quake::jolt`).
    pub jolts: Vec<f32>,
    /// The characters' landings (server coordinates, Y up): the environment's effect 0x2c at each (`Sky::landing`).
    pub landings: Vec<[f32; 3]>,
    /// The rounds guns fired (`gunfire`): the frame finds their ends on the posed bodies and draws them.
    pub gun_fired: Vec<crate::gunfire::Fired>,
    /// The melee energy weapons' hits (`blade`): the frame finds their places on the posed bodies and draws their sparks.
    pub blade_struck: Vec<crate::blade::Struck>,
    /// The melee specials' blows, and Dimach's lights as its swings start (who swings, and a number of its own): the
    /// frame places the blows on the posed bodies and draws the lights on the hands (`specials`).
    pub special_struck: Vec<crate::specials::Struck>,
    pub special_charged: Vec<(u32, u32)>,
    /// The effect scripts' visuals and lights this frame (`fxs::visuals`): the sky.
    pub sky_frame: Option<crate::fxs::visuals::Frame>,
    /// What the server said of the specials' recharge (skill stat, seconds; 0 = ready).
    pub special_cooldowns: Vec<(u32, f32)>,
    /// The ground (and how far the server's heights sit above it), to keep the camera above it.
    pub ground: Option<(std::sync::Arc<mao_formats::terrain::Terrain>, f32)>,
    /// The zones' surfaces (server coordinates), for the camera's lines of sight.
    pub zones: Option<std::sync::Arc<mao_formats::zones::Zones>>,
    /// The playfield's collision (Z up): the camera's lines of sight where the playfield has no zone surfaces (the props' meshes
    /// then).
    pub collision: Option<std::sync::Arc<mao_formats::collision::Collision>>,
    pub own: Option<[f32; 3]>,
    /// The area's environment where the character stands (light and fog), and the day's intensity.
    pub environment: Option<crate::environment::Environment>,
    pub daylight: Option<f32>,
    /// The playfield's name, when it changes.
    pub location: Option<String>,
    /// The labels over the world (Z-up positions), when they change.
    pub labels: Option<Vec<([f32; 3], String)>>,
    /// What can be clicked in the world: ids and Z-up positions.
    pub pickables: Option<Vec<crate::picking::Pickable>>,
    /// Pages for the info view (what T says of the target).
    pub info_urls: Vec<String>,
    /// The shop trade's changes (the server's echoes).
    pub shop_changes: Vec<crate::shop::Change>,
    /// What the server said in NPC chats (`npcchat.rs`).
    pub npc_chat: Vec<crate::npcchat::Event>,
    /// What the server sent for the mission journal (missions, a zoning), in its order, and the missions it dropped.
    pub mission_log: Vec<crate::missionlog::Arrived>,
    pub missions_removed: Vec<(u32, u32)>,
    /// A web page to open (the market terminal used).
    pub browser: Option<crate::browser::Request>,
    /// Windows to open (a mail terminal or mission booth used).
    pub open_windows: Vec<&'static str>,
    /// A new level's notices set (`notices::IP` ...).
    pub notices: Vec<usize>,
    /// The current target (name and distance), for the target frame.
    pub target: Option<String>,
    /// The selected target's id (`Hud::selected`).
    pub selected: Option<u32>,
    /// The same target for the original's target frame: name, health, distance and what it is.
    pub target_bars: Option<Vec<crate::ui::TargetBar>>,
    /// The character's items, when they arrive.
    pub gear: Option<Vec<crate::gear::GearItem>>,
    /// Whether one's own character flies (fly mode: the fly spell of a program, of something worn or of the server's list),
    /// when it changes.
    pub flying: Option<bool>,
    /// An inspected character's name and worn items.
    pub inspected: Option<(String, Vec<crate::gear::GearItem>)>,
    /// New lines for the chat window.
    pub chat_lines: Vec<crate::chatwindow::Line>,
    /// The friends list, when it changes.
    pub friends: Option<Vec<crate::friends::Friend>>,
    /// The character's nano programs, when they arrive.
    pub programs: Option<Vec<crate::nanoprograms::Program>>,
    /// The character's perk actions, when they or their locks change.
    pub perk_actions: Option<Vec<crate::actions::PerkAction>>,
    /// The duel messages that came: what (0 a challenge, 1 accepted, 2 refused, 3 stopped, 4 a draw offered), the flag
    /// and the other character's name.
    pub duel: Vec<(u32, u32, String)>,
    /// The special attacks the server listed for the character, when it lists them (the Action window).
    pub specials: Option<Vec<crate::actions::Special>>,
    /// The perk records and the owned ranks, when the ranks change.
    pub perk_list: Option<crate::perks::PerkState>,
    /// The containers (corpses, chests, the bank, ...) the character has open, when that changes.
    pub loot: Option<Vec<crate::loot::LootView>>,
    /// One's own open backpacks, when one opens or its contents change.
    pub bags: Option<Vec<crate::loot::LootView>>,
    /// The running nano programs, when the list changes (the NCU window).
    pub nanos: Option<Vec<crate::ncu::NanoInfo>>,
    /// The nanos running on the selected target and on the fight target (each `None` without one), when either
    /// changes (the target NCU windows).
    pub target_nanos: Option<[Option<Vec<crate::ncu::NanoInfo>>; 2]>,
    /// The way the character faces (radians about the vertical, 0 along +Z of the server's world).
    pub heading: Option<f32>,
    /// The travel list the server sent for this playfield, when it arrives.
    pub destinations: Option<mao_net::destinations::DestinationList>,
    /// The missions a booth offered, when it answers.
    pub missions: Option<Vec<crate::mission::Offer>>,
    /// A message for the mission window's status line.
    pub mission_status: Option<String>,
    /// A mission was accepted (the request is sent): the mission window goes.
    pub mission_accepted: bool,
    /// The inbox's message count when the server reports it.
    pub mail_count: Option<usize>,
    /// The inbox's entries, an opened mail and a flag change, when the server sends them.
    pub mail_entries: Option<Vec<mao_net::mail::Entry>>,
    pub mail_opened: Option<crate::mailbox::Opened>,
    pub mail_flags: Option<(u32, u32)>,
    /// The places a grid exit leads to, when the server sends them (the teleport target window's rows).
    pub teleport: Option<Vec<crate::teleport::Row>>,
    /// The server's word on the character's place in the battlestation's queue (the signup terminal's window).
    pub queue_place: Option<i32>,
    /// The laser tags of the server's list (the laser target window's rows).
    pub laser_tags: Option<Vec<mao_net::notum::LaserTag>>,
    /// The battlestation's messages, in their order.
    pub battle: Vec<crate::battlestation::Event>,
    /// The answer to a tower item's checklist: the flags of what failed.
    pub checklist: Option<u32>,
    /// The city controller's session as it opens or changes (`Some(None)`: it ended).
    pub city: Option<Option<crate::cityterminal::Session>>,
    /// The city's houses, the backpack's building items and the zones, for the controller's map, when the houses or
    /// the inventory change while the session is open.
    pub city_map: Option<crate::citymap::Data>,
    /// A shop the server opened (stock).
    pub shop: Option<crate::shop::ShopState>,
}

/// Something that changes while the window is open: models to draw over the
/// scene (the latest one is shown) and where to start looking.
pub struct Live {
    pub overlays: std::sync::mpsc::Receiver<Update>,
    /// The thread that sends them, the game's connection: when its channel closes, how it ended tells a logout from a
    /// failure of this client's. None for a picture that moves with no server behind it.
    pub connection: Option<std::thread::JoinHandle<()>>,
    /// Where the arrow keys' state goes.
    pub input: std::sync::mpsc::Sender<Input>,
    /// Mail commands (send, check the inbox).
    pub mail: std::sync::mpsc::Sender<crate::mailbox::MailCommand>,
    /// Shop commands (buy, close).
    pub shop: std::sync::mpsc::Sender<crate::shop::ShopCommand>,
    /// NPC chat commands (answer, describe, close).
    pub npc_chat: std::sync::mpsc::Sender<crate::npcchat::Command>,
    /// Mission journal commands (delete).
    pub mission_log: std::sync::mpsc::Sender<crate::missionlog::Command>,
    /// The view point (Z-up), if known.
    pub focus: Option<[f32; 3]>,
    /// The starting distance from it.
    pub distance: f32,
}

/// Renders the model once to `out`.
/// `MAO_CAMERA=x,y,z,distance,yaw,pitch` overrides the fitted camera; `MAO_CAMERA=print` says the fitted one.
fn camera_override(camera: &mut Camera) {
    let Ok(text) = std::env::var("MAO_CAMERA") else { return };
    if text == "print" {
        eprintln!("camera: target {:?} distance {} yaw {} pitch {}", camera.target, camera.distance, camera.yaw, camera.pitch);
    }
    let v: Vec<f32> = text.split(',').filter_map(|n| n.trim().parse().ok()).collect();
    if let [x, y, z, distance, yaw, pitch] = v[..] {
        *camera = Camera { target: mao_render::glam::Vec3::new(x, y, z), distance, yaw, pitch, half_height: None, up: None };
    }
}

pub fn headless(model: &Model, textures: &Textures, out: &str) -> Result<(), String> {
    headless_with(model, textures, out, None)
}

/// Puts the sprite sheets the particles are cut from on the card (once each; a sheet that cannot be read is not asked for again).
pub(crate) fn load_sprites(renderer: &mut Renderer, gpu: &Gpu, textures: &Textures, particles: &[mao_render::Particle], tried: &mut std::collections::HashSet<u16>) {
    for p in particles {
        if p.sprite == mao_render::NO_SPRITE || renderer.has_sprite(p.sprite) || !tried.insert(p.sprite) {
            continue;
        }
        if let Some(texture) = mao_formats::gfx::material(p.sprite as i32).and_then(|(name, ..)| textures.sheet(name)) {
            renderer.add_sprite(gpu, p.sprite, &texture);
        }
    }
}

/// [`headless`] with the interface painted over the image: the heads-up
/// display and, when the flag is set, the options window.
pub fn headless_with(model: &Model, textures: &Textures, out: &str, ui: Option<(&Hud, bool)>) -> Result<(), String> {
    headless_on(model, textures, out, ui, &[], false)
}

/// [`headless_with`] for a scene that is one posed body at the origin: `attractors` are its attractors' frames (the server's
/// frame), where `MAO_AURA`'s effect meshes at attach points 2000–2023 are held; `atrox`, whether the body is an Atrox's (the
/// hoverbike circles have Atrox meshes).
/// Set by the `map` command for a playfield made of rooms: the headless picture is drawn against the dark, as an interior is.
pub static PREVIEW_INTERIOR: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// The area light of that playfield (its environment's ambient, `crate::environment::compute` at the origin), lighting the
/// headless picture as the live view's [`indoor_lighting`] does.
pub static PREVIEW_AMBIENT: std::sync::Mutex<Option<[f32; 3]>> = std::sync::Mutex::new(None);

/// Set by the `creature` command: the headless picture's body is a creature's, so `MAO_AURA`'s rings go by its own frames.
pub static PREVIEW_CREATURE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn headless_on(model: &Model, textures: &Textures, out: &str, ui: Option<(&Hud, bool)>, attractors: &[(String, mao_formats::model::Matrix)], atrox: bool) -> Result<(), String> {
    let gpu = Gpu::headless()?;
    eprintln!("adapter: {:?}", gpu.adapter.get_info());
    let mut renderer = Renderer::new(&gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
    liquid_textures(&mut renderer, &gpu, textures);
    // `MAO_RENDER_SCALE=0.67` draws at that share of the image and upscales it with FSR 1.
    if let Some(s) = std::env::var("MAO_RENDER_SCALE").ok().and_then(|v| v.parse().ok()) {
        renderer.render_scale = s;
    }
    // `MAO_AA=off|msaa|taa`: the anti-aliasing (a still picture with TAA has no history: it is one jittered frame).
    if let Some(a) = std::env::var("MAO_AA").ok().and_then(|v| mao_render::Antialiasing::from_name(&v)) {
        renderer.antialiasing = a;
    }
    // `MAO_WATER=original|modern`, `MAO_SMOKE=original|modern`: the water's and the smoke's look (modern without).
    if let Some(m) = std::env::var("MAO_WATER").ok().and_then(|v| crate::settings::modern_look(&v)) {
        renderer.modern_water = m;
    }
    if let Some(m) = std::env::var("MAO_SMOKE").ok().and_then(|v| crate::settings::modern_look(&v)) {
        renderer.modern_vapour = m;
    }
    // `MAO_LIGHTING=original|modern`: the lamps' light (modern without)
    if let Some(m) = std::env::var("MAO_LIGHTING").ok().and_then(|v| crate::settings::modern_look(&v)) {
        renderer.modern_lighting = m;
    }
    // `MAO_UNDERWATER=original|modern`: the look under water (modern without)
    if let Some(m) = std::env::var("MAO_UNDERWATER").ok().and_then(|v| crate::settings::modern_look(&v)) {
        renderer.modern_underwater = m;
    }
    // `MAO_BLOOM=original|modern`: bright light's glow and the eye's adaptation (modern without; one picture is one frame, so
    // the eye is fully adapted to it)
    renderer.modern_bloom = std::env::var("MAO_BLOOM").ok().and_then(|v| crate::settings::modern_look(&v)).unwrap_or(true);
    // `MAO_EFFECT_LIGHTS=original|modern`: the glowing effects' light on what is round them (modern without)
    renderer.modern_effect_lights = std::env::var("MAO_EFFECT_LIGHTS").ok().and_then(|v| crate::settings::modern_look(&v)).unwrap_or(true);
    // `MAO_AO=original|modern`: the ambient occlusion's shading in corners and under things (modern without)
    renderer.modern_ao = std::env::var("MAO_AO").ok().and_then(|v| crate::settings::modern_look(&v)).unwrap_or(true);
    // `MAO_LIQUIDS=original|modern`: the lava, the toxic liquid and the ice (modern without)
    renderer.modern_liquids = std::env::var("MAO_LIQUIDS").ok().and_then(|v| crate::settings::modern_look(&v)).unwrap_or(true);
    // `MAO_FOG=original|modern`: the client's volumetric fog and light shafts (modern without; `MAO_FOG_SCALE` thickens it,
    // `MAO_FOG_DEBUG=1` shows its light alone, `=2` its walk's length; `MAO_FOG_FORWARD=<g>` and `MAO_FOG_SKY=<share>` tune
    // how much it lights towards the sun and by the sky)
    renderer.modern_fog = std::env::var("MAO_FOG").ok().and_then(|v| crate::settings::modern_look(&v)).unwrap_or(true);
    let decoding = std::time::Instant::now();
    textures.prefetch(model);
    profile!("[profile] textures decoded in {:?}", decoding.elapsed());
    let uploading = std::time::Instant::now();
    let mut scene = renderer.upload(&gpu, model, &mut |k, i| textures.get_for_upload(k, i));
    profile!("[profile] scene upload {:?} ({} parts)", uploading.elapsed(), model.parts.len());
    if PREVIEW_INTERIOR.load(std::sync::atomic::Ordering::Relaxed) {
        scene.sky = mao_render::DARK_SKY;
        scene.daylight = 1.0;
        scene.interior = true;
        scene.lighting = Some(indoor_lighting(None));
        // (`MAO_INDOOR_AMBIENT=<r,g,b>`: the effect scripts' ambient light a live frame would give, 0..1 a channel)
        if let Ok(v) = std::env::var("MAO_INDOOR_AMBIENT") {
            if let [r, g, b] = v.split(',').filter_map(|n| n.trim().parse::<f32>().ok()).collect::<Vec<_>>()[..] {
                scene.lighting = Some(([r, g, b], [0.0; 3]));
            }
        }
        scene.ambient = PREVIEW_AMBIENT.lock().unwrap_or_else(|e| e.into_inner()).unwrap_or([0.0; 3]);
    }
    scene.lights = crate::PREVIEW_LAMPS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    // (`MAO_LAMP_GAIN=<times>`: the lamps that much stronger, to see where they reach)
    if let Some(g) = std::env::var("MAO_LAMP_GAIN").ok().and_then(|v| v.parse::<f32>().ok()) {
        scene.lights.iter_mut().for_each(|l| l.strength *= g);
    }
    if !scene.lights.is_empty() {
        eprintln!("{} lamps", scene.lights.len());
        // (`MAO_LAMPS_LIST=1`: each lamp's place, reach and colour)
        if std::env::var_os("MAO_LAMPS_LIST").is_some() {
            for l in &scene.lights {
                eprintln!("lamp at {:.1?} reach {:.1} colour {:.2?}", l.at.to_array(), l.reach, l.colour);
            }
        }
    }
    // `MAO_BOLT=<effect id>` (with `MAO_GFX=<gfxtweak.bin>`, `MAO_BOLT_ENDS=x,y,z,x,y,z` for its two ends, Z up, and
    // `MAO_AURA_TIME=seconds`): a tracer effect between two points, for pictures of it (70002 is the tower sites' lightning).
    if let (Ok(id), Ok(file)) = (std::env::var("MAO_BOLT"), std::env::var("MAO_GFX")) {
        let gfx = std::fs::read(&file).ok().and_then(|d| mao_formats::gfx::Gfx::parse(&d).ok());
        let ends: Vec<f32> = std::env::var("MAO_BOLT_ENDS").unwrap_or_default().split(',').filter_map(|n| n.trim().parse().ok()).collect();
        let time: f32 = std::env::var("MAO_AURA_TIME").ok().and_then(|t| t.parse().ok()).unwrap_or(0.8);
        if let (Some(visual), &[a, b, c, d, e, f]) = (gfx.and_then(|g| g.visual(id.parse().unwrap_or(0))), ends.as_slice()) {
            let shot = crate::effects::Shot { from: [a, b, c], to: [d, e, f], tracer: Some(visual), hit: None };
            let shells = shot.shells(time, [0.0; 3]);
            eprintln!("bolt: {} shells, lasting {:.1} s", shells.len(), shot.lasts());
            scene.shells.extend(shells);
        }
    }
    // `MAO_AURA=<effect id>` (with `MAO_GFX=<gfxtweak.bin>`, `MAO_AURA_AT=x,y,z` for the feet, `MAO_AURA_TIME=seconds`): the running
    // effect of a nano program round that point, for pictures of it.
    if let (Ok(id), Ok(file)) = (std::env::var("MAO_AURA"), std::env::var("MAO_GFX")) {
        let gfx = std::fs::read(&file).ok().and_then(|d| mao_formats::gfx::Gfx::parse(&d).ok());
        let at: Vec<f32> = std::env::var("MAO_AURA_AT").unwrap_or_default().split(',').filter_map(|n| n.trim().parse().ok()).collect();
        let feet = if let [x, y, z] = at[..] { [x, y, z] } else { [0.0, 0.0, 0.0] };
        let time: f32 = std::env::var("MAO_AURA_TIME").ok().and_then(|t| t.parse().ok()).unwrap_or(0.8);
        // (`MAO_AURA=a,b,c`: the first effect with the rings of the others too, each a tenth of a second behind the one
        // before, as a body with several programs running shows them)
        let mut ids = id.split(',').filter_map(|i| i.trim().parse::<i32>().ok());
        let others: Vec<i32> = ids.clone().skip(1).collect();
        let first = ids.next().unwrap_or(0);
        if let Some((gfx, visual)) = gfx.and_then(|g| Some((g.visual(first)?, g))).map(|(v, g)| (g, v)) {
            // (a creature's body carries the rings on its own frames and round itself, as the live view's
            // `running_programs` has it: the points are the posed parts' vertices, Z up)
            let frame = |attach: i32| crate::effects::Locator::named(attach, attractors);
            let points: Vec<[f32; 3]> = model
                .parts
                .iter()
                .flat_map(|p| {
                    p.vertices.iter().map(|v| {
                        let (m, q) = (&p.world, v.position);
                        let at = [0, 1, 2].map(|k| q[0] * m[k] + q[1] * m[4 + k] + q[2] * m[8 + k] + m[12 + k]);
                        [at[0], at[2], at[1]]
                    })
                })
                .collect();
            let creature = PREVIEW_CREATURE.load(std::sync::atomic::Ordering::Relaxed);
            let frames: crate::effects::RingFrames = creature.then(|| crate::effects::CreatureRings { bone: &frame, fit: crate::effects::BodyFit::of(&points, feet, 0.0) });
            let place = |attach: i32| crate::effects::body_place(attach, attractors, feet);
            scene.particles = crate::effects::pulse_particles_on(&visual, feet, 0.0, time, None, &place, frames);
            for (k, other) in others.iter().enumerate() {
                if let Some(v) = gfx.visual(*other) {
                    scene.particles.extend(crate::effects::pulse_particles_on(&v, feet, 0.0, (time - 0.1 * (k + 1) as f32).max(0.0), None, &place, frames));
                }
            }
            eprintln!("aura: {} sparks", scene.particles.len());
            // (and its effect meshes, their textures made sheets from 0xa000)
            let mut sheets: std::collections::HashMap<(u32, u32), u16> = std::collections::HashMap::new();
            let eye = {
                let mut c = Camera::fit(&scene);
                camera_override(&mut c);
                let e = c.eye();
                [e.x, e.y, e.z]
            };
            let mut held = crate::effects::visual_meshes(&visual, crate::effects::Locator::feet(feet, 0.0), time, &|attach| crate::effects::Locator::attractor(attach, attractors));
            // (and the wrecks it leaves, stood at the feet)
            held.extend(crate::effects::visual_wrecks(&visual).into_iter().filter_map(|(w, start)| Some((w.as_mesh()?, crate::effects::Locator::feet(feet, 0.0), time - start))));
            eprintln!("aura: {} meshes", held.len());
            for (m, at, t) in held {
                let Some(model) = m.mesh_file(atrox).and_then(|name| textures.mesh_named(name)) else { continue };
                for part in &model.parts {
                    let Some(&key) = part.material.textures.first() else { continue };
                    if !sheets.contains_key(&key) {
                        let id = 0xa000 + sheets.len() as u16;
                        if let Some(texture) = textures.get(key.0, key.1) {
                            renderer.add_sprite(&gpu, id, &texture);
                        }
                        sheets.insert(key, id);
                    }
                }
                scene.shells.extend(crate::effects::effect_mesh_shells(&m, &model, &|k, i| sheets.get(&(k, i)).copied().unwrap_or(mao_render::NO_SPRITE), &at, Some(eye), t));
            }
            scene.shells.extend(crate::effects::visual_ground_shells(&visual, feet, time, &|_, _| None));
            // (a highlight tints the body itself: every part of the picture's model here)
            if let Some([a, r, g, b]) = crate::effects::visual_highlights(&visual, time).last().and_then(|(h, t)| h.at(*t, None)) {
                eprintln!("aura: highlight alpha {a:.2}, glow {:.2?}", [r, g, b]);
                scene.tint_all(&gpu, [r, g, b, a]);
            }
            // (its rocks, over a level ground at the feet)
            for (r, from, t) in crate::effects::visual_rocks(&visual, feet, time) {
                for rock in crate::effects::vulcan_rocks(&r, from, t, 7, &|_, _| None) {
                    let Some(model) = textures.mesh_named(rock.mesh) else { continue };
                    for part in &model.parts {
                        let Some(&key) = part.material.textures.first() else { continue };
                        if !sheets.contains_key(&key) {
                            let id = 0xa000 + sheets.len() as u16;
                            if let Some(texture) = textures.get(key.0, key.1) {
                                renderer.add_sprite(&gpu, id, &texture);
                            }
                            sheets.insert(key, id);
                        }
                    }
                    scene.shells.extend(crate::effects::rock_shells(&rock, &model, &|k, i| sheets.get(&(k, i)).copied().unwrap_or(mao_render::NO_SPRITE)));
                }
            }
            // (its trails, run at thirty frames a second up to the time, the body moving along +y at `MAO_RIDE_SPEED` units a
            // second, 0 by default)
            let speed: f32 = std::env::var("MAO_RIDE_SPEED").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0);
            let mut trails: Vec<crate::effects::TrailState> = Vec::new();
            let mut last = Vec::new();
            for frame in 0..=(time * 30.0) as i32 {
                let t = frame as f32 / 30.0;
                let shift = [0.0, speed * (t - time), 0.0];
                let moved = |l: crate::effects::Locator| crate::effects::Locator { origin: [l.origin[0] + shift[0], l.origin[1] + shift[1], l.origin[2] + shift[2]], ..l };
                let found = crate::effects::visual_trails(&visual, moved(crate::effects::Locator::feet(feet, 0.0)), t, &|attach| crate::effects::Locator::attractor(attach, attractors).map(moved));
                trails.resize_with(found.len(), Default::default);
                for (state, (trail, place, age)) in trails.iter_mut().zip(&found) {
                    state.step(trail, place, *age, t, [0.0, 1.0, 0.0]);
                }
                last = found;
            }
            for (state, (trail, _, _)) in trails.iter().zip(&last) {
                scene.shells.extend(state.shells(trail));
            }
            // (and the shells over the body itself, a shield's: of the posed parts as the live view's `running_programs`
            // has them from the body's caster)
            let stood = model.instances.first().map_or(mao_formats::model::IDENTITY, |i| i.1);
            let caster = crate::blobshadow::Caster::new(&model.parts, &stood, false, 0);
            scene.shells.extend(crate::effects::visual_shells(&visual, &caster.surface, feet, 0.0, time));
            if std::env::var_os("MAO_AURA_NORMALS").is_some() {
                let text = format!("{visual:?}");
                eprintln!("aura: timing {:?}; {}", crate::effects::pulse_timing(&visual), &text[..text.len().min(1800)]);
                // (how the body's normals lie: by each triangle's own facing, and away from the body's middle)
                let s = caster.surface.surface();
                let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
                let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
                let n = s.positions.len().max(1) as f32;
                let middle = [0, 1, 2].map(|k| s.positions.iter().map(|p| p[k]).sum::<f32>() / n);
                let away = s.positions.iter().zip(&s.normals).filter(|(p, nrm)| dot(sub(**p, middle), **nrm) > 0.0).count();
                let (mut with, mut against, mut none) = (0, 0, 0);
                for t in s.indices.chunks_exact(3) {
                    let [a, b, c] = [t[0] as usize, t[1] as usize, t[2] as usize];
                    let (e1, e2) = (sub(s.positions[b], s.positions[a]), sub(s.positions[c], s.positions[a]));
                    let face = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
                    for i in [a, b, c] {
                        let d = dot(face, s.normals[i]);
                        if d > 0.0 { with += 1 } else if d < 0.0 { against += 1 } else { none += 1 }
                    }
                }
                eprintln!("aura: {} body points, {away} with normals away from the middle; by the triangles' facing {with} with, {against} against, {none} neither", s.positions.len());
            }
            eprintln!("aura: {} shells", scene.shells.len());
            for shell in &scene.shells {
                let (lo, hi) = shell.vertices.iter().fold(([f32::MAX; 3], [f32::MIN; 3]), |(lo, hi), v| ([0, 1, 2].map(|k| lo[k].min(v.position[k])), [0, 1, 2].map(|k| hi[k].max(v.position[k]))));
                eprintln!("  shell of {} vertices from {lo:.2?} to {hi:.2?}, alpha {:.2}", shell.vertices.len(), shell.vertices.first().map_or(0.0, |v| v.colour[3]));
            }
        }
    }
    // `MAO_GUNSHOT=<stat 420 kind>[,miss|crit]` (with `MAO_GUNSHOT_TO=x,y,z` for the target's feet, Z up, `MAO_AURA_TIME` for
    // the round's age and `MAO_GUNSHOT_HAND=left`): a gun's round (`gunfire`) from the fire point among the body's frames.
    // A kind of 0 with `MAO_GUNSHOT_DAMAGE=<stat 436>` is a creature's own weapon of that damage type (`MAO_GUNSHOT_TOP`
    // the body's height, for one with neither hands nor a head).
    if let Ok(text) = std::env::var("MAO_GUNSHOT") {
        let mut words = text.split(',');
        let kind = words.next().and_then(|k| k.trim().parse().ok()).unwrap_or(2);
        let (hit, amount) = match words.next() {
            Some("miss") => (0, 0),
            Some("crit") => (4, 100),
            _ => (3, 100),
        };
        let to: Vec<f32> = std::env::var("MAO_GUNSHOT_TO").unwrap_or_default().split(',').filter_map(|n| n.trim().parse().ok()).collect();
        let to = if let [x, y, z] = to[..] { [x, y, z] } else { [0.0, 10.0, 0.0] };
        let age: f32 = std::env::var("MAO_AURA_TIME").ok().and_then(|t| t.parse().ok()).unwrap_or(0.02);
        let slot = if std::env::var("MAO_GUNSHOT_HAND").is_ok_and(|h| h == "left") { 8 } else { 6 };
        let damage = std::env::var("MAO_GUNSHOT_DAMAGE").ok().and_then(|d| d.trim().parse().ok());
        let top: f32 = std::env::var("MAO_GUNSHOT_TOP").ok().and_then(|t| t.parse().ok()).unwrap_or(0.0);
        // (`MAO_GUNSHOT_NANO=<stat 436>`: a nano deck's cast in that damage type's colour instead)
        let cast = std::env::var("MAO_GUNSHOT_NANO").ok().and_then(|d| d.trim().parse().ok()).map(|d| crate::gunfire::cast(1, (2, Some(to)), slot, crate::blade::colour_of(d), hit, amount, 7));
        // (`MAO_SPECIAL=<the special's stat>` and `MAO_GUNSHOT_ROUND=<n>`: the round as that special's, the nth of its swing)
        let special = std::env::var("MAO_SPECIAL").ok().and_then(|s| s.trim().parse().ok()).and_then(crate::specials::Special::of_stat);
        let round: u8 = std::env::var("MAO_GUNSHOT_ROUND").ok().and_then(|r| r.trim().parse().ok()).unwrap_or(0);
        let shot = cast.or_else(|| crate::gunfire::fired(1, (2, Some(to)), slot, (Some(kind), damage), hit, amount, 7 + round as u32))
            .map(|f| f.of_special(special, round))
            .and_then(|f| crate::gunfire::resolve(&f, Some(crate::gunfire::End { frames: attractors, at: [0.0; 3], top, reach: 0.0 }), Some(crate::gunfire::End { frames: &[], at: to, top: 0.0, reach: 0.0 }), 0.0));
        match shot {
            Some(shot) => {
                let sprites = shot.particles(age, crate::gunfire::Parts { flash: true, tracer: true });
                eprintln!("gunshot: from {:.2?} to {:.2?}, {} sprites at {age} s", shot.from, shot.to, sprites.len());
                scene.particles.extend(sprites);
            }
            None => eprintln!("gunshot: no round (kind {kind} is no gun's, the body has no point to fire from, or a creature's target is at hand)"),
        }
    }
    // The blades of light among the body's frames (`blade`): each one's glow, and the arc of the swing the body was posed
    // through (`net::gunshot_preview`). `MAO_BLADE_HIT=<age>[,crit]` (with `MAO_GUNSHOT_TO` for the target's feet): the
    // spark of a hit, in the first blade's colour. `MAO_BLADE_OFF` leaves them all out, for a picture of the mesh alone.
    let held = if std::env::var_os("MAO_BLADE_OFF").is_some() { Vec::new() } else { crate::blade::blades(attractors) };
    if !held.is_empty() {
        let swung = crate::blade::PREVIEW_SWING.lock().unwrap_or_else(|e| e.into_inner()).clone();
        for blade in &held {
            scene.particles.extend(blade.glow(0.0));
            let mut trail = crate::blade::Trail::default();
            let mut last = 0.0;
            for (t, frames) in &swung {
                if let Some(then) = crate::blade::blades(frames).into_iter().find(|b| (b.left, b.index) == (blade.left, blade.index)) {
                    trail.step(*t, then.base, then.tip);
                    last = *t;
                }
            }
            let arc = if blade.swinging && blade.long() >= crate::blade::LEAST_ARC { trail.shell(last, &mao_formats::model::IDENTITY, blade.look.colour) } else { None };
            eprintln!("blade: {} {} from {:.2?} to {:.2?}, {:?}, arc of {} vertices, fastest lately {:.1} m/s", if blade.left { "left" } else { "right" }, blade.index, blade.base, blade.tip, blade.look, arc.as_ref().map_or(0, |a| a.vertices.len()), trail.peak());
            scene.shells.extend(arc);
        }
        if let Ok(text) = std::env::var("MAO_BLADE_HIT") {
            let mut words = text.split(',');
            let age: f32 = words.next().and_then(|a| a.trim().parse().ok()).unwrap_or(0.03);
            let to: Vec<f32> = std::env::var("MAO_GUNSHOT_TO").unwrap_or_default().split(',').filter_map(|n| n.trim().parse().ok()).collect();
            let to = if let [x, y, z] = to[..] { [x, y, z] } else { [0.0, 1.6, 0.0] };
            let hit = crate::blade::Struck { attacker: 1, target: 2, at: Some(to), left: held[0].left, colour: held[0].look.colour, critical: words.next() == Some("crit"), seed: 7 };
            let spark = crate::blade::resolve(&hit, Some(crate::gunfire::End { frames: attractors, at: [0.0; 3], top: 1.8, reach: 0.3 }), Some(crate::gunfire::End { frames: &[], at: to, top: 1.8, reach: 0.35 }));
            if let Some(spark) = spark {
                eprintln!("blade: a hit at {:.2?}", spark.at);
                scene.particles.extend(spark.particles(age));
            }
        }
    }
    // `MAO_STRIKE=<age>` with `MAO_SPECIAL=<a melee special's stat>` (and `MAO_GUNSHOT_TO` for the target's feet): that
    // special's blow on the target (`specials`). `MAO_CHARGE=<age>`: Dimach's light gathering on the body's hands.
    if let (Ok(age), Some(special)) = (std::env::var("MAO_STRIKE"), std::env::var("MAO_SPECIAL").ok().and_then(|s| s.trim().parse().ok()).and_then(crate::specials::Special::of_stat)) {
        let to: Vec<f32> = std::env::var("MAO_GUNSHOT_TO").unwrap_or_default().split(',').filter_map(|n| n.trim().parse().ok()).collect();
        let to = if let [x, y, z] = to[..] { [x, y, z] } else { [0.0, 1.6, 0.0] };
        let left = std::env::var("MAO_GUNSHOT_HAND").is_ok_and(|h| h == "left");
        let colour = crate::blade::blades(attractors).first().map(|b| b.look.colour);
        let told = crate::specials::struck(1, (2, Some(to)), if left { 8 } else { 6 }, special, 100, colour, 7);
        let strike = told.and_then(|s| crate::specials::resolve(&s, Some(crate::gunfire::End { frames: attractors, at: [0.0; 3], top: 1.8, reach: 0.3 }), Some(crate::gunfire::End { frames: &[], at: to, top: 1.8, reach: 0.35 })));
        if let Some(strike) = strike {
            let sprites = strike.particles(age.trim().parse().unwrap_or(0.03));
            eprintln!("special: {special:?} strikes at {:.2?}, {} sprites", strike.at, sprites.len());
            scene.particles.extend(sprites);
        }
    }
    if let Some(age) = std::env::var("MAO_CHARGE").ok().and_then(|a| a.trim().parse().ok()) {
        let sprites = crate::specials::charge(attractors, age, 7);
        eprintln!("special: a light of {} sprites on the hands", sprites.len());
        scene.particles.extend(sprites);
    }
    // `MAO_CAST=<effect id>` (with `MAO_GFX`, `MAO_AURA_AT` for the origin and `MAO_AURA_TIME` for the age): the emitters of a cast, hit or
    // tracer template running (they emit for one second).
    if let (Ok(id), Ok(file)) = (std::env::var("MAO_CAST"), std::env::var("MAO_GFX")) {
        let gfx = std::fs::read(&file).ok().and_then(|d| mao_formats::gfx::Gfx::parse(&d).ok());
        let at: Vec<f32> = std::env::var("MAO_AURA_AT").unwrap_or_default().split(',').filter_map(|n| n.trim().parse().ok()).collect();
        let origin = if let [x, y, z] = at[..] { [x, y, z] } else { [0.0, 0.0, 1.0] };
        let age: f32 = std::env::var("MAO_AURA_TIME").ok().and_then(|t| t.parse().ok()).unwrap_or(0.6);
        if let Some(gfx) = gfx {
            for e in gfx.emitters(id.parse().unwrap_or(0)) {
                scene.particles.extend(crate::effects::emitter_particles(&e, origin, age, 1.0));
            }
            eprintln!("cast: {} particles", scene.particles.len());
        }
    }
    let mut tried = std::collections::HashSet::new();
    load_sprites(&mut renderer, &gpu, textures, &scene.particles, &mut tried);
    // (the shells' sheets too)
    let sheets: Vec<mao_render::Particle> = scene.shells.iter().map(|s| mao_render::Particle { sprite: s.sprite, ..mao_render::Particle::dot([0.0; 3], 0.0, [0.0; 4]) }).collect();
    load_sprites(&mut renderer, &gpu, textures, &sheets, &mut tried);
    // `MAO_DAYLIGHT=<0..1>` sets the day's intensity and `MAO_AREA_FOG=r,g,b,density` an area's fog, for pictures of them.
    if let Some(d) = std::env::var("MAO_DAYLIGHT").ok().and_then(|v| v.parse::<f32>().ok()) {
        scene.daylight = d.clamp(0.0, 1.0);
    }
    if let Some(v) = std::env::var("MAO_AREA_FOG").ok().map(|t| t.split(',').filter_map(|n| n.trim().parse::<f32>().ok()).collect::<Vec<_>>()) {
        if let [r, g, b, density] = v[..] {
            let light = scene.daylight.max(0.5);
            scene.area_fog = Some(([r * light, g * light, b * light], density));
            // (the fog reaches to the far plane: a picture without one gets the default view distance)
            if scene.fog.1 > 1.0e8 {
                scene.fog = fog_for(1800.0);
            }
        }
    }
    // `MAO_PLAYER=x,y,z` (world, Z up) puts a player in the scene: the sun's shadow map is drawn round it.
    if let Some(v) = std::env::var("MAO_PLAYER").ok().map(|t| t.split(',').filter_map(|n| n.trim().parse::<f32>().ok()).collect::<Vec<_>>()) {
        if let [x, y, z] = v[..] {
            scene.player = Some(mao_render::glam::Vec3::new(x, y, z));
        }
    }
    let mut camera = Camera::fit(&scene);
    camera_override(&mut camera);
    // (`MAO_LAMPS_LIST=1`: where each lamp lands in the picture, 0..1 from the top left)
    if std::env::var_os("MAO_LAMPS_LIST").is_some() {
        for l in &scene.lights {
            if let Some(p) = camera.project(l.at, 4.0 / 3.0, scene.radius) {
                eprintln!("lamp at {:.1?} on the picture at {:.2?}", l.at.to_array(), p);
            }
        }
    }
    // (the camera under a liquid: the liquid raised 0.2 and the view fogged in its colour, as the live client has it)
    scene.water_medium = water_medium(camera.eye());
    if let Some(m) = scene.water_medium {
        eprintln!("camera: {:.1} under a water surface", m.surface - camera.eye().z);
        // (the client's own underwater look's silt round the eye, and the breath bubbles of a head at the
        // camera's target, as they stand after five seconds of frames)
        if renderer.modern_underwater {
            let mut water = crate::underwater::Underwater::default();
            let head = camera.target;
            let breathing = water_medium(head).map(|m| (head, m.surface));
            for _ in 0..(5 * 30) {
                water.step(1.0 / 30.0, breathing);
            }
            renderer.add_sprite(&gpu, crate::underwater::BUBBLE_SHEET, &crate::underwater::bubble_texture());
            let before = scene.particles.len();
            water.silt(camera.eye(), m.surface, scene.daylight, &mut scene.particles);
            water.particles(camera.eye(), scene.daylight, &mut scene.particles);
            eprintln!("underwater: {} motes and bubbles", scene.particles.len() - before);
        }
    }
    if let Some(kind) = under_water(camera.eye()) {
        scene.under_water = true;
        if let Some((colour, weight)) = under_water_fog(kind) {
            scene.area_fog = crate::environment::add_fog(scene.area_fog, colour, weight, 1.0);
            if scene.fog.1 > 1.0e8 {
                scene.fog = fog_for(1800.0);
            }
        }
        eprintln!("camera: under a liquid of type {kind}");
    }
    // `MAO_STRIKE=<dx>,<dy>[,<seconds>[,soft]]`: a lightning strike's light on the world (the client's own) and its bolts,
    // struck that far across the ground from the camera's target and 30 above it, as it shines that long after (default: at
    // its brightest); `MAO_STRIKE=ahead,<metres>,…` that far beyond the target along the view. `MAO_LIGHTNING=original`: the
    // original's bolts.
    if let Ok(v) = std::env::var("MAO_STRIKE") {
        let parts: Vec<&str> = v.split(',').collect();
        let num = |i: usize, d: f32| parts.get(i).and_then(|p| p.trim().parse::<f32>().ok()).unwrap_or(d);
        let soft = parts.get(3).is_some_and(|p| p.trim() == "soft");
        let across = if parts.first().is_some_and(|p| p.trim() == "ahead") {
            let ahead = (camera.target - camera.eye()).truncate().normalize_or_zero() * num(1, 0.0);
            mao_render::glam::Vec3::new(ahead.x, ahead.y, 30.0)
        } else {
            mao_render::glam::Vec3::new(num(0, 0.0), num(1, 0.0), 30.0)
        };
        let at = camera.target + across;
        // (the client's own lightning's leader comes first: the times are after the strike, the default the first stroke's
        // brightest)
        let modern = std::env::var("MAO_LIGHTNING").map_or(true, |v| v != "original");
        let lead = if modern { crate::lightning::LEADER } else { 0.0 };
        let seconds = num(2, lead + 0.012);
        let level = crate::lightning::flash_level(seconds - lead, 0x1234, soft);
        scene.flash = Some(strike_flash(at.to_array(), level, scene.daylight, camera.eye()));
        eprintln!("strike: at {:.1?}, level {level:.2}", at.to_array());
        // (and the original's own: the cloud light's flashes and its bolts, as they stand that long after, a frame at a time)
        let mut sky = crate::lightning::Sky::default();
        sky.modern = modern;
        sky.steady = soft;
        let ground = |_: f32, _: f32| -> Option<f32> { None };
        sky.strike([at.x, at.z, at.y], 0x1234, &ground);
        let mut t = 0.0;
        while t < seconds {
            sky.step(1.0 / 60.0, &ground);
            t += 1.0 / 60.0;
        }
        for (id, name) in [(BOLT_SHEET, "newsun_frame01.png"), (CLOUD_SHEET, "dustcloud.png")] {
            match textures.sheet(name) {
                Some(texture) => renderer.add_sprite(&gpu, id, &texture),
                None => eprintln!("strike: no sheet {name}"),
            }
        }
        renderer.add_sprite(&gpu, crate::lightning::LINE_SHEET, &crate::lightning::line_texture());
        let shells = sky.shells(BOLT_SHEET, CLOUD_SHEET, camera.eye().to_array(), scene.clip.map_or(camera.distance + scene.radius * 4.0, |c| c.1));
        eprintln!("strike: {} shells, {} vertices", shells.len(), shells.iter().map(|s| s.vertices.len()).sum::<usize>());
        scene.shells.extend(shells);
    }
    // `MAO_WEATHER=<entry>:<value>,…`: the weather's rain, snow or storms as they stand after two seconds of frames, and
    // their fog (as the live client gathers it, `environment::compute`); `MAO_STORMS=original|modern` their look (modern
    // without).
    // `MAO_STORM_INTENSITY=<0 to 1>`: the "Storm intensity" setting for the picture.
    if let Some(x) = std::env::var("MAO_STORM_INTENSITY").ok().and_then(|v| v.parse::<f32>().ok()) {
        crate::precipitation::set_intensity(x);
    }
    let tamed = || crate::precipitation::forced().map(|v| crate::precipitation::tame(v, crate::precipitation::intensity()));
    let modern_storms = std::env::var("MAO_STORMS").ok().and_then(|v| crate::settings::modern_look(&v)).unwrap_or(true);
    if let Some(v) = tamed().filter(|_| !scene.under_water) {
        if let Some((colour, density)) = crate::environment::compute(&[], None, [0.0; 3], 1, 0.0, scene.daylight).fog {
            scene.area_fog = crate::environment::add_fog(scene.area_fog, colour, density, 1.0);
            if scene.fog.1 > 1.0e8 {
                scene.fog = fog_for(1800.0);
            }
        }
        if modern_storms {
            let (eye, forward) = (camera.eye(), (camera.target - camera.eye()).normalize_or_zero());
            let mut storms = crate::storms::Storms::default();
            let mut frame = None;
            for _ in 0..120 {
                frame = Some(storms.advance(&v, eye, forward, [1.5, 0.5], scene.daylight, camera.target.z, true, 1.0 / 60.0));
            }
            let frame = frame.unwrap();
            for (id, texture) in crate::storms::sheets() {
                renderer.add_sprite(&gpu, id, &texture);
            }
            eprintln!("storms: {:?}, {} shells' corners", frame.storm, frame.shells.iter().map(|s| s.vertices.len()).sum::<usize>());
            scene.storm = frame.storm;
            scene.shells.extend(frame.shells);
        }
    }
    if let Some(v) = tamed().filter(|_| !modern_storms) {
        let (eye, forward) = (camera.eye(), (camera.target - camera.eye()).normalize_or_zero());
        let mut fx = crate::precipitation::WeatherFx::default();
        let mut sheets = Vec::new();
        for _ in 0..120 {
            sheets = fx.advance(&v, [eye.x, eye.z, eye.y], [forward.x, forward.z, forward.y], [1.5, 0.0, 0.5], scene.daylight, true, 1.0 / 60.0);
        }
        eprintln!("weather: {} sheets' corners", sheets.len());
        scene.shells.extend(crate::precipitation::shell(sheets));
    }
    // `MAO_CONFETTI=<seconds>`: a confetti parade as it stands after that many seconds of frames (`confetti.rs`).
    if let Some(seconds) = std::env::var("MAO_CONFETTI").ok().and_then(|v| v.trim().parse::<f32>().ok()) {
        let (eye, forward) = (camera.eye(), (camera.target - camera.eye()).normalize_or_zero());
        let sun = scene.sun.unwrap_or_else(mao_render::sun);
        let mut confetti = crate::confetti::Confetti::default();
        let mut shells = Vec::new();
        let frames = ((seconds.max(0.0) * 60.0) as usize).max(1);
        let started = std::time::Instant::now();
        for _ in 0..frames {
            shells = confetti.advance(true, eye, forward, [1.0, 0.4], sun, scene.daylight, 1.0 / 60.0);
        }
        eprintln!("confetti: {:.2} ms a frame", started.elapsed().as_secs_f64() * 1000.0 / frames as f64);
        for (id, texture) in crate::confetti::sheets() {
            renderer.add_sprite(&gpu, id, &texture);
        }
        eprintln!("confetti: {} shells' corners", shells.iter().map(|s| s.vertices.len()).sum::<usize>());
        scene.shells.extend(shells);
    }
    // `MAO_MOTES=<seconds>[,indoors]`: the ambient particles as they stand after that many seconds of frames (`motes.rs`),
    // in the day's light (`MAO_DAYLIGHT`), with the camera's target as the ground.
    if let Ok(v) = std::env::var("MAO_MOTES") {
        let mut parts = v.split(',');
        let seconds = parts.next().and_then(|s| s.trim().parse::<f32>().ok()).unwrap_or(10.0);
        let indoors = parts.next().is_some_and(|s| s.trim() == "indoors");
        let (eye, forward) = (camera.eye(), (camera.target - camera.eye()).normalize_or_zero());
        let mut motes = crate::motes::Motes::default();
        motes.set_plants((0, scene.part_count()), scene.plants());
        let input = crate::motes::Input { outdoors: !indoors, eye, forward, ground: camera.target.z, wind: [0.8, 0.3], sun: scene.sun.unwrap_or_else(mao_render::sun), light: scene.daylight, weather: [0.0; 14] };
        let mut shells = Vec::new();
        let frames = ((seconds.max(0.0) * 60.0) as usize).max(1);
        let started = std::time::Instant::now();
        for _ in 0..frames {
            shells = motes.advance(true, &input, 1.0 / 60.0);
        }
        eprintln!("motes: {:.3} ms a frame, {} plants in the scene", started.elapsed().as_secs_f64() * 1000.0 / frames as f64, scene.plants().len());
        for (id, texture) in crate::motes::sheets() {
            renderer.add_sprite(&gpu, id, &texture);
        }
        for s in &shells {
            eprintln!("motes: sheet {:#x}: {} corners", s.sprite, s.vertices.len());
        }
        scene.shells.extend(shells);
    }
    // `MAO_BREATH=<seconds>[,<metres a second>]`: the breath in the cold (`breath.rs`) of a head at the camera's target facing
    // across the view (to the right), standing or going at that speed, as it stands after that many seconds; as cold as the
    // playfield's snowy statels round the target make it (`MAO_BREATH_COLD=<0..1>` sets it).
    if let Some(v) = std::env::var("MAO_BREATH").ok().map(|v| v.split(',').filter_map(|s| s.trim().parse::<f32>().ok()).collect::<Vec<f32>>()) {
        let (seconds, speed) = (v.first().copied().unwrap_or(8.0), v.get(1).copied().unwrap_or(0.0));
        let (eye, target) = (camera.eye(), camera.target);
        let forward = (target - eye).normalize_or_zero();
        let right = forward.cross(mao_render::glam::Vec3::Z).normalize_or(mao_render::glam::Vec3::X);
        let spots = crate::breath::cold_spots();
        let cold = std::env::var("MAO_BREATH_COLD").ok().and_then(|c| c.parse::<f32>().ok()).unwrap_or_else(|| crate::breath::coldness(&spots, target, 0.0));
        eprintln!("breath: {} snowy statels in the playfield, cold {cold:.2} at the target", spots.len());
        let mut breath = crate::breath::Breath::default();
        let frames = ((seconds.max(0.0) * 60.0) as usize).max(1);
        // (a runner moves along its facing; the camera does not follow it, so the head stays put and is given the speed)
        let heads = [crate::breath::Head { who: 1, mouth: target, facing: right, speed }];
        let input = crate::breath::Input { on: true, eye, heads: &heads, cold, wind: [0.6, 0.2] };
        for _ in 0..frames {
            breath.step(1.0 / 60.0, &input);
        }
        let before = scene.particles.len();
        breath.particles(scene.daylight, &mut scene.particles);
        eprintln!("breath: {} puffs", scene.particles.len() - before);
    }
    // `MAO_FOOTPRINTS=<seconds>[,<metres a second>[,<way in degrees from +x>]]`: the footprints and splashes (`footprints.rs`)
    // of a walker that has gone that long at that speed (1.4 by default) along that way (across the view, to the right, by
    // default), ending at the camera's target, as they stand then; `MAO_FOOTPRINTS_WET=<0..1>` the ground's wetness.
    if let Some(v) = std::env::var("MAO_FOOTPRINTS").ok().map(|v| v.split(',').filter_map(|s| s.trim().parse::<f32>().ok()).collect::<Vec<f32>>()) {
        let (seconds, speed) = (v.first().copied().unwrap_or(10.0), v.get(1).copied().unwrap_or(1.4));
        // (`MAO_FOOTPRINTS_Z=<metres>`: the feet at that height, standing on a mesh, not on the heightmap)
        let feet_z = std::env::var("MAO_FOOTPRINTS_Z").ok().and_then(|z| z.parse::<f32>().ok());
        let (eye, target) = (camera.eye(), camera.target);
        let forward = (target - eye).normalize_or_zero();
        let way = match v.get(2) {
            Some(d) => mao_render::glam::Vec3::new(d.to_radians().cos(), d.to_radians().sin(), 0.0),
            None => forward.cross(mao_render::glam::Vec3::Z).normalize_or(mao_render::glam::Vec3::X),
        };
        let terrain = crate::footprints::preview_ground();
        let ground = |x: f32, y: f32| terrain.as_ref().map(|t| t.height_at(x, y, t.height_scale));
        let water = |p: [f32; 3]| crate::footprints::water_at(p);
        let wet = std::env::var("MAO_FOOTPRINTS_WET").ok().and_then(|w| w.parse::<f32>().ok()).unwrap_or(0.0);
        let spots = crate::footprints::snow_spots();
        let input = crate::footprints::Input { on: true, eye, forward, light: scene.daylight, wet, ground: &ground, water: &water, snow: &spots };
        let mut prints = crate::footprints::Footprints::default();
        let frames = ((seconds.max(0.0) * 60.0) as usize).max(1);
        for k in 0..=frames {
            // (the feet on the ground under the way, or on the water's bed)
            let at = target - way * (speed * (frames - k) as f32 / 60.0);
            let z = feet_z.unwrap_or_else(|| ground(at.x, at.y).unwrap_or(target.z));
            prints.step(&[crate::footprints::Foot { who: 1, at: [at.x, at.y, z], height: 1.8 }], &input, 1.0 / 60.0);
        }
        // (`MAO_FOOTPRINTS_FIND=<metres>`: the nearest water to wade in within that far of the target, a surface 0.3 to 1 m
        // over the heightmap, told in the log)
        if let Some(reach) = std::env::var("MAO_FOOTPRINTS_FIND").ok().and_then(|r| r.parse::<f32>().ok()) {
            let mut best: Option<(f32, f32, f32, f32, f32)> = None;
            let steps = (reach / 2.0) as i32;
            for i in -steps..=steps {
                for j in -steps..=steps {
                    let (x, y) = (target.x + i as f32 * 2.0, target.y + j as f32 * 2.0);
                    let Some(h) = ground(x, y) else { continue };
                    let Some(s) = water([x, y, h]) else { continue };
                    let d = (i * i + j * j) as f32;
                    if (0.3..1.0).contains(&(s - h)) && best.is_none_or(|b| d < b.0) {
                        best = Some((d, x, y, h, s));
                    }
                }
            }
            eprintln!("footprints: water to wade in {:?} (x, y, the ground, the surface)", best.map(|b| (b.1, b.2, b.3, b.4)));
        }
        let shells = prints.shells(&input);
        for (id, texture) in crate::footprints::sheets() {
            renderer.add_sprite(&gpu, id, &texture);
        }
        eprintln!("footprints: {:?} prints, rings, drops (the heightmap at the target {:?}, a water's surface {:?})", prints.counts(), ground(target.x, target.y), water([target.x, target.y, target.z]));
        scene.shells.extend(shells);
    }
    // `MAO_SWAY=<metres a second>,<seconds>[,<way in degrees from +x>]`: the plants swaying in that wind at that time on
    // their clock, as under the "Modern" wind setting (`sway.rs`); without it they stand still, as the original's.
    if let Some(v) = std::env::var("MAO_SWAY").ok().map(|v| v.split(',').filter_map(|s| s.trim().parse::<f32>().ok()).collect::<Vec<f32>>()) {
        let (speed, seconds, way) = (v.first().copied().unwrap_or(10.0), v.get(1).copied().unwrap_or(0.0), v.get(2).copied().unwrap_or(0.0).to_radians());
        scene.plant_wind = Some(mao_render::PlantWind { wind: [speed * way.cos(), speed * way.sin()], seconds });
    }
    // `MAO_STATEL_EFFECTS=<seconds>` (with `MAO_GFX`): the statels' own effects (`crate::statel_effects`) that long in.
    if let (Ok(age), Ok(file)) = (std::env::var("MAO_STATEL_EFFECTS"), std::env::var("MAO_GFX")) {
        let gfx = mao_formats::files::read(std::path::Path::new(&file)).ok().and_then(|d| mao_formats::gfx::Gfx::parse(&d).ok());
        if let (Some(g), Ok(age)) = (gfx, age.parse::<f32>()) {
            let e = camera.eye();
            let before = scene.particles.len();
            let list = std::env::var_os("MAO_STATEL_EFFECTS_LIST").is_some();
            for (effect, stand) in crate::STATEL_EFFECTS.lock().unwrap_or_else(|e| e.into_inner()).iter() {
                // (`MAO_STATEL_EFFECTS_LIST`: each effect's template and place, to find one to look at)
                if list {
                    eprintln!("statel effect {:#x} at {:?}", effect.id, stand.at);
                }
                if let Some(v) = crate::effects::statel_visual(&g, effect) {
                    scene.particles.extend(crate::effects::placed_particles_in(&v, stand.at, stand.axes.as_ref(), age, [e.x, e.y, e.z]));
                    scene.shells.extend(crate::effects::placed_shells(&v, stand.at, age, [e.x, e.y, e.z], (camera.target - e).to_array()));
                }
            }
            eprintln!("statel effects: {} sparks, {} shells", scene.particles.len() - before, scene.shells.len());
            let mut tried = std::collections::HashSet::new();
            load_sprites(&mut renderer, &gpu, textures, &scene.particles, &mut tried);
            let sheets: Vec<mao_render::Particle> = scene.shells.iter().map(|s| mao_render::Particle { sprite: s.sprite, ..mao_render::Particle::dot([0.0; 3], 0.0, [0.0; 4]) }).collect();
            load_sprites(&mut renderer, &gpu, textures, &sheets, &mut tried);
        }
    }
    // `MAO_FALLS=<seconds>` (with `MAO_GFX`): the fall effect at the playfield's waterfalls' feet, that long in.
    if let (Ok(age), Ok(file)) = (std::env::var("MAO_FALLS"), std::env::var("MAO_GFX")) {
        let visual = std::fs::read(&file).ok().and_then(|d| mao_formats::gfx::Gfx::parse(&d).ok()).and_then(|g| g.visual(0x30d6));
        if let (Some(v), Ok(age)) = (visual, age.parse::<f32>()) {
            let e = camera.eye();
            let feet = crate::liquid::falls();
            for p in &feet {
                scene.particles.extend(crate::effects::placed_particles(&v, [p[0], p[2], p[1]], age, [e.x, e.y, e.z]));
            }
            eprintln!("falls: {} feet, {} sparks", feet.len(), scene.particles.len());
            let mut tried = std::collections::HashSet::new();
            load_sprites(&mut renderer, &gpu, textures, &scene.particles, &mut tried);
        }
    }
    // `MAO_SKY=<hour>`: the effect scripts' outdoor sky at that hour (the playfield's tweaks, or the outdoor default's, run
    // a few frames at it), its ground light the scene's sun.
    if let (Some(hour), Some(game)) = (std::env::var("MAO_SKY").ok().and_then(|v| v.parse::<f32>().ok()), crate::theme::game_dir()) {
        if let Ok(v) = std::env::var("MAO_SKY_VARIANT") {
            crate::fxs::ROT_REVERSED.store(v.contains("rev"), std::sync::atomic::Ordering::Relaxed);
        }
        let number = std::env::var("MAO_SKY_PLAYFIELD").ok().and_then(|v| v.parse().ok()).unwrap_or(999_999);
        crate::fxs::set_data_path(&game.join("cd_image"));
        // (the environment as the original picks it from the playfield's environment data and its ground, `sky_scripts`;
        // `MAO_SKY_ENV=<0..4>` forces one: 2 the orbit, 3 the sand skyline, 4 the rock skyline)
        let kind = mao_formats::playfield::load_anarchy(textures.db(), number).map_or(0, |a| a.environment_kind());
        let ground = crate::load_terrain_data(textures.db(), number).is_ok();
        let mut sky = mao_formats::playfield::sky_scripts(ground, kind);
        if let Some(e) = std::env::var("MAO_SKY_ENV").ok().and_then(|v| v.parse().ok()) {
            sky.environment = e;
        }
        eprintln!("sky: playfield {number} kind {kind}, scripts {:?}", sky);
        crate::fxs::load_playfield(sky.playfield.unwrap_or(number), sky.environment);
        // (`MAO_SKY_EXPANSION=<stat 389>`: the account's expansions, as the game tells the scripts once the character's
        // stat has its first bit: the Shadowlands' skies are in their `Expansion EP01` blocks)
        if let Some(e) = std::env::var("MAO_SKY_EXPANSION").ok().and_then(|v| v.parse().ok()) {
            crate::fxs::set_expansion(e);
        }
        crate::fxs::start_automatic();
        let seconds = hour * 3600.0;
        let (sun1, sun2) = crate::fxs::sun::rotations(seconds);
        let e = camera.eye();
        // (`MAO_SKY_CLOUDS=<0..1>`: the weather's thick clouds, as the live frame gives them)
        let clouds = std::env::var("MAO_SKY_CLOUDS").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
        let game_frame = crate::fxs::Game { delta_time: 0.05, day_time: seconds / crate::gametime::PACE, camera_position: [e.x, e.z, e.y], sun1, sun2, thick_clouds: clouds, cloud_transparency: 1.0 - clouds / 2.333, ..Default::default() };
        let mut visuals = crate::fxs::visuals::Visuals::default();
        // (`MAO_SKY_SECONDS=<seconds>`: the scripts run that long first, a twentieth of a second a frame, as they have in
        // a game that has been up a while: what turns with the time, the Shadowlands' vortex, is then where it turned to)
        let frames = std::env::var("MAO_SKY_SECONDS").ok().and_then(|v| v.parse::<f32>().ok()).map_or(3, |s| (s / 0.05) as usize + 3);
        let (s1, s2) = crate::fxs::sun::places(seconds);
        let sky = crate::fxs::clouds::Sky { camera: [e.x, e.z, e.y], sun_direction: crate::fxs::math::with_len(&crate::fxs::math::add(&s1, &s2), 1.0), ..Default::default() };
        // (each frame's draws read as live: what counts itself on when read, the vortex's `Counter`, turns as it does there)
        for k in 0..frames {
            crate::fxs::set_game(&game_frame);
            crate::fxs::frame_process();
            visuals.start(crate::fxs::take_started());
            if k + 1 < frames {
                visuals.frame(&sky);
            }
        }
        crate::fxs::set_game(&game_frame);
        let mut frame = visuals.frame(&sky);
        // (`MAO_SKY_ONLY=<sorting>,…`: only those)
        if let Ok(only) = std::env::var("MAO_SKY_ONLY") {
            let keep: Vec<u32> = only.split(',').filter_map(|s| s.trim().parse().ok()).collect();
            frame.draws.retain(|d| keep.contains(&d.sorting));
        }
        for m in crate::fxs::take_messages() {
            eprintln!("fxs: {m}");
        }
        let target = camera.target;
        let forward = (target - e).normalize_or_zero();
        let (mut meshes, mut sheets, mut named) = Default::default();
        // (each layer said as a screenshot's notes say it, to set beside a live shot's)
        let mut labels = Vec::new();
        let mut caches = SkyCaches { meshes: &mut meshes, mesh_sheets: &mut sheets, named: &mut named, labels: Some(&mut labels) };
        // (`MAO_SKY_VIEW=<metres>`: the view distance the sky is drawn for, as the player's setting is live; 1000 without)
        let sky_view = std::env::var("MAO_SKY_VIEW").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(1000.0);
        // (the atmosphere's fog gathered into the scene's, as live)
        if let Some((colour, weight)) = frame.fog {
            scene.area_fog = crate::environment::add_fog(scene.area_fog, colour, weight, 1.0).or(scene.area_fog);
            // (the fog reaches to the far plane: the sky's view distance below)
            if scene.fog.1 > 1.0e8 || sky_view != 1000.0 {
                scene.fog = fog_for(sky_view);
            }
            // (and the camera's planes are the game's, as live: the back one at the view distance)
            if std::env::var_os("MAO_SKY_VIEW").is_some() {
                scene.clip = Some(game_clip(sky_view));
            }
        }
        let (backdrops, others) = sky_draws(&frame, [e.x, e.z, e.y], [forward.x, forward.z, forward.y], sky_view, sky_fog(&scene), textures, &mut renderer, &gpu, &mut caches);
        eprintln!("sky: {} draws, {} backdrops, {} others; lights {:?}, fog {:?}", frame.draws.len(), backdrops.len(), others.len(), frame.lights, frame.fog);
        for (k, label) in labels.iter().enumerate() {
            eprintln!("sky layer {k}: {label}");
        }
        scene.backdrops = backdrops;
        scene.shells.extend(others);
        scene.sun = frame.lights.ground.map(|l| mao_render::glam::Vec3::new(-l.direction[0], -l.direction[2], -l.direction[1]));
        scene.lighting = frame.lights.ground.map(|g| (frame.lights.ambient, g.colour));
        scene.water_light = frame.lights.water.map(|l| mao_render::WaterLight { colour: l.colour, to_light: mao_render::glam::Vec3::new(-l.direction[0], -l.direction[2], -l.direction[1]), specular: frame.lights.specular });
        if let Some((fog, _)) = frame.fog {
            scene.sky.0 = fog;
        }
    }
    // (`MAO_PREVIEW_SIZE=<w>x<h>`: the picture's size in pixels, 960 by 720 without it)
    let (w, h) = std::env::var("MAO_PREVIEW_SIZE").ok().and_then(|s| s.split_once('x').and_then(|(w, h)| Some((w.trim().parse().ok()?, h.trim().parse().ok()?)))).filter(|&(w, h): &(u32, u32)| w >= 64 && h >= 64 && w <= 8192 && h <= 8192).unwrap_or((960, 720));
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let radius = scene.radius;
    // (`MAO_BENCH=<frames>`: the frame drawn that many times first, and the card's time for it printed: the median of what
    // the renderer's timestamps measured)
    // (`MAO_BENCH_PAN=<yaw>[,<dx>,<dy>]`: each frame turns the camera by that much and moves its target, so the picture is
    // taken in motion: what the temporal anti-aliasing and FSR 3 leave behind things that move)
    let pan: Vec<f32> = std::env::var("MAO_BENCH_PAN").ok().map(|v| v.split(',').filter_map(|n| n.trim().parse().ok()).collect()).unwrap_or_default();
    let step = |camera: &mut Camera| {
        if let Some(&yaw) = pan.first() {
            camera.yaw += yaw;
            camera.target.x += pan.get(1).copied().unwrap_or(0.0);
            camera.target.y += pan.get(2).copied().unwrap_or(0.0);
        }
    };
    if let Some(frames) = std::env::var("MAO_BENCH").ok().and_then(|v| v.parse::<usize>().ok()) {
        let mut times = Vec::new();
        for _ in 0..frames {
            step(&mut camera);
            let _ = renderer.render_to_image(&gpu, &scene, &camera, w, h);
            if let Some(ms) = renderer.gpu_ms {
                times.push(ms);
            }
        }
        times.sort_by(f32::total_cmp);
        eprintln!("bench: {} frames timed, median {:.3} ms on the card", times.len(), times.get(times.len() / 2).copied().unwrap_or(f32::NAN));
    }
    step(&mut camera);
    let pixels = renderer.render_to_image_with(&gpu, &scene, &camera, w, h, &mut |view| {
        if let Some((hud, options)) = ui {
            let aspect = w as f32 / h as f32;
            let project = |p: mao_render::glam::Vec3| camera.project(p, aspect, radius);
            let mut settings = Settings::load();
            crate::ui::paint_headless(&gpu, view, format, (w, h), &mut settings, hud, &project, options);
        }
    });
    eprintln!("drew {} of {} parts ({} in the shadow pass)", renderer.stats.drawn, renderer.stats.parts, renderer.stats.shadow_drawn);
    // (`MAO_COLOUR_FILTER=protan|deutan|tritan[:<strength>]`: the picture through the colour filter's pass, as the
    // window shows it with that setting)
    let pixels = match std::env::var("MAO_COLOUR_FILTER").ok().and_then(|v| {
        let (kind, strength) = v.split_once(':').unwrap_or((v.as_str(), "1"));
        Some((mao_render::colourfilter::ColourVision::named(kind)?, strength.trim().parse::<f32>().ok()?))
    }) {
        Some((kind, strength)) => mao_render::colourfilter::filter_image(&gpu, &pixels, w, h, &mao_render::colourfilter::matrix(kind, strength)),
        None => pixels,
    };
    image::save_buffer(out, &pixels, w, h, image::ColorType::Rgba8).map_err(|e| e.to_string())
}

mod effects;
mod follow;
mod frame;
mod input;
mod interface;
mod light;
mod requests;
mod shot;
mod updates;
mod weather;

struct View {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    gpu: Gpu,
    renderer: Renderer,
    scene: Scene,
    camera: Camera,
    /// The interface (heads-up display, options): in a live window.
    ui: Option<Ui>,
    /// The colour filter's pass, while the setting has one on (`mao_render::colourfilter`).
    filter: Option<mao_render::colourfilter::ColourFilter>,
    /// The web page over the window (the market's), while its window is open.
    #[cfg(any(windows, target_os = "macos"))]
    page: Option<crate::browser::Page>,
}

struct App {
    model: Model,
    textures: Textures,
    live: Option<Live>,
    state: Option<View>,
    dragging: bool,
    last: (f64, f64),
    /// The left and right mouse buttons, in a live view (the camera is steered like a third-person game's).
    buttons: [bool; 2],
    /// The look the mouse is on: the right button's (true) or the left's, the last one pressed; none once either is let go.
    look_right: Option<bool>,
    /// The character's heading, and whether the camera has been put behind it yet.
    heading: f32,
    behind_set: bool,
    /// Whether a world update has come (the login's loading screen goes with the first one).
    world_in: bool,
    last_follow: std::time::Instant,
    /// The nano programs running on characters (see `Update::auras`) and the clock their sparks run on.
    auras: Vec<(u32, bool, [f32; 3], f32, Option<(i32, i32, i32)>, Vec<(u32, mao_formats::gfx::Visual)>)>,
    /// When each buff of each character pulses (the original's schedule).
    pulses: crate::pulses::Pulses,
    fx_clock: std::time::Instant,
    /// The camera's distance before it was pulled to the character's head (F8), when it is.
    /// The game's camera (the original's steered vehicle), and the frame's mouse look, wheel and reset gathered for it.
    steering: crate::camera::SteeringCamera,
    mouse_look: (f32, f32),
    wheel: f32,
    cam_reset: bool,
    /// The name tags' lines of sight kept between frames (`nametag::update_sight`), and the frame's count for it.
    sight_kept: Vec<(String, bool)>,
    sight_frame: u32,
    /// The shadows the renderer was last given and the wait for the monitor's refresh the surface was last set up
    /// with (the options window changes the settings' while playing).
    applied_shadows: mao_render::Shadows,
    applied_vsync: bool,
    /// The window is the one in front, and when the next frame is due under the settings' frame limit.
    focused: bool,
    frame_due: std::time::Instant,
    /// The cast effects running: when each began, and what.
    bursts: Vec<(std::time::Instant, crate::effects::CastShow)>,
    shots: Vec<(std::time::Instant, crate::effects::Shot)>,
    /// The rounds guns fired that the frame has yet to find the ends of, and those under way (`gunfire`).
    gun_fired: Vec<crate::gunfire::Fired>,
    gunshots: Vec<(std::time::Instant, crate::gunfire::GunShot)>,
    /// The melee energy weapons' hits the frame has yet to place, their sparks under way, and where each held blade of
    /// light was lately, by character, hand and the blade's number on its mesh: the arcs of the swings (`blade`).
    blade_struck: Vec<crate::blade::Struck>,
    blade_sparks: Vec<(std::time::Instant, crate::blade::Spark)>,
    blade_trails: std::collections::HashMap<(u32, bool, u8), crate::blade::Trail>,
    /// The melee specials' blows the frame has yet to place, those under way, and Dimach's lights gathering: when each
    /// began, on whom, and its number (`specials`).
    special_struck: Vec<crate::specials::Struck>,
    special_strikes: Vec<(std::time::Instant, crate::specials::Strike)>,
    special_charges: Vec<(std::time::Instant, u32, u32)>,
    flares: Vec<(std::time::Instant, [f32; 3], mao_formats::gfx::Flare)>,
    /// The tracers between two bodies not yet made: the next frame drawn finds their ends on the posed bodies.
    bolts: Vec<crate::effects::Bolt>,
    /// The wrecks hits are to leave (kind 3010): when each is made, where its target stands, and the wreck; and those
    /// standing: since when, where (world, Z up) and as which effect mesh.
    wrecks_due: Vec<(std::time::Instant, [f32; 3], mao_formats::gfx::Wreck)>,
    wrecks: Vec<(std::time::Instant, [f32; 3], mao_formats::gfx::EffectMesh)>,
    flare1s: Vec<(std::time::Instant, [f32; 3], mao_formats::gfx::Flare1, u32)>,
    /// The effects made alone at a place and when each began (`Update::placed`), with their object's turn.
    placed: std::collections::HashMap<u64, (std::time::Instant, [f32; 3], mao_formats::gfx::Visual, [[f32; 3]; 2])>,
    /// The samples of their trails (`effects::visual_trail_parts`), one ring for each.
    placed_trails: std::collections::HashMap<u64, Vec<crate::effects::TrailRing>>,
    /// The waterfalls' feet (Z up) and the fall effect drawn at each since the playfield came, when it has any.
    falls: Option<(std::time::Instant, Vec<[f32; 3]>, mao_formats::gfx::Visual)>,
    /// The playfield's statels' own effects: when they began, the effect, its places.
    statel_effects: Vec<(std::time::Instant, mao_formats::gfx::Visual, Vec<crate::effects::Stand>)>,
    /// The playfield's lamps for the client's own lighting (`crate::lamps`).
    lamps: Vec<mao_render::PointLight>,
    /// The area's fog as the environment gives it, before the camera's own (under a liquid) is gathered into it.
    area_fog_base: Option<([f32; 3], f32)>,
    /// The lightning's flashes and bolts under way.
    sky: crate::lightning::Sky,
    /// The effect sprite sheets already asked for.
    tried_sprites: std::collections::HashSet<u16>,
    /// The effect meshes by file name (`GfxControlEffectMesh_t`), and the sheets their textures were made (from 0xa000).
    effect_meshes: std::collections::HashMap<&'static str, Option<Model>>,
    mesh_sheets: std::collections::HashMap<(u32, u32), u16>,
    /// The effect scripts' last frame, their meshes by name and their textures' sheets by name (from 0xb200).
    fxs_frame: Option<crate::fxs::visuals::Frame>,
    script_meshes: std::collections::HashMap<String, Option<Model>>,
    named_sheets: std::collections::HashMap<String, u16>,
    /// The sky's layers as the last screenshot's frame made them (`SkyCaches::labels`), for the picture's notes.
    sky_labels: Vec<String>,
    /// The running trails (`GfxControlTrail2_t`) by (character, program, trail), and whether each ran this frame.
    trails: std::collections::HashMap<(u32, u32, usize), (crate::effects::TrailState, bool)>,
    /// Each character's place a moment ago (and when), and its vehicle's motion for the toggles (`GfxControlToggle_t`).
    motions: std::collections::HashMap<u32, ([f32; 3], f32, crate::effects::Motion)>,
    /// How far the camera is shaken this frame (`GfxControlGroundShake_t`), and a count of frames for its random direction.
    shake: (f32, u32),
    /// The character's position and speed at the last update, and when it arrived (for the prediction).
    own_base: [f32; 3],
    own_velocity: [f32; 3],
    own_at: std::time::Instant,
    /// The update's turn of the keys and whether the mouse steers the character now (`Update::own_turn`,
    /// `Update::own_steerable`), and how far the frame turns the body on from the update's heading (`own_turned`).
    own_turn: f32,
    own_steerable: bool,
    follow_turn: f32,
    /// The own body on its way from one update's pose to the next, its height between the updates, the ground under it
    /// in the air (`Update::own_floor`), and its name tag's height as the update had it: `owntween`.
    own_tween: crate::owntween::Tween,
    own_height: crate::owntween::Height,
    own_floor: Option<f32>,
    own_tag_height: Option<f32>,
    /// The heading the mouse's steering has the character at, while it steers.
    steered_to: Option<f32>,
    ground: Option<(std::sync::Arc<mao_formats::terrain::Terrain>, f32)>,
    zones: Option<std::sync::Arc<mao_formats::zones::Zones>>,
    collision: Option<std::sync::Arc<mao_formats::collision::Collision>>,
    /// The camera vehicle's body (no gravity), settled against the surface after each of its steps.
    camera_body: crate::vehicle::Body,
    /// Where on the character the camera looks (`camera::LookTarget`).
    look_target: crate::camera::LookTarget,
    /// The input is stopped (the own character is dead), as last seen: `net::INPUT_STOPPED`.
    input_stopped: bool,
    /// The controller (`gamepad.rs`): its state from frame to frame, the reader (not made until the game is played;
    /// none inside where the system gives no controllers), the actions it holds, the look up or down it asked for
    /// since the last frame, whether it is turning the character, where its pointer is (kept apart from the mouse's
    /// place, which comes in whole pixels), and when it was last read.
    pad: crate::gamepad::Pad,
    pad_reader: Option<Option<crate::gamepad::Reader>>,
    pad_held: Vec<Action>,
    pad_look: f32,
    pad_steering: bool,
    pad_pointer: (f64, f64),
    pad_at: std::time::Instant,
    /// How solid the player's own body is drawn: 0 in first person without `ShowMyCharacter`, less than 1 while the
    /// camera is near its head (`own_fade`).
    own_alpha: f32,
    /// The interior's rooms, which of them are drawn, the room the character was last found in, and when the camera's
    /// attractor was last chosen (`RunCameraSelectionCollChecks` runs every tenth of a second).
    interior: Option<std::sync::Arc<crate::interior::Interior>>,
    rooms_shown: Vec<bool>,
    room_hint: Option<usize>,
    attractor_at: std::time::Instant,
    /// The characters' meshes from the last update, and how far the own one has been moved on since.
    casters: Vec<crate::blobshadow::Caster>,
    character_parts: Vec<(u32, std::ops::Range<usize>)>,
    /// The sustained highlights seen running (by character, program and place in its visual): the highlight, its age and the
    /// frame time it was last seen, and whether it is on the player's own character; one no longer listed fades back out
    /// in `highlight_fades` (the highlight, its age when it stopped, the time then, and the own flag).
    highlight_runs: std::collections::HashMap<(u32, u32, usize), (mao_formats::gfx::Highlight, f32, f32, bool)>,
    highlight_fades: std::collections::HashMap<(u32, u32, usize), (mao_formats::gfx::Highlight, f32, f32, bool)>,
    follow_shift: [f32; 3],
    /// The area's environment where the character stands, and the day's intensity (from the last update).
    environment: crate::environment::Environment,
    /// The environment's quake (`ambience::Quake`) and the eye's offset it gave this frame.
    quake: crate::ambience::Quake,
    quake_offset: [f32; 3],
    /// The wind (the environment weather object's, see `wind`), stepped every frame from the weather's wind.
    wind: crate::wind::Wind,
    wind_at: std::time::Instant,
    /// The weather's rain, snow and storm lines and the storms' tints (`precipitation.rs`).
    weather_fx: crate::precipitation::WeatherFx,
    /// The client's own storms in its place (`storms.rs`), under the "Modern" storms setting.
    storms: crate::storms::Storms,
    confetti: crate::confetti::Confetti,
    motes: crate::motes::Motes,
    /// The client's own breath in the cold (`breath.rs`).
    breath: crate::breath::Breath,
    /// The client's own footprints and splashes (`footprints.rs`).
    footprints: crate::footprints::Footprints,
    /// The wind in the plants (the "Modern" wind setting).
    sway: crate::sway::Sway,
    /// The client's own underwater look's silt and breath bubbles (`underwater.rs`).
    underwater: crate::underwater::Underwater,
    /// When the performance overlay last asked the renderer how much graphics memory it holds.
    perf_memory_at: std::time::Instant,
    daylight: f32,
    keys: Input,
    /// The keys as last sent to the network thread.
    last_sent: Input,
    settings: Settings,
    modifiers: winit::keyboard::ModifiersState,
    /// The movement actions whose keys are down.
    held: std::collections::HashSet<Action>,
    /// `MAO_CAMERA_SCRIPT=<seconds>:<action>[/<seconds held>],…`: keys pressed by themselves that many seconds in (`screenshot`,
    /// `log` for the camera's numbers, or an action's name from `settings::ACTIONS`), for testing the camera without a keyboard.
    /// A step with an `@` is one for the interface (`Ui::script`: `open@skills`, `rclick@812;640`, `type@/ch clan`,
    /// `key@Enter`): the windows clicked and typed in without a mouse. Read only in a build with the `test-hooks` feature
    /// (`test_hooks.rs`).
    camera_script: Vec<(f32, String)>,
    /// The movement keys the script holds just now (forward, back, jump, turn, sidestep), to tell when they change.
    script_moves: (bool, bool, bool, i8, i8),
    script_clock: std::time::Instant,
    script_held: Vec<(Action, std::time::Instant)>,
    /// The camera as first set, and as the player saved it.
    home: Option<Camera>,
    preferred: Option<Camera>,
    hud: Hud,
    /// How far the mouse moved since the left button went down (a click is a press that barely moved), and the last click.
    /// A screenshot was asked for: the next frame saves it.
    screenshot: bool,
    /// Walking forward on its own (the auto-run key).
    autorun: bool,
    /// The server ended the connection (the character logged out): back to the character screen.
    logged_out: bool,
    /// What the connection's thread panicked with, when that is what ended it (`logged_out` is set as well).
    connection_failed: Option<String>,
    moved: f32,
    /// What the mouse points at in the world.
    pointer: crate::picking::Pointer,
}


/// The playfield for the camera's vehicle (`camera::Surface`, what `CameraVehicle_t` asks of `n3Playfield_t`): the zones'
/// surfaces and the tile-map ground as `n3TilemapSurface_t` serves them (`vehicle::Ground`), the rooms of a dungeon, and
/// where the playfield has no surfaces the props' meshes (`Collision::line`) over the ground sampled along the way. The
/// camera's own body (`vehicle::Body` without gravity) is what its steps settle against.
struct CameraSurface<'a> {
    ground: Option<crate::vehicle::Ground>,
    terrain: Option<(std::sync::Arc<mao_formats::terrain::Terrain>, f32)>,
    collision: Option<std::sync::Arc<mao_formats::collision::Collision>>,
    interior: Option<std::sync::Arc<crate::interior::Interior>>,
    rooms_shown: Vec<bool>,
    hint: Option<usize>,
    body: &'a mut crate::vehicle::Body,
}

impl crate::camera::Surface for CameraSurface<'_> {
    fn line_of_sight(&mut self, a: [f32; 3], b: [f32; 3]) -> bool {
        crate::camera::playfield_line_of_sight(self.ground.as_ref(), self.terrain.as_ref(), self.collision.as_deref(), self.interior.as_deref(), &self.rooms_shown, self.hint, a, b)
    }

    fn surface_distance(&mut self, p: [f32; 3]) -> Option<f32> {
        let (closest, _, _) = self.ground.as_ref()?.closest(p);
        Some(((p[0] - closest[0]).powi(2) + (p[1] - closest[1]).powi(2) + (p[2] - closest[2]).powi(2)).sqrt())
    }

    fn align(&mut self, previous: [f32; 3], pos: [f32; 3]) -> [f32; 3] {
        let Some(g) = &self.ground else { return pos };
        let mut at = pos;
        let mut events = Vec::new();
        self.body.align(g, &mut at, previous, false, &mut events);
        at
    }
}

/// The liquid the camera is under, by type: Gamecode's FUN_100b77cb (every frame of the playfield's state) tests the eye a tenth
/// lower against the playfield's liquid and takes the surface above it. `eye` is in the world (Z up).
pub fn under_water(eye: mao_render::glam::Vec3) -> Option<u32> {
    let p = [eye.x, eye.z - 0.1, eye.y];
    crate::liquid::current()?.at(p).filter(|s| s.height > p[1]).map(|s| s.kind)
}

/// How far one sees under water with the client's own underwater look (metres; `mao_render::WaterMedium::visibility`).
const UNDERWATER_VISIBILITY: f32 = 110.0;

/// The water the camera is under, for the client's own underwater look (`mao_render::Scene::water_medium`): the water's types
/// only (those [`under_water_fog`] gives the water's fog: not lava, the toxic liquids, the mud or the star water), with its
/// surface and that fog's colour as the water's hue. However deep: under Adonis Abyss's sea too, which the game does not
/// count the camera as in ([`crate::liquid::Liquid::over`]).
/// A lightning strike's light on the world (the client's own, `mao_render::Scene::flash`): struck at `at` (Z up) at
/// `level` ([`crate::lightning::flash_level`]), a cold white, weaker by day (the daylight drowns it) and the farther it
/// is from the eye.
pub fn strike_flash(at: [f32; 3], level: f32, daylight: f32, eye: mao_render::glam::Vec3) -> mao_render::Flash {
    let at = mao_render::glam::Vec3::from(at);
    let far = (at - eye).length() / STRIKE_SEEN;
    let strength = level * (1.0 - 0.55 * daylight.clamp(0.0, 1.0)) / (1.0 + far * far);
    mao_render::Flash { at, colour: [0.78, 0.84, 1.0], strength }
}

/// How far from the eye a strike's light on the world is half as strong (metres).
const STRIKE_SEEN: f32 = 450.0;

/// The client's own lightning strikes this much nearer the character than the original's schedule puts them.
const MODERN_NEARER: f32 = 0.35;

pub fn water_medium(eye: mao_render::glam::Vec3) -> Option<mao_render::WaterMedium> {
    let p = [eye.x, eye.z - 0.1, eye.y];
    let s = crate::liquid::current()?.over(p)?;
    if !matches!(s.kind, 0 | 1 | 10..=13 | 18 | 19) {
        return None;
    }
    let (colour, _) = under_water_fog(s.kind)?;
    Some(mao_render::WaterMedium { surface: s.height, colour, visibility: UNDERWATER_VISIBILITY })
}

/// The fog FUN_100b77cb adds under a liquid of a type (`VisualFog_t::AddFog`'s colour and weight): the water's (types 0, 1, 12,
/// 13, 18, 19) a dark blue-green at 0.99 (`_DAT_10161850`, `_DAT_10168460`, `_DAT_101584f8`, `_DAT_10168eb8`), lava's (2, 3) red,
/// type 4's a dark green at 1, the toxic's (6, 7) bright green at 1, type 8's brown, type 10's the water's at 0.98; none under the
/// star water and the rest.
pub fn under_water_fog(kind: u32) -> Option<([f32; 3], f32)> {
    Some(match kind {
        0 | 1 | 12 | 13 | 18 | 19 => ([0.1, 0.3, 0.25], 0.99),
        2 | 3 => ([1.0, 0.0, 0.0], 0.99),
        4 | 5 => ([0.062, 0.114, 0.065], 1.0),
        6 | 7 => ([0.154, 0.991, 0.02], 1.0),
        8 | 9 => ([0.2, 0.1175, 0.0545], 0.99),
        10 | 11 => ([0.1, 0.3, 0.25], 0.98),
        _ => return None,
    })
}

/// The light of a playfield without a ground (a shop, a dungeon, a mission's building), as the scene's scripted lighting:
/// the effect scripts' ambient (the indoor default's `AmbientLightCurrent` is 0.01; the shader keeps the area's ambient as
/// its floor, `AddAmbientLight` taking each channel's maximum) and no directional light. The original makes its one
/// directional light (`VisualAmbientLight_t::ConstructDirectionalLights`) only for the environment types 0 and 7 to 13
/// (Gamecode FUN_100b2478's switch: the playfields with a ground); type 1 to 4, every playfield of rooms
/// (`playfield::sky_scripts`), gets none, and the indoor scripts have no `GroundLightCurrent` to colour one either. Until
/// 2026-12-06 the client lit them with its own outdoor default instead — a sky light from above and a sun from the side at
/// full day — which washed the Phasefront Display's white floors and vehicles out to flat white (the user's "the lighting
/// sucks"); its area ambient is 150 of 255.
pub(crate) fn indoor_lighting(frame: Option<&crate::fxs::visuals::Frame>) -> ([f32; 3], [f32; 3]) {
    (frame.map_or([0.0; 3], |f| f.lights.ambient), [0.0; 3])
}

/// The fog the sky's fogged draws fade into, as the world's shader has it (`mao_render`'s `draw`, `mesh.wgsl`): its colour,
/// start and end, and whether it grows evenly with the distance: the frame's gathered fog (the original's `VisualFog_t`:
/// the area's fogs and the effect scripts' atmosphere, `AddFog`; from the near plane, 0.2, to the far one drawn in by
/// the density; even), else none. (Until 2026-11-22 the atmosphere's fog was not gathered: its colour alone hazed the sky
/// from a seventh of the view distance out, so the Shadowlands' vortex kept its dark blues where the original's is pale.)
fn sky_fog(scene: &Scene) -> Option<([f32; 3], f32, f32, bool)> {
    match scene.area_fog {
        Some((colour, density)) if density > 0.0 => {
            let (near, far) = (0.2f32, scene.fog.1);
            let end = if far - near > 5.0 { far - (far - near - 5.0) * density.min(1.0) } else { far };
            Some((colour, near, end, true))
        }
        _ => None,
    }
}

/// The `FogMode` option (`VisualFog_t::SetFogMode`, DisplaySystem 0x10058409, called with the preference's value when it
/// changes): at 0 the frame's gathered density is a tenth; the fog is not turned off, the mode kept is 3 as for every
/// other value, and the values 1 to 3 draw alike.
fn fog_mode(fog: Option<([f32; 3], f32)>, mode: Option<f64>) -> Option<([f32; 3], f32)> {
    let factor = if mode == Some(0.0) { 0.1 } else { 1.0 };
    fog.map(|(colour, density)| (colour, density * factor))
}

/// The fog's start and end for a view distance: the haze begins a seventh of the way out (250 of the default 1800), or at 40.
/// How solid the player's own character is drawn with the camera `distance` from its head
/// (`VisualCATMesh_t::RefreshAlpha`, DisplaySystem.dll 0x10073b7f, as the drop-in ports it; only the client's own
/// character has the flag that fades it, N3.dll 0x1001a0d9): 1 from the start distance on, falling to the floor,
/// one less the "end alpha", at the end distance (the nearer of the two) and nearer.
pub fn own_fade(distance: f32, start: f32, end: f32, end_alpha: f32) -> f32 {
    let (far, near, floor) = (start, end.min(start), 1.0 - end_alpha);
    if distance >= far {
        1.0
    } else if distance > near {
        (distance - near) / (far - near) * (1.0 - floor) + floor
    } else {
        floor
    }
}

/// The game camera's front and back planes (N3 `n3EngineClient_t::CreateCamera` 0x10007842: the front 0.2; the
/// `ViewDistance` callback FUN_1001fc91: the back the view distance, at least the front plus 50), `distance` the view
/// distance in metres (the preference's share × 1000, as the options window sets it).
pub fn game_clip(distance: f32) -> (f32, f32) {
    let front = 0.2f32;
    (front, distance.max(front + 50.0))
}

pub fn fog_for(distance: f32) -> (f32, f32) {
    ((distance / 7.2).max(40.0), distance)
}

/// Shows the window the way `mode` says: a framed window, a borderless one
/// covering the screen, or exclusive fullscreen at the monitor's best video
/// mode (falling back to borderless where there is none).
/// How the window's pictures are handed over: waiting for the monitor's refresh with `vsync`, else as they come
/// (Immediate, else Mailbox, else the always-available Fifo).
fn present_mode(surface: &wgpu::Surface, gpu: &Gpu, vsync: bool) -> wgpu::PresentMode {
    if vsync {
        return wgpu::PresentMode::Fifo;
    }
    let modes = surface.get_capabilities(&gpu.adapter).present_modes;
    [wgpu::PresentMode::Immediate, wgpu::PresentMode::Mailbox].into_iter().find(|m| modes.contains(m)).unwrap_or(wgpu::PresentMode::Fifo)
}

/// Whether the window lies over a span of monitors (`span.rs`): a window with no frame that is not in winit's
/// fullscreen, so what asks `Window::fullscreen` to tell a framed window asks this too.
static SPANNED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The framed window's inside and place from before it was put over a span, to give back when the span is left.
static BEFORE_SPAN: std::sync::Mutex<Option<((u32, u32), Option<(i32, i32)>)>> = std::sync::Mutex::new(None);

pub(crate) fn spanned() -> bool {
    SPANNED.load(std::sync::atomic::Ordering::Relaxed)
}

/// The monitors as rectangles, the one the window is on, and the system's handles for them (none for the monitors
/// `MAO_MONITORS` names in the system's place, where the window's own is the one its middle is on).
struct Screens {
    rects: Vec<crate::span::Rect>,
    own: usize,
    handles: Vec<winit::monitor::MonitorHandle>,
}

fn screens_of(window: &Window) -> Screens {
    if let Some(rects) = crate::span::pretended() {
        let size = window.outer_size();
        let middle = window.outer_position().map_or((i32::MIN, i32::MIN), |p| (p.x + size.width as i32 / 2, p.y + size.height as i32 / 2));
        let own = crate::span::at(middle, &rects);
        return Screens { rects, own, handles: Vec::new() };
    }
    let handles: Vec<winit::monitor::MonitorHandle> = window.available_monitors().collect();
    let rects = handles.iter().map(|m| (m.position().x, m.position().y, m.size().width, m.size().height)).collect();
    let own = window.current_monitor().or_else(|| window.primary_monitor()).and_then(|own| handles.iter().position(|m| *m == own)).unwrap_or(0);
    Screens { rects, own, handles }
}

/// The desk as the settings draw it: the monitors' rectangles and names, and the one the window is on.
pub(crate) fn desk(window: &Window) -> crate::span::Desk {
    let screens = screens_of(window);
    let names = screens.handles.iter().map(|m| m.name().unwrap_or_default()).collect();
    crate::span::Desk { screens: screens.rects, names, own: screens.own }
}

/// Puts the window over the span of the chosen monitors: no frame, the span's place and size. `false`, with the
/// window left as it is, where the span is one monitor (the borderless mode covers it as ever) and where it is larger
/// than the graphics device draws or the system places no windows, which the chat and the log are told.
fn span_window(window: &Window, span: &crate::span::Span, fill: bool) -> bool {
    match crate::span::verdict(span, fill, crate::span::limit()) {
        crate::span::Verdict::Taken => {}
        crate::span::Verdict::Lone => return false,
        crate::span::Verdict::TooLarge => {
            let text = crate::span::too_large(span, fill, crate::span::limit());
            eprintln!("{text}");
            crate::span::tell(text);
            return false;
        }
    }
    // (a system that tells no window its place lets none be placed either, as Wayland: the span cannot be taken)
    if window.outer_position().is_err() {
        let text = "This system does not let a program place its window (Wayland): the game covers one monitor.".to_string();
        eprintln!("{text}");
        crate::span::tell(text);
        return false;
    }
    window.set_fullscreen(None);
    if !SPANNED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        let inner = window.inner_size();
        let place = window.outer_position().ok().map(|p| (p.x, p.y));
        *BEFORE_SPAN.lock().unwrap_or_else(|e| e.into_inner()) = Some(((inner.width, inner.height), place));
    }
    let rect = span.taken(fill);
    crate::span::untell();
    window.set_decorations(false);
    window.set_outer_position(winit::dpi::PhysicalPosition::new(rect.0, rect.1));
    let _ = window.request_inner_size(PhysicalSize::new(rect.2, rect.3));
    eprintln!("the window spans {} at {},{}", crate::span::note(span, fill), rect.0, rect.1);
    true
}

/// Takes the window off a span: its frame back, and the inside and place it had before.
fn leave_span(window: &Window) {
    if !SPANNED.swap(false, std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    window.set_decorations(true);
    if let Some((inner, place)) = BEFORE_SPAN.lock().unwrap_or_else(|e| e.into_inner()).take() {
        let _ = window.request_inner_size(PhysicalSize::new(inner.0, inner.1));
        if let Some(place) = place {
            window.set_outer_position(winit::dpi::PhysicalPosition::new(place.0, place.1));
        }
    }
}

/// Puts the window in a mode. `chosen` is the settings' monitors for the borderless and full-screen modes
/// (`span::Chosen`): borderless covers them all with one window without a frame ([`span_window`]: `fill` for every
/// monitor filled, else the height they share), and where they come to one monitor, that one as ever; full screen
/// takes the first of them (the exclusive mode is one monitor's). A monitor chosen that is not there is left out,
/// and with none there the window's own is taken.
pub(crate) fn apply_mode(window: &Window, mode: WindowMode, chosen: &crate::span::Chosen, fill: bool) {
    let screens = screens_of(window);
    let span = crate::span::chosen_span(chosen, screens.own, &screens.rects);
    // (the one monitor a mode of one takes: the span's when it is one, else the first chosen; none: the window's own)
    let one = if span.members.len() == 1 && !matches!(chosen, crate::span::Chosen::Own) { span.members.first().copied() } else { crate::span::one(chosen, screens.rects.len()) };
    let chosen = one.and_then(|i| screens.handles.get(i).cloned());
    // (whether the game owns the screen, which `/start` asks: set true below where the exclusive mode is taken)
    crate::chatwindow::EXCLUSIVE.store(false, std::sync::atomic::Ordering::Relaxed);
    // (the desk, for the settings' picture of it)
    let _ = crate::ui::set_desk(desk(window));
    if mode == WindowMode::Borderless && span_window(window, &span, fill) {
        return;
    }
    leave_span(window);
    match mode {
        WindowMode::Windowed => {
            window.set_fullscreen(None);
            window.set_decorations(true);
            keep_on_screen(window);
        }
        WindowMode::Borderless => window.set_fullscreen(Some(Fullscreen::Borderless(chosen))),
        WindowMode::Fullscreen => {
            let best = chosen.or_else(|| window.current_monitor()).and_then(|monitor| {
                let size = monitor.size();
                monitor.video_modes().filter(|m| m.size() == size).max_by_key(|m| (m.refresh_rate_millihertz(), m.bit_depth()))
            });
            match best {
                Some(video_mode) => {
                    window.set_fullscreen(Some(Fullscreen::Exclusive(video_mode)));
                    crate::chatwindow::EXCLUSIVE.store(true, std::sync::atomic::Ordering::Relaxed);
                }
                None => {
                    eprintln!("no exclusive video mode for this monitor: using a borderless window instead");
                    window.set_fullscreen(Some(Fullscreen::Borderless(None)));
                }
            }
        }
    }
}

/// The taskbar's height a framed window is kept above, in the monitor's points, where the system does not say its work
/// area ([`work_area`]: on other systems than Windows): Windows 11's own taskbar along the bottom.
const TASKBAR_POINTS: f64 = 48.0;

/// The monitor's work area (left, top, width, height in pixels: the screen less the taskbar, wherever it stands and
/// however big, or hidden), as DisplaySystem.dll's windowed start reads it (FUN_10002c67: `MonitorFromWindow`,
/// `GetMonitorInfo`, `rcWork`). `None` where the system cannot say.
#[cfg(windows)]
#[allow(unsafe_code)]
fn work_area(monitor: &winit::monitor::MonitorHandle) -> Option<(i32, i32, u32, u32)> {
    use winit::platform::windows::MonitorHandleExtWindows;
    use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITORINFO};
    let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, rcMonitor: windows_sys::Win32::Foundation::RECT { left: 0, top: 0, right: 0, bottom: 0 }, rcWork: windows_sys::Win32::Foundation::RECT { left: 0, top: 0, right: 0, bottom: 0 }, dwFlags: 0 };
    // SAFETY: the handle is winit's live monitor's, and `info` is a MONITORINFO of its own size, written by the call only.
    let ok = unsafe { GetMonitorInfoW(monitor.hmonitor(), &mut info) };
    let r = info.rcWork;
    (ok != 0 && r.right > r.left && r.bottom > r.top).then(|| (r.left, r.top, (r.right - r.left) as u32, (r.bottom - r.top) as u32))
}

#[cfg(not(windows))]
fn work_area(_monitor: &winit::monitor::MonitorHandle) -> Option<(i32, i32, u32, u32)> {
    None
}

/// A framed window's inside and place kept on its monitor, as DisplaySystem.dll's windowed start does
/// (`D3DDisplaySystem_t` slot 3, FUN_10002c67): the framed window no wider and no taller than the monitor's work area
/// (the inside the smaller by as much), at its place when it fits there and else centred in it. `frame` is what the
/// frame adds to the inside, `place` the framed window's top left, `area` the work area (left, top, width, height).
/// The inside's size and the framed window's place.
pub fn fit_window(inner: (u32, u32), frame: (u32, u32), place: (i32, i32), area: (i32, i32, u32, u32)) -> ((u32, u32), (i32, i32)) {
    let outer = ((inner.0 + frame.0).min(area.2.max(frame.0 + 1)), (inner.1 + frame.1).min(area.3.max(frame.1 + 1)));
    let inner = (outer.0 - frame.0, outer.1 - frame.1);
    let (right, bottom) = (area.0 as i64 + area.2 as i64, area.1 as i64 + area.3 as i64);
    let fits = place.0 >= area.0 && place.1 >= area.1 && place.0 as i64 + outer.0 as i64 <= right && place.1 as i64 + outer.1 as i64 <= bottom;
    let place = if fits { place } else { (area.0 + (area.2.saturating_sub(outer.0) / 2) as i32, area.1 + (area.3.saturating_sub(outer.1) / 2) as i32) };
    (inner, place)
}

/// Keeps a framed window on its monitors ([`fit_window`]): a size set larger than the screen made a window that ran off
/// it, which Windows then cut down to its largest size, and moved, at the first touch of a corner. The original keeps
/// it to the one monitor's work area; here the window may cross the monitors that line up with its own
/// (`span::framed_area`: their room), so it can be drawn out over a row of them.
pub(crate) fn keep_on_screen(window: &Window) {
    let screens = screens_of(window);
    if screens.rects.is_empty() {
        return;
    }
    let span = crate::span::of(screens.own, &screens.rects);
    let (inner, outer) = (window.inner_size(), window.outer_size());
    let frame = (outer.width.saturating_sub(inner.width), outer.height.saturating_sub(inner.height));
    // (a window with no place yet, as one not shown on some systems: centred)
    let place = window.outer_position().map_or((i32::MIN, i32::MIN), |p| (p.x, p.y));
    // (each monitor's work area: the system's, else the monitor less a guessed taskbar; a pretended monitor whole)
    let mut told = true;
    let mut area_of = |i: usize| match screens.handles.get(i) {
        Some(monitor) => work_area(monitor).unwrap_or_else(|| {
            told = false;
            let (at, size) = (monitor.position(), monitor.size());
            let taskbar = (TASKBAR_POINTS * monitor.scale_factor()).round() as u32;
            (at.x, at.y, size.width, size.height.saturating_sub(taskbar))
        }),
        None => screens.rects[i],
    };
    let own = area_of(screens.own);
    let areas: Vec<crate::span::Rect> = span.members.iter().map(|&i| area_of(i)).collect();
    let area = crate::span::framed_area((outer.width, outer.height), place, own, crate::span::room(span.row, &areas));
    let system = told.then_some(());
    let (fitted, moved) = fit_window((inner.width, inner.height), frame, place, area);
    if fitted != (inner.width, inner.height) {
        let source = if system.is_some() { "the system's" } else { "a guessed" };
        eprintln!("the window's size {}x{} is larger than the screen: {}x{} ({source} work area {},{} {}x{})", inner.width, inner.height, fitted.0, fitted.1, area.0, area.1, area.2, area.3);
        let _ = window.request_inner_size(PhysicalSize::new(fitted.0, fitted.1));
    }
    if moved != place {
        window.set_outer_position(winit::dpi::PhysicalPosition::new(moved.0, moved.1));
    }
}

/// The file of the framed window's kept place, beside the settings: the original's `DisplayXPos` / `DisplayYPos`
/// distributed values (MainPrefs.xml / LoginPrefs.xml, -1 and -1 by default), one `name = value` line each.
fn place_file() -> std::path::PathBuf {
    Settings::local_file("display.ini")
}

/// The kept place's text: `DisplayXPos` and `DisplayYPos`.
pub fn place_text(place: (i32, i32)) -> String {
    format!("DisplayXPos = {}\nDisplayYPos = {}\n", place.0, place.1)
}

/// The kept place read from its text; `None` when a value is missing.
pub fn place_from_text(text: &str) -> Option<(i32, i32)> {
    let value = |name: &str| text.lines().filter_map(|l| l.split_once('=')).find(|(k, _)| k.trim() == name).and_then(|(_, v)| v.trim().parse::<i32>().ok());
    Some((value("DisplayXPos")?, value("DisplayYPos")?))
}

/// The framed window's kept place, as the original reads `DisplayXPos` / `DisplayYPos` at its windowed start
/// (FUN_10002c67); `None` before one was ever kept (the original's -1, -1, which it then centres).
pub fn kept_place() -> Option<(i32, i32)> {
    std::fs::read_to_string(place_file()).ok().as_deref().and_then(place_from_text)
}

/// Keeps the framed window's place for the next start, as the original's display does when it is let go
/// (FUN_10001bd2, from `D3DDisplaySystem_t`'s destructor FUN_10001e3e: `GetWindowPlacement`'s restored place into
/// `DisplayXPos` / `DisplayYPos`). Only a framed window that is neither minimised nor maximised is kept (its restored
/// place is the one it has then; winit does not give the restored place of a minimised or maximised window).
pub(crate) fn keep_place(window: &Window) {
    if window.fullscreen().is_some() || spanned() || window.is_minimized() == Some(true) || window.is_maximized() {
        return;
    }
    let Ok(at) = window.outer_position() else { return };
    if let Err(e) = std::fs::write(place_file(), place_text((at.x, at.y))) {
        eprintln!("can't keep the window's place in {}: {e}", place_file().display());
    }
}

/// Whether a framed window at `place` of `outer` size lies on the screens (`screens`: each monitor's left, top, width and
/// height), as the original's test of the kept place against the virtual screen (FUN_10002c67: the union of the
/// monitors' rectangles).
pub fn on_the_screens(place: (i32, i32), outer: (u32, u32), screens: &[(i32, i32, u32, u32)]) -> bool {
    let Some(first) = screens.first() else { return false };
    let (mut left, mut top, mut right, mut bottom) = (first.0 as i64, first.1 as i64, first.0 as i64 + first.2 as i64, first.1 as i64 + first.3 as i64);
    for s in &screens[1..] {
        left = left.min(s.0 as i64);
        top = top.min(s.1 as i64);
        right = right.max(s.0 as i64 + s.2 as i64);
        bottom = bottom.max(s.1 as i64 + s.3 as i64);
    }
    place.0 as i64 >= left && place.1 as i64 >= top && place.0 as i64 + outer.0 as i64 <= right && place.1 as i64 + outer.1 as i64 <= bottom
}

/// Places a framed window as the original's windowed start does (FUN_10002c67): at `kept` when the framed window lies on
/// the screens there, else centred on its monitor's work area. (Its size is already kept to the work area:
/// [`keep_on_screen`].)
pub(crate) fn place_window(window: &Window, kept: Option<(i32, i32)>) {
    if window.fullscreen().is_some() || spanned() {
        return;
    }
    let outer = window.outer_size();
    let screens: Vec<(i32, i32, u32, u32)> = window.available_monitors().map(|m| (m.position().x, m.position().y, m.size().width, m.size().height)).collect();
    let place = match kept.filter(|&k| on_the_screens(k, (outer.width, outer.height), &screens)) {
        Some(k) => k,
        None => {
            let Some(monitor) = window.current_monitor().or_else(|| window.primary_monitor()) else { return };
            let area = work_area(&monitor).unwrap_or_else(|| {
                let (at, size) = (monitor.position(), monitor.size());
                (at.x, at.y, size.width, size.height.saturating_sub((TASKBAR_POINTS * monitor.scale_factor()).round() as u32))
            });
            (area.0 + (area.2.saturating_sub(outer.width) / 2) as i32, area.1 + (area.3.saturating_sub(outer.height) / 2) as i32)
        }
    };
    window.set_outer_position(winit::dpi::PhysicalPosition::new(place.0, place.1));
}

/// The frames presented so far (the first few: see `MAO_WINDOW_UP`).
static FRAMES_SHOWN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// The login's loading screen was told to go.
static LOAD_CLOSED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// A window's place from `x,y`.
pub fn window_at(text: &str) -> Option<(i32, i32)> {
    let (x, y) = text.split_once(',')?;
    Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
}

pub fn window(model: Model, textures: Textures, live: Option<Live>) -> Result<(), String> {
    let event_loop = EventLoop::new().map_err(|e| e.to_string())?;
    let mut settings = Settings::load();
    // (in the game: the keys the character rebound in the original client, over this client's own: `keybindings.rs`)
    if let (true, Some(character), Some(game)) = (live.is_some(), crate::layout::character(), crate::theme::game_dir()) {
        crate::keybindings::apply(&mut settings.keymap, character, game);
    }
    crate::ui::set_debug_overlay(settings.debug_overlay);
    crate::font::set_enabled(settings.original_font);
    let mut app = App { model, textures, live, state: None, dragging: false, last: (0.0, 0.0), buttons: [false; 2], look_right: None, heading: 0.0, behind_set: false, world_in: false, last_follow: std::time::Instant::now(), auras: Vec::new(), placed: Default::default(), placed_trails: Default::default(), pulses: Default::default(), fx_clock: std::time::Instant::now(), bursts: Vec::new(), shots: Vec::new(), gun_fired: Vec::new(), gunshots: Vec::new(), blade_struck: Vec::new(), blade_sparks: Vec::new(), blade_trails: Default::default(), special_struck: Vec::new(), special_strikes: Vec::new(), special_charges: Vec::new(), flares: Vec::new(), bolts: Vec::new(), wrecks_due: Vec::new(), wrecks: Vec::new(), flare1s: Vec::new(), falls: None, statel_effects: Vec::new(), lamps: Vec::new(), area_fog_base: None, sky: Default::default(), tried_sprites: Default::default(), effect_meshes: Default::default(), mesh_sheets: Default::default(), fxs_frame: None, script_meshes: Default::default(), named_sheets: Default::default(), sky_labels: Vec::new(), trails: Default::default(), motions: Default::default(), shake: (0.0, 0), own_base: [0.0; 3], own_velocity: [0.0; 3], own_at: std::time::Instant::now(), own_turn: 0.0, own_steerable: false, follow_turn: 0.0, own_tween: Default::default(), own_height: Default::default(), own_floor: None, own_tag_height: None, steered_to: None, ground: None, zones: None, collision: None, camera_body: crate::vehicle::Body::without_gravity(), look_target: Default::default(), interior: None, rooms_shown: Vec::new(), room_hint: None, attractor_at: std::time::Instant::now(), casters: Vec::new(), character_parts: Vec::new(), highlight_runs: Default::default(), highlight_fades: Default::default(), follow_shift: [0.0; 3], environment: Default::default(), quake: Default::default(), quake_offset: [0.0; 3], wind: Default::default(), weather_fx: Default::default(), storms: Default::default(), confetti: Default::default(), motes: Default::default(), breath: Default::default(), footprints: Default::default(), sway: Default::default(), underwater: Default::default(), wind_at: std::time::Instant::now(), perf_memory_at: std::time::Instant::now() - std::time::Duration::from_secs(10), daylight: 1.0, steering: crate::camera::SteeringCamera::new(camera_mode(&settings.camera_mode)), mouse_look: (0.0, 0.0), wheel: 0.0, cam_reset: false, sight_kept: Vec::new(), sight_frame: 0, applied_shadows: settings.shadows, applied_vsync: settings.vsync, focused: true, frame_due: std::time::Instant::now(), keys: Input::default(), last_sent: Input::default(), settings, modifiers: Default::default(), held: Default::default(), script_moves: Default::default(), camera_script: crate::test_hooks::var("MAO_CAMERA_SCRIPT").map_or_else(Vec::new, |v| v.split(',').filter_map(|s| s.split_once(':').and_then(|(t, c)| Some((t.trim().parse().ok()?, c.trim().to_string())))).collect()), script_clock: std::time::Instant::now(), script_held: Vec::new(), home: None, preferred: None, hud: Hud::default(), moved: 0.0, pointer: Default::default(), screenshot: false, autorun: false, logged_out: false, connection_failed: None, own_alpha: 1.0, input_stopped: false, pad: Default::default(), pad_reader: None, pad_held: Vec::new(), pad_look: 0.0, pad_steering: false, pad_pointer: (0.0, 0.0), pad_at: std::time::Instant::now() };
    // (entering the game: the loading screen, `ServerLogin3DModule_t::InitialiseMessage`)
    if app.live.is_some() {
        // (started from the character list, whose window has had the screen up since the character's ticket came: it
        // goes on from there, `loading::since` the clock then)
        let since = crate::loading::since().map(|since| crate::loading::elapsed_since(since, crate::loading::clock_millis()));
        crate::loading::begin_since(since.unwrap_or_default(), crate::loading::FADE_IN, crate::loading::FADE_OUT);
    }
    event_loop.run_app(&mut app).map_err(|e| e.to_string())?;
    // (the game closing, `FlowControlModule_t::ActivateGameClosing`: `ControlCenterModule_c::SaveUserConfig`, where the windows
    // are written down at once)
    crate::layout::flush();
    if app.logged_out {
        if let Some(why) = &app.connection_failed {
            // (the window and its frames went on, so nothing but the log would say why the game is gone)
            eprintln!("the game's connection thread failed: {why} (see {})", crate::crash::log_path().display());
            drop(app.state.take());
            crate::crash::tell(&format!("Modern Anarchy Online ran into an error and lost its connection to the game.\n\n{why}"));
        }
        // (the launcher that started the game sees this code and shows the character screen again)
        crate::crash::end("game", app.connection_failed.as_ref().map(|why| format!("the connection thread failed: {why}")).as_deref());
        std::process::exit(crate::launcher::LOGGED_OUT);
    }
    Ok(())
}

/// The heading (about the vertical, 0 along the server's +Z) a camera at `yaw` looks along, and the yaw
/// of a camera right behind a character facing `heading`. (The same function both ways.)
/// Does what a hotbar action says: use an item from the backpack, or attack.
fn fire_action(action: &crate::hotbar::Action, keys: &mut Input, hud: &mut Hud) {
    match action {
        crate::hotbar::Action::Attack => keys.commands[4] = keys.commands[4].wrapping_add(1),
        crate::hotbar::Action::Special { id, .. } => keys.special = (keys.special.0.wrapping_add(1), *id),
        crate::hotbar::Action::Social { id, .. } => keys.social = (keys.social.0.wrapping_add(1), *id),
        crate::hotbar::Action::Nano { id, .. } => keys.cast = (keys.cast.0.wrapping_add(1), *id),
        // (FUN_100d833f: the macro's line carried out as typed; one whose number has no macro does nothing ("Broken
        // macro" is only its name on the bar, FUN_10042193))
        crate::hotbar::Action::Macro { id, .. } => {
            crate::macros::press(*id);
        }
        crate::hotbar::Action::Item { id, name, .. } => {
            // The first stack of that item (the backpack before anything worn).
            let found = hud.gear.iter().filter(|i| i.item_id == *id).max_by_key(|i| i.slot >= mao_net::inventory::BACKPACK_FIRST).map(|i| i.slot);
            match found {
                Some(slot) => keys.fire = (keys.fire.0.wrapping_add(1), slot),
                None => hud.say(format!("{name} is not in your inventory")),
            }
        }
    }
}

/// A press of slot `slot` of the shown hotbar: fire, or tell the player it is not ready (the press is queued).
fn press_slot(ui: &mut Ui, slot: usize, keys: &mut Input, hud: &mut Hud) {
    let now = ui.now();
    match ui.hotbars.press(slot, now) {
        crate::hotbar::Press::Fire(action) => fire_action(&action, keys, hud),
        crate::hotbar::Press::NotReady(message) => hud.say(message),
        crate::hotbar::Press::Empty => {}
    }
}

/// How far the mouse turns the character and the camera, in radians a count, at the default `MouseTurnSensitivity` (10):
/// GUI.dll FUN_1002ccbe takes the counts over 1000 (InputConfig_t's FrameProcess, 0x1001b253) times that preference,
/// and N3.dll's `MouseCameraControl` turns by them in radians. Until 2026-11-18 a fixed 0.005, half the original's.
#[cfg(test)]
const MOUSE_TURN: f32 = 0.01;

/// [`MOUSE_TURN`] by the player's `MouseTurnSensitivity` (1 to 20), read at every motion as the original reads it.
fn mouse_turn() -> f32 {
    crate::prefs::get("MouseTurnSensitivity").unwrap_or(10.0) as f32 / 1000.0
}

/// A flying character's elevation after the mouse pitched it by `by` radians (N3.dll's `n3Dynel_t::VehicleForwardUpdate`,
/// 0x10004ebd, which `N3Msg_MovementChanged` calls for the mouse's 0x2b): the body is turned about its own right axis, and
/// the turned rotation is kept only while the level part of the new forward still points the way the old one's did, their
/// product above 0.001 (0x1003c8a0); a turn that fails is dropped whole, not cut short. The level part of the forward is the
/// cosine of the elevation, so the elevation stops just short of straight up or down (88.2° by small steps) and never
/// passes it. (As in the original, a large step can come nearer the pole than small ones can leave again: from there only a
/// step back below `acos(0.001 / cos(elevation))` is taken.)
fn fly_pitch(pitch: f32, by: f32) -> f32 {
    let turned = pitch + by;
    if pitch.cos() * turned.cos() > 0.001 {
        turned
    } else {
        pitch
    }
}

/// Where a line from the eye first goes under the ground, as a place of the game's frame (x, height, z): the line is
/// walked a quarter of a metre at a time for 300 m (`height` gives the ground under a point of the renderer's
/// frame). None when it starts under the ground or never meets it.
fn ground_on_line(from: mao_render::glam::Vec3, along: mao_render::glam::Vec3, height: &dyn Fn(f32, f32) -> f32) -> Option<[f32; 3]> {
    if from.z <= height(from.x, from.y) {
        return None;
    }
    (1..1200).map(|k| from + along * (k as f32 * 0.25)).find(|p| p.z <= height(p.x, p.y)).map(|p| [p.x, height(p.x, p.y), p.y])
}

/// The character's heading after the right button's steering moved the mouse `across` radians (the counts times
/// [`mouse_turn`], positive to the right): `face` is where the steering has it so far, `None` at its first movement,
/// which starts from the character's own `heading`. The original hands the across movement to the character, not the
/// camera (`N3Msg_MouseMovement`, Gamecode 0x100196b3: the movement 0x2b turns the character by it, the camera gets
/// `MouseCameraControl(0, up)`), and a locked or rubber camera comes round behind the character by itself; right is
/// the way the heading grows, as with the turn keys. Until 2026-11-21 the movement turned the camera and the character
/// was set to face it: a locked or rubber camera keeps its place relative to the character's back, so each turn was
/// taken twice and the offset grew with every drag (the tester's "can't turn sharply, character continues to drift").
fn steered_face(face: Option<f32>, heading: f32, across: f32) -> f32 {
    face.unwrap_or(heading) + across
}

/// How far the frame turns the player's own body (and the camera behind it) on from the heading the last update drew it
/// at, `ahead` seconds after that update (radians, the way the heading grows): to the heading the mouse has steered to
/// (`face`) while the character takes the steering, else on at the turn keys' rate. The network thread sends its picture
/// of the world thirty times a second; until 2026-11-30 the body and the camera turned only with it, in steps a mouse's
/// steering made plain at a high frame rate, and the position, carried on along the update's motion, went off the new way
/// with every update (a player's "very laggy as soon as I move, the character's orientation moves as well" at 144 fps).
fn own_turned(heading: f32, face: Option<f32>, steerable: bool, turn: f32, ahead: f32) -> f32 {
    match face {
        Some(face) if steerable => (face - heading + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI,
        _ => turn * ahead,
    }
}

/// The update's motion (x, _, z of the server's frame) turned by `by` radians as the heading turns: a forward motion along
/// the heading stays along the turned heading (`net::vehicle_step` walks along `(sin, cos)` of the heading).
fn turned_motion(v: [f32; 3], by: f32) -> [f32; 3] {
    let (s, c) = by.sin_cos();
    [v[0] * c + v[2] * s, v[1], v[2] * c - v[0] * s]
}

fn heading_from_yaw(yaw: f32) -> f32 {
    (-yaw.cos()).atan2(-yaw.sin())
}

fn yaw_behind(heading: f32) -> f32 {
    heading_from_yaw(heading)
}

/// The settings' camera mode as the original's `PreferredCameraMode`: "trail" is the free camera (1), "rubber" the one
/// that steers behind the character (2), "lock" the one held behind it (3). Any other name is the locked camera, the
/// preference's own default when nothing is preferred (3: GUI.dll's `IndependentPrefs_t` table).
fn camera_mode(name: &str) -> crate::camera::Mode {
    match name {
        "trail" => crate::camera::Mode::Free,
        "rubber" => crate::camera::Mode::Rubber,
        _ => crate::camera::Mode::Locked,
    }
}

/// Whether a key pressed passes while the game takes no input (the own character dead): `InputConfig_t::FrameProcess`
/// (GUI.dll 0x1001b253) keeps of the frame's inputs only 0x8002a and 0xe002f, the original's key numbers with Shift
/// 0x20000, Ctrl 0x40000 and Alt 0x80000: Alt+F4 and Shift+Ctrl+Alt+F9, with no other of the three held.
fn passes_input_stop(key: PhysicalKey, modifiers: winit::keyboard::ModifiersState) -> bool {
    let held = (modifiers.shift_key(), modifiers.control_key(), modifiers.alt_key());
    matches!((key, held), (PhysicalKey::Code(KeyCode::F4), (false, false, true)) | (PhysicalKey::Code(KeyCode::F9), (true, true, true)))
}

/// Whether an event is something the player does (a key or a mouse button pressed, a wheel step, typed text), which a
/// window not in front does not take; a release, a pointer move, a resize and the like are not.
fn is_press(event: &WindowEvent) -> bool {
    match event {
        WindowEvent::KeyboardInput { event, .. } => event.state == ElementState::Pressed,
        WindowEvent::MouseInput { state, .. } => *state == ElementState::Pressed,
        WindowEvent::MouseWheel { .. } => true,
        WindowEvent::Ime(ime) => matches!(ime, winit::event::Ime::Preedit(..) | winit::event::Ime::Commit(_)),
        _ => false,
    }
}

/// Where a line (from `from`, along the unit `dir`) first meets an upright cylinder standing at `feet` (Z up), as a
/// distance along it; none when it misses or meets it behind the start.
impl App {
    /// Whether the window is the one in front: it has the keyboard, or a web page laid over it has (WebView2's page is
    /// a window of its own, and a click into it takes the game window's focus without putting another program in front).
    fn in_front(&self) -> bool {
        #[cfg(any(windows, target_os = "macos"))]
        if self.state.as_ref().and_then(|w| w.page.as_ref()).is_some_and(|p| p.has_keyboard()) {
            return true;
        }
        self.focused
    }

    /// The movement keys as they are held, by the keyboard and by a controller, handed to the game.
    fn send_moves(&mut self) {
        let held = |a: Action| self.held.contains(&a) || self.pad_held.contains(&a);
        self.keys.forward = held(Action::Forward) || self.autorun;
        self.keys.back = held(Action::Back);
        self.keys.jump = held(Action::Jump);
        self.keys.turn = held(Action::TurnRight) as i8 - held(Action::TurnLeft) as i8;
        self.keys.strafe = held(Action::StrafeRight) as i8 - held(Action::StrafeLeft) as i8;
        if let Some(live) = &self.live {
            let _ = live.input.send(self.keys);
        }
    }

    /// The controller's frame (`gamepad.rs`), while the game is played: it is read and what it asks is done the way
    /// the keyboard and the mouse do it. Its buttons are actions of the key table ([`App::act`]); its left stick
    /// holds the movement actions; its right stick turns the character as the right mouse button's drag does
    /// (`steered_face`) and looks up and down with the camera (a flying vehicle's nose instead, as the mouse's); in
    /// pointer mode it moves the mouse's pointer and presses its buttons, which go the mouse's own way through
    /// `window_event`, to the windows and to the world alike.
    fn pad_frame(&mut self, event_loop: &ActiveEventLoop) {
        let now = std::time::Instant::now();
        let dt = now.duration_since(self.pad_at).as_secs_f32().min(0.1);
        self.pad_at = now;
        let snapshot = if self.settings.gamepad && self.in_front() && !self.input_stopped { self.pad_reader.get_or_insert_with(crate::gamepad::Reader::new).as_mut().and_then(|r| r.snapshot()) } else { None };
        let Some(snapshot) = snapshot else {
            // (no controller, the setting off, the window not in front or the character dead: whatever it held is let go)
            self.pad.rest();
            self.hud.pad = self.pad.shown();
            self.pad_look = 0.0;
            let steering = std::mem::take(&mut self.pad_steering);
            if steering {
                self.keys.face = None;
            }
            if !self.pad_held.is_empty() || steering {
                self.pad_held.clear();
                self.send_moves();
            }
            return;
        };
        let out = self.pad.step(snapshot, dt);
        // (MAO_PAD_LOG=1: what the controller asks, when it asks anything)
        if out != crate::gamepad::Out::default() && std::env::var_os("MAO_PAD_LOG").is_some() {
            eprintln!("controller: {out:?}");
        }
        let shown = self.pad.shown();
        let mut redraw = shown != self.hud.pad;
        self.hud.pad = shown;
        let mut send = false;
        if out.held != self.pad_held {
            // (walking by hand ends the auto-run, as the keys do)
            if out.held.iter().any(|a| matches!(a, Action::Forward | Action::Back)) {
                self.autorun = false;
            }
            self.pad_held = out.held.clone();
            send = true;
        }
        for action in &out.pressed {
            if self.act(event_loop, *action, false) {
                return;
            }
            send = true;
        }
        if out.steer != 0.0 {
            self.keys.face = Some(steered_face(self.keys.face, self.heading, out.steer));
            self.pad_steering = true;
            send = true;
        } else if std::mem::take(&mut self.pad_steering) {
            self.keys.face = None;
            send = true;
        }
        if out.pitch != 0.0 {
            let up = if crate::prefs::on("MouseLookInverted") { -out.pitch } else { out.pitch };
            if self.hud.flying {
                self.keys.pitch = fly_pitch(self.keys.pitch, up);
                send = true;
            } else {
                self.pad_look += up;
            }
            redraw = true;
        }
        if send {
            self.send_moves();
            redraw = true;
        }
        if let Some(name) = out.open {
            if let Some(ui) = self.state.as_mut().and_then(|w| w.ui.as_mut()) {
                ui.show_named(name);
            }
            redraw = true;
        }
        // Pointer mode: the pointer, the buttons and the wheel, as the mouse's.
        let Some((id, size)) = self.state.as_ref().map(|w| (w.window.id(), w.window.inner_size())) else { return };
        if out.pointer != [0.0, 0.0] {
            // (from where the mouse's pointer is, unless only this moved it since: the parts of a pixel are kept)
            if (self.pad_pointer.0 - self.last.0).abs() > 1.5 || (self.pad_pointer.1 - self.last.1).abs() > 1.5 {
                self.pad_pointer = self.last;
            }
            self.pad_pointer = ((self.pad_pointer.0 + out.pointer[0] as f64).clamp(0.0, size.width.saturating_sub(1) as f64), (self.pad_pointer.1 + out.pointer[1] as f64).clamp(0.0, size.height.saturating_sub(1) as f64));
            let position = winit::dpi::PhysicalPosition::new(self.pad_pointer.0, self.pad_pointer.1);
            // (the system's pointer goes there too, where the system lets a program move it)
            if let Some(w) = self.state.as_ref() {
                let _ = w.window.set_cursor_position(position);
            }
            self.window_event(event_loop, id, WindowEvent::CursorMoved { device_id: DeviceId::dummy(), position });
        }
        for (right, down) in &out.clicks {
            let (state, button) = (if *down { ElementState::Pressed } else { ElementState::Released }, if *right { MouseButton::Right } else { MouseButton::Left });
            self.window_event(event_loop, id, WindowEvent::MouseInput { device_id: DeviceId::dummy(), state, button });
        }
        if out.wheel != 0.0 {
            self.window_event(event_loop, id, WindowEvent::MouseWheel { device_id: DeviceId::dummy(), delta: MouseScrollDelta::LineDelta(0.0, out.wheel), phase: winit::event::TouchPhase::Moved });
        }
        if redraw {
            if let Some(w) = self.state.as_ref() {
                w.window.request_redraw();
            }
        }
    }

    /// Does what a pressed key's action does (`repeat`: the key is held and repeating); a controller's buttons come
    /// here too (`gamepad.rs`). The movement keys are only noted as held: the caller hands them on. True when the
    /// game is to end.
    fn act(&mut self, event_loop: &ActiveEventLoop, action: Action, repeat: bool) -> bool {
        let Some(w) = self.state.as_mut() else { return false };
        // (the interface hidden: a key that wants something of it shows it again first; Escape only shows it, rather
        // than also closing windows the player has not seen since)
        if !repeat && action.shows_interface() {
            if let Some(ui) = w.ui.as_mut() {
                if ui.show() && action == Action::CloseWindows {
                    return false;
                }
            }
        }
        match action {
        Action::HideInterface if !repeat => {
            if let Some(ui) = w.ui.as_mut() {
                if !ui.show() {
                    ui.hide();
                }
            }
        }
        Action::AutoRun if !repeat => {
            self.autorun = !self.autorun;
        }
        Action::ToggleWalk if !repeat => {
            self.keys.walk_toggle = self.keys.walk_toggle.wrapping_add(1);
        }
        Action::Forward | Action::Back | Action::TurnLeft | Action::TurnRight | Action::StrafeLeft | Action::StrafeRight | Action::Jump => {
            // (walking by hand ends the auto-run)
            if matches!(action, Action::Forward | Action::Back) {
                self.autorun = false;
            }
            self.held.insert(action);
        }
        Action::NoClip if !repeat => {
            self.keys.noclip = !self.keys.noclip;
            eprintln!("walking through props: {}", if self.keys.noclip { "on" } else { "off" });
        }
        Action::CycleWindowMode | Action::ToggleFullscreen if !repeat => {
            self.settings.mode = if action == Action::CycleWindowMode {
                self.settings.mode.next()
            } else if self.settings.mode == WindowMode::Windowed {
                WindowMode::Borderless
            } else {
                WindowMode::Windowed
            };
            apply_mode(&w.window, self.settings.mode, &self.settings.monitors, self.settings.span_fill);
            eprintln!("window mode: {} (set `mode` in {} to keep it)", self.settings.mode.name(), Settings::path().display());
        }
        Action::CloseWindows if !repeat => {
            if let Some(ui) = w.ui.as_mut() {
                ui.close_with_escape();
            }
        }
        Action::SelectSelf if !repeat => {
            self.keys.select_self = self.keys.select_self.wrapping_add(1);
        }
        Action::TargetInfo if !repeat => {
            self.keys.inspect = self.keys.inspect.wrapping_add(1);
        }
        Action::Coordinates if !repeat => {
            if let Some([x, _, z]) = self.hud.position {
                let place = if self.hud.location.is_empty() { String::new() } else { format!("{}, ", self.hud.location) };
                self.hud.say(format!("{place}{x:.0}, {z:.0}"));
            }
        }
        Action::CameraToggleView if !repeat => {
            // (`ToggleCameraView`: first person and back)
            self.steering.toggle_view();
        }
        Action::Quick(n) if !repeat => {
            if let Some(&(_, _, id, name)) = crate::settings::QUICK.get(n as usize) {
                fire_action(&crate::hotbar::Action::Special { id, name: name.to_string(), icon: None }, &mut self.keys, &mut self.hud);
            }
        }
        Action::HotbarBar(n) if !repeat => {
            if let Some(ui) = w.ui.as_mut() {
                if self.settings.smart_hotbar {
                    ui.hotbars.current = (n as usize).min(crate::hotbar::BARS - 1);
                } else {
                    ui.shortcut_bars.select(n as usize, self.settings.hotbars as usize);
                    crate::shortcutbar::save(&ui.shortcut_bars);
                }
            }
        }
        Action::HotbarRow(n) if !repeat && !self.settings.smart_hotbar => {
            if let Some(ui) = w.ui.as_mut() {
                ui.shortcut_bars.row(n as usize);
                crate::shortcutbar::save(&ui.shortcut_bars);
            }
        }
        Action::HotbarSlot(n) if !repeat => {
            if let Some(ui) = w.ui.as_mut() {
                if self.settings.smart_hotbar {
                    press_slot(ui, n as usize, &mut self.keys, &mut self.hud);
                } else if let Some(action) = ui.shortcut_bars.press(n as usize) {
                    fire_action(&action, &mut self.keys, &mut self.hud);
                }
            }
        }
        // (`COMMAND_TEXT_INPUT_START_TEXT_INPUT` on Enter, `COMMAND_START_CHAT_CMD_INPUT` on `/`: the line
        // starts with the slash)
        Action::ChatInput if !repeat => {
            if let Some(ui) = w.ui.as_mut() {
                ui.chat.focus();
            }
        }
        Action::ChatCommand if !repeat => {
            if let Some(ui) = w.ui.as_mut() {
                ui.chat.type_text("/");
            }
        }
        Action::UiLarger | Action::UiSmaller => {
            self.settings.step_ui_scale(if action == Action::UiLarger { 1 } else { -1 });
            self.settings.save();
        }
        Action::HelpWindow if !repeat => {
            if let Some(ui) = w.ui.as_mut() {
                ui.help.open = !ui.help.open;
            }
        }
        Action::SearchBar if !repeat => {
            if let Some(ui) = w.ui.as_mut() {
                ui.extras.search.toggle();
            }
        }
        Action::Screenshot if !repeat => {
            self.screenshot = true;
        }
        Action::PerkWindow if !repeat => {
            if let Some(ui) = w.ui.as_mut() {
                ui.perks.open = !ui.perks.open;
            }
        }
        // (`OpenVehicleWindowMessage`: the vehicles window, when the module would make it)
        Action::VehicleWindow if !repeat => {
            if let Some(ui) = w.ui.as_mut() {
                ui.vehicles.toggle(&self.hud.stats);
            }
        }
        Action::TradeskillWindow if !repeat => {
            if let Some(ui) = w.ui.as_mut() {
                ui.tradeskill.open = !ui.tradeskill.open;
            }
        }
        Action::ProgramsWindow if !repeat => {
            if let Some(ui) = w.ui.as_mut() {
                ui.programs.open = !ui.programs.open;
            }
        }
        Action::FriendsWindow if !repeat => {
            if let Some(ui) = w.ui.as_mut() {
                ui.friends.open = !ui.friends.open;
            }
        }
        // (the original's window keys: each toggles its window, as `/toggle` does)
        Action::TeamWindow | Action::RaidWindow | Action::LftWindow | Action::ResearchWindow | Action::KnowledgeWindow | Action::DailyLoginWindow | Action::ItemShopWindow if !repeat => {
            let name = match action {
                Action::TeamWindow => "team",
                Action::RaidWindow => "raid",
                Action::LftWindow => "lft",
                Action::ResearchWindow => "research",
                Action::KnowledgeWindow => "knowledge",
                Action::DailyLoginWindow => "dailyrewards",
                _ => "itemshop",
            };
            if let Some(ui) = w.ui.as_mut() {
                let open = !ui.window_open(name);
                ui.set_window(name, open);
            }
        }
        Action::NcuWindow if !repeat => {
            if let Some(ui) = w.ui.as_mut() {
                ui.ncu.open = !ui.ncu.open;
            }
        }
        Action::SkillsWindow if !repeat => {
            if let Some(ui) = w.ui.as_mut() {
                ui.skills.open = !ui.skills.open;
            }
        }
        Action::StatsWindow if !repeat => {
            if let Some(ui) = w.ui.as_mut() {
                ui.stats.open = !ui.stats.open;
            }
        }
        Action::MapOverlay if !repeat => {
            if let Some(ui) = w.ui.as_mut() {
                ui.automap.overlay = !ui.automap.overlay;
            }
        }
        Action::ActionsWindow if !repeat => {
            if let Some(ui) = w.ui.as_mut() {
                ui.actions.open = !ui.actions.open;
                if ui.actions.open {
                    ui.actions.load_icons(&self.textures);
                }
            }
        }
        Action::MailWindow if !repeat => {
            if let Some(ui) = w.ui.as_mut() {
                ui.mail.open = !ui.mail.open;
            }
        }
        Action::MissionWindow if !repeat => {
            if let Some(ui) = w.ui.as_mut() {
                ui.mission_log.open = !ui.mission_log.open;
            }
        }
        Action::MapWindow if !repeat => {
            if let Some(ui) = w.ui.as_mut() {
                ui.automap.pf_open = !ui.automap.pf_open;
            }
        }
        Action::PlanetMapWindow if !repeat => {
            if let Some(ui) = w.ui.as_mut() {
                ui.planet.toggle();
            }
        }
        Action::WhompahWindow if !repeat => {
            if let Some(ui) = w.ui.as_mut() {
                ui.whompah_open = !ui.whompah_open;
            }
        }
        Action::InventoryWindow if !repeat => {
            if let Some(ui) = w.ui.as_mut() {
                ui.gear_open = !ui.gear_open;
            }
        }
        Action::WearWindow if !repeat => {
            if let Some(ui) = w.ui.as_mut() {
                let open = ui.window_open("wear");
                ui.set_window("wear", !open);
            }
        }
        Action::ToggleOptions if !repeat => {
            if let Some(ui) = w.ui.as_mut() {
                ui.toggle_options();
            }
        }
        Action::Quit => {
            event_loop.exit();
            return true;
        }
        Action::NextHostileTarget | Action::PrevHostileTarget | Action::NextFriendlyTarget | Action::PrevFriendlyTarget | Action::Attack | Action::SitStand | Action::Use if !repeat => {
            let slot = match action {
                Action::NextHostileTarget => 0,
                Action::PrevHostileTarget => 1,
                Action::NextFriendlyTarget => 2,
                Action::PrevFriendlyTarget => 3,
                Action::Attack => 4,
                Action::SitStand => 5,
                _ => 6,
            };
            self.keys.commands[slot] = self.keys.commands[slot].wrapping_add(1);
            if std::env::var_os("MAO_COMBAT_LOG").is_some() {
                eprintln!("combat: key {:?} -> command {slot} now {}", action, self.keys.commands[slot]);
            }
        }
        // (the rotate and zoom keys act while held: the frame reads them from `held`)
        Action::CameraRotateLeft | Action::CameraRotateRight | Action::CameraRotateUp | Action::CameraRotateDown | Action::CameraZoomIn | Action::CameraZoomOut => {}
        Action::CameraSavePreferred if !repeat => {
            self.preferred = Some(w.camera);
            eprintln!("camera saved");
        }
        Action::CameraReset if !repeat => self.cam_reset = true,
        _ => {}
        }
        false
    }
}

impl ApplicationHandler for App {
    /// The game's framed window keeps its place for the next start, as the original's display does when it is let go
    /// ([`keep_place`]); the offline views keep none.
    fn exiting(&mut self, _: &ActiveEventLoop) {
        if let (Some(_), Some(view)) = (self.live.as_ref(), self.state.as_ref()) {
            keep_place(&view.window);
        }
        // (the damage meter's fights are the character's at its next start)
        crate::damage::save();
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        let DeviceEvent::MouseMotion { delta: (dx, dy) } = event else { return };
        if self.live.is_none() || self.buttons == [false; 2] {
            return;
        }
        // (how far the mouse went while held, in its counts over 1000: past 0.02 it is a drag, not a click, as
        // ActionViewMouseHandler_c's FUN_1002ccbe counts it against 0x101aeafc)
        self.moved += (dx * dx + dy * dy).sqrt() as f32 / 1000.0;
        // (the look is the last pressed button's, and ends when either is let go: FUN_1002ce31 sets the kind at each press,
        // FUN_1002cc90 ends it at any release)
        let Some(right) = self.look_right else { return };
        if !right && !crate::prefs::on("LMBMouseLook") {
            return;
        }
        let Some(w) = self.state.as_mut() else { return };
        let turn = mouse_turn();
        if !self.keys.looking {
            self.keys.looking = true;
            if let Some(live) = &self.live {
                let _ = live.input.send(self.keys);
            }
        }
        // (`MouseLookInverted`: the option panel's Mouse page, Gamecode's `StaticMouseLookInvertCallback`)
        let invert = if crate::prefs::on("MouseLookInverted") { -1.0 } else { 1.0 };
        // (the right button turns the character, `N3Msg_MouseMovement`; with Ctrl only the camera, as the left does: FUN_1002ccbe
        // looks at the qualifiers 0xc alone)
        let steers = right && !self.modifiers.control_key();
        if steers {
            // The right button's movement across turns the character, not the camera: `steered_face`.
            self.keys.face = Some(steered_face(self.keys.face, self.heading, dx as f32 * turn));
        } else {
            // The left button's look (and the right's with Ctrl) goes to the game's camera at the next frame (across:
            // right positive; up: mouse up positive).
            self.mouse_look.0 += dx as f32 * turn;
        }
        // (flying, `N3Msg_MouseMovement` in fly mode: the right button's vertical movement pitches the vehicle, not the
        // camera, `MouseCameraControl(0, 0)`, and goes to the vehicle with the across movement, 0x2b; how far it may
        // pitch is `fly_pitch`)
        if self.hud.flying && steers {
            self.keys.pitch = fly_pitch(self.keys.pitch, -invert * dy as f32 * turn);
        } else if !steers || crate::prefs::on(if self.steering.is_first_person() { "RMBMouseLook1st" } else { "RMBMouseLook3rd" }) {
            // (the right button's up and down go to the camera only by `RMBMouseLook1st` in first person and
            // `RMBMouseLook3rd` otherwise, both on in the game's LoginPrefs.xml: N3Msg_MouseMovement's
            // `MouseCameraControl(0, up)`)
            self.mouse_look.1 -= invert * dy as f32 * turn;
        }
        if steers {
            if let Some(live) = &self.live {
                let _ = live.input.send(self.keys);
            }
        }
        w.window.request_redraw();
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.live.is_some() {
            self.pad_frame(event_loop);
        }
        // (the window is made hidden and shown once its first frame is presented; a hidden window is sent no redraws, so
        // that first frame is drawn from here)
        if let Some(id) = self.state.as_ref().filter(|w| w.window.is_visible() == Some(false)).map(|w| w.window.id()) {
            self.window_event(event_loop, id, WindowEvent::RedrawRequested);
        }
        // (`MAO_ALWAYS_REDRAW=1`: the offline views drawn frame after frame as the game is, for measuring them)
        if self.live.is_some() || std::env::var_os("MAO_ALWAYS_REDRAW").is_some() {
            // (the settings' frame limit, a lower one while the window is not in front; with none, as fast as the present
            // mode allows. The original stopped at 100 fps.)
            match crate::settings::frame_limit(self.settings.fps_limit, self.settings.background_fps, self.in_front()) {
                None => {
                    event_loop.set_control_flow(winit::event_loop::ControlFlow::Poll);
                    if let Some(w) = &self.state {
                        w.window.request_redraw();
                    }
                }
                Some(fps) => {
                    let now = std::time::Instant::now();
                    if now >= self.frame_due {
                        self.frame_due = crate::settings::next_frame_due(self.frame_due, now, fps);
                        if let Some(w) = &self.state {
                            w.window.request_redraw();
                        }
                    }
                    // (asleep until a little before the frame is due, then awake through the rest: the system wakes a
                    // sleeper a millisecond or more late, which made every frame under a limit that much uneven. Behind
                    // other windows the sleep alone will do.)
                    let margin = std::time::Duration::from_micros(if self.in_front() { crate::settings::LIMIT_SPIN_MICROS } else { 0 });
                    let left = self.frame_due.saturating_duration_since(std::time::Instant::now());
                    event_loop.set_control_flow(if left > margin { winit::event_loop::ControlFlow::WaitUntil(self.frame_due - margin) } else { winit::event_loop::ControlFlow::Poll });
                }
            }
        }
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.state.is_some() {
            return;
        }
        // (hidden until its first frame is presented: otherwise the system's white fills it first, then the black)
        let window = Arc::new(event_loop.create_window(Window::default_attributes().with_title("Modern Anarchy Online").with_window_icon(crate::icon::window_icon()).with_inner_size(PhysicalSize::new(self.settings.width, self.settings.height)).with_visible(false)).expect("a window"));
        apply_mode(&window, self.settings.mode, &self.settings.monitors, self.settings.span_fill);
        // (a framed window's place: `MAO_WINDOW_AT=x,y`, where the character list's window was, so that the game's opens
        // in its place; else, in the game, the place kept when it last closed (`DisplayXPos` / `DisplayYPos`), and
        // centred without one, as the original's windowed start (FUN_10002c67). The offline views keep the system's place.)
        if self.settings.mode == WindowMode::Windowed {
            let handed = std::env::var("MAO_WINDOW_AT").ok().as_deref().and_then(window_at);
            if handed.is_some() || self.live.is_some() {
                place_window(&window, handed.or_else(kept_place));
            }
        }
        eprintln!("window mode: {} (F11 or Alt+Enter change it)", self.settings.mode.name());
        let instance = wgpu::Instance::default();
        let surface = instance.create_surface(window.clone()).expect("a surface");
        // (the graphics device of the settings: only the launcher and the login asked for it, so the game itself,
        // a process of its own, drew with the system's choice whatever was chosen there)
        mao_render::prefer_adapter(&self.settings.adapter);
        let gpu = Gpu::new(instance, Some(&surface)).expect("a graphics device");
        eprintln!("graphics device: {}", mao_render::adapter_name(&gpu.adapter));
        // (a span of monitors was taken above unjudged: by this device's limit now that it is known)
        crate::span::set_limit(gpu.device.limits().max_texture_dimension_2d);
        if spanned() {
            apply_mode(&window, self.settings.mode, &self.settings.monitors, self.settings.span_fill);
        }
        let size = window.inner_size();
        let mut config = surface.get_default_config(&gpu.adapter, size.width.max(1), size.height.max(1)).expect("a surface format");
        config.present_mode = present_mode(&surface, &gpu, self.settings.vsync);
        eprintln!("present mode: {:?}", config.present_mode);
        surface.configure(&gpu.device, &config);
        let mut renderer = Renderer::new(&gpu, config.format);
        renderer.set_shadows(&gpu, self.settings.shadows);
        renderer.compress_textures = self.settings.texture_compression;
        liquid_textures(&mut renderer, &gpu, &self.textures);
        let mut scene = renderer.upload(&gpu, &self.model, &mut |k, i| self.textures.get_for_upload(k, i));
        if self.live.is_some() {
            // Close-up view: the view distance (an area's fog's far plane).
            scene.fog = fog_for(self.settings.view_distance);
        }
        let mut camera = Camera::fit(&scene);
        if let Some(([x, y, z], distance)) = self.live.as_ref().and_then(|l| l.focus.map(|f| (f, l.distance))) {
            camera = Camera { target: mao_render::glam::Vec3::new(x, y, z), distance, yaw: 0.6, pitch: 0.5, half_height: None, up: None };
        }
        window.request_redraw();
        self.home = Some(camera);
        // (the interface is the game's; offline only with `MAO_WEB_OPEN`, to measure an open web page over a view)
        let ui = (self.live.is_some() || crate::test_hooks::var("MAO_WEB_OPEN").is_some()).then(|| Ui::new(&window, &gpu, config.format, &self.settings));
        self.state = Some(View {
            window,
            surface,
            config,
            gpu,
            renderer,
            scene,
            camera,
            ui,
            filter: None,
            #[cfg(any(windows, target_os = "macos"))]
            page: None,
        });
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        // (whether the window is the one in front: the background's frame limit)
        if let WindowEvent::Focused(focused) = &event {
            self.focused = *focused;
            if std::env::var_os("MAO_BROWSER_TRACE").is_some() {
                eprintln!("window focus: {focused}");
            }
        }
        // (the window moved, to another monitor perhaps: the options' picture of the desk lights the one it stands
        // on. Its mode is not set again: where a borderless or full-screen game is stays as it was chosen)
        if let (WindowEvent::Moved(_), Some(w)) = (&event, self.state.as_ref()) {
            let desk = desk(&w.window);
            let own = desk.own;
            if crate::ui::set_desk(desk) {
                eprintln!("the window is on monitor {}", own + 1);
            }
        }
        // Playing, only the window in front takes a key press, a mouse press, a wheel step or typed text: a key
        // message posted to a window behind (what keyclone, HotkeyNet and AutoHotkey's `ControlSend` do to drive many
        // clients from one keyboard) does nothing. Releases pass, so nothing stays held; a click on a window behind
        // still acts on Windows, which brings the window forward before it hands the click over (where a window manager hands
        // it over first, that click only brings the window forward). Not the original's (it
        // took keys whatever window was in front): docs/research/MULTIBOXING.md, option A.
        if self.live.is_some() && !self.in_front() && is_press(&event) {
            return;
        }
        // (a click on the game beside a web page that holds the keyboard: the keyboard back with the game, as a click
        // beside the original's page, which the game drew itself, took it)
        #[cfg(any(windows, target_os = "macos"))]
        if matches!(event, WindowEvent::MouseInput { state: ElementState::Pressed, .. }) {
            if let Some(page) = self.state.as_mut().and_then(|w| w.page.as_mut()).filter(|p| p.has_keyboard()) {
                page.give_keyboard_back();
            }
        }
        if self.state.is_none() || self.input_dropped(&event) || self.interface_takes(&event) {
            return;
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                let Some(w) = self.state.as_mut() else { return };
                w.config.width = size.width.max(1);
                w.config.height = size.height.max(1);
                w.surface.configure(&w.gpu.device, &w.config);
                w.window.request_redraw();
            }
            WindowEvent::MouseInput { state, button: button @ (MouseButton::Left | MouseButton::Right), .. } if self.live.is_some() => self.world_button(state, button),
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => self.dragging = state == ElementState::Pressed,
            WindowEvent::CursorMoved { position, .. } => self.pointer_moved(position),
            WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
            WindowEvent::KeyboardInput { event, .. } if self.live.is_some() => self.playing_key(event_loop, &event),
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed && !event.repeat && matches!(self.settings.keymap.action_any(event.physical_key, self.modifiers), Some(Action::CycleWindowMode | Action::ToggleFullscreen)) => {
                self.mode_key(&event);
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => self.view_key(event_loop, &event),
            WindowEvent::MouseWheel { delta, .. } => self.wheel_turned(delta),
            WindowEvent::RedrawRequested => self.draw_frame(event_loop),
            _ => {}
        }
    }
}

#[cfg(test)]
mod camera_tests {
    use super::*;

    /// A window behind takes no presses, wheel steps or typed text, but its releases and pointer moves pass
    /// (docs/research/MULTIBOXING.md, option A). (A key event cannot be made outside winit; keys go by the same
    /// `state` test as the buttons.)
    #[test]
    fn only_presses_are_kept_from_a_window_behind() {
        let id = DeviceId::dummy();
        assert!(is_press(&WindowEvent::MouseInput { device_id: id, state: ElementState::Pressed, button: MouseButton::Left }));
        assert!(!is_press(&WindowEvent::MouseInput { device_id: id, state: ElementState::Released, button: MouseButton::Right }));
        assert!(is_press(&WindowEvent::MouseWheel { device_id: id, delta: MouseScrollDelta::LineDelta(0.0, 1.0), phase: winit::event::TouchPhase::Moved }));
        assert!(is_press(&WindowEvent::Ime(winit::event::Ime::Commit("a".into()))));
        assert!(!is_press(&WindowEvent::Ime(winit::event::Ime::Enabled)));
        assert!(!is_press(&WindowEvent::CursorMoved { device_id: id, position: winit::dpi::PhysicalPosition::new(1.0, 2.0) }));
        assert!(!is_press(&WindowEvent::Focused(true)));
    }

    /// Dead, only Alt+F4 and Shift+Ctrl+Alt+F9 pass (`InputConfig_t::FrameProcess` 0x1001b253).
    #[test]
    fn only_two_chords_pass_the_input_stop() {
        use winit::keyboard::ModifiersState as M;
        let f = |k| PhysicalKey::Code(k);
        assert!(passes_input_stop(f(KeyCode::F4), M::ALT));
        assert!(passes_input_stop(f(KeyCode::F9), M::ALT | M::CONTROL | M::SHIFT));
        assert!(!passes_input_stop(f(KeyCode::F4), M::ALT | M::SHIFT));
        assert!(!passes_input_stop(f(KeyCode::F4), M::empty()));
        assert!(!passes_input_stop(f(KeyCode::F9), M::ALT | M::CONTROL));
        assert!(!passes_input_stop(f(KeyCode::KeyW), M::ALT));
    }

    /// The game camera's planes: the front 0.2, the back the view distance, never nearer than 50.2 (FUN_1001fc91).
    #[test]
    fn the_game_camera_clips_at_the_view_distance() {
        assert_eq!(game_clip(1800.0), (0.2, 1800.0));
        assert_eq!(game_clip(10.0), (0.2, 50.2));
    }

    /// The setting's names: lock, rubber, and the free camera for "trail" and anything else, the original's default.
    #[test]
    fn camera_modes_by_name() {
        assert_eq!(camera_mode("lock"), crate::camera::Mode::Locked);
        assert_eq!(camera_mode("rubber"), crate::camera::Mode::Rubber);
        assert_eq!(camera_mode("trail"), crate::camera::Mode::Free);
        assert_eq!(camera_mode("anything"), crate::camera::Mode::Locked);
    }

    /// The own body's fade as the camera nears its head: solid from the start distance on, at its floor from the
    /// end distance in.
    #[test]
    fn the_own_body_fades_near_the_camera() {
        assert_eq!(own_fade(3.0, 1.5, 0.7, 0.15), 1.0);
        assert_eq!(own_fade(1.5, 1.5, 0.7, 0.15), 1.0);
        assert!((own_fade(0.5, 1.5, 0.7, 0.15) - 0.85).abs() < 1e-6);
        assert!((own_fade(1.1, 1.5, 0.7, 0.15) - 0.925).abs() < 1e-6);
        // (an end beyond the start counts as the start)
        assert!((own_fade(1.0, 1.5, 4.0, 1.0) - 0.0).abs() < 1e-6);
    }

    /// The `FogMode` option at 0 leaves a tenth of the fog; every other value, and none, all of it.
    #[test]
    fn the_fog_mode_thins_the_fog() {
        let fog = Some(([0.5, 0.5, 0.5], 0.8));
        assert_eq!(fog_mode(fog, Some(3.0)), fog);
        assert_eq!(fog_mode(fog, Some(1.0)), fog);
        assert_eq!(fog_mode(fog, None), fog);
        let thin = fog_mode(fog, Some(0.0)).unwrap();
        assert!(thin.0 == [0.5, 0.5, 0.5] && (thin.1 - 0.08).abs() < 1e-6);
        assert_eq!(fog_mode(None, Some(0.0)), None);
    }

    /// The right button's steering turns the character by exactly the mouse's movement, from the heading it had, and a
    /// locked camera behind it ends where the character faces: a drag there and back leaves both as they were (the old
    /// way, the camera turned and the character faced it, a locked camera took each turn twice).
    #[test]
    fn the_right_drag_turns_the_character_by_the_mouse_alone() {
        let mut camera = crate::camera::SteeringCamera::new(crate::camera::Mode::Locked);
        let look = [0.0, 1.5, 0.0];
        let mut surface = crate::camera::Sight(|_: [f32; 3], _: [f32; 3]| true);
        let start = 0.3;
        camera.update(0.016, look, start, 0.0, Default::default(), &mut surface);
        let mut face = None;
        // (a hundred counts right in small steps, the camera following frame by frame, then the same back)
        for step in (0..100).map(|_| MOUSE_TURN).chain((0..100).map(|_| -MOUSE_TURN)) {
            let heading = face.unwrap_or(start);
            face = Some(steered_face(face, heading, step));
            camera.update(0.016, look, face.unwrap(), 0.0, Default::default(), &mut surface);
        }
        assert!((face.unwrap() - start).abs() < 1e-4, "{face:?}");
        let (eye, _) = camera.update(0.016, look, start, 0.0, Default::default(), &mut surface);
        // (still behind the character: the eye on the far side of its facing)
        let behind = [look[0] - start.sin(), look[2] - start.cos()];
        let flat = ((eye[0] - look[0]).powi(2) + (eye[2] - look[2]).powi(2)).sqrt();
        assert!(((eye[0] - look[0]) / flat - (behind[0] - look[0])).abs() < 1e-3 && ((eye[2] - look[2]) / flat - (behind[1] - look[2])).abs() < 1e-3, "{eye:?}");
        // (a first movement starts from the character's heading; the next ones from where the steering has it)
        assert_eq!(steered_face(None, 1.0, 0.25), 1.25);
        assert_eq!(steered_face(Some(2.0), 1.0, -0.5), 1.5);
    }

    /// Between updates the own body is drawn turned on to the heading the mouse steered to (or on at the turn keys'
    /// rate): turned about its feet in the renderer's frame (x, z, y of the server's) the way the network thread's
    /// rotation for that heading turns it, and its motion along the turned heading.
    #[test]
    fn the_body_turns_on_between_updates_as_the_heading_does() {
        use mao_render::glam::{Mat4, Quat, Vec3};
        let (heading, by) = (0.7f32, 0.3f32);
        // (a point of the body, from its feet, as the rotation the network thread gives a heading turns it)
        let posed = |h: f32| {
            let r = mao_net::n3::pitched_rotation(h, 0.0);
            let g = Quat::from_xyzw(r[0], r[1], r[2], r[3]) * Vec3::new(0.3, 1.2, 0.8);
            Vec3::new(g.x, g.z, g.y)
        };
        let turned = Mat4::from_rotation_z(-by).transform_point3(posed(heading));
        assert!((turned - posed(heading + by)).length() < 1e-5, "{turned:?} {:?}", posed(heading + by));
        // (forward is along (sin, cos) of the heading, `net::vehicle_step`)
        let v = turned_motion([2.0 * heading.sin(), 0.0, 2.0 * heading.cos()], by);
        assert!((v[0] - 2.0 * (heading + by).sin()).abs() < 1e-5 && (v[2] - 2.0 * (heading + by).cos()).abs() < 1e-5, "{v:?}");
        // (the mouse's heading the short way round; not taken while the character cannot be steered; else the keys' rate)
        assert!((own_turned(3.0, Some(-3.0), true, 0.0, 0.05) - (std::f32::consts::TAU - 6.0)).abs() < 1e-5);
        assert!((own_turned(1.0, Some(2.0), false, 0.5, 0.1) - 0.05).abs() < 1e-6);
        assert!((own_turned(1.0, None, true, 2.0, 0.1) - 0.2).abs() < 1e-6);
    }

    /// `VehicleForwardUpdate`'s rule: the mouse pitches a flyer up to just short of straight up or down and never over; a
    /// step that would pass the limit is dropped whole.
    #[test]
    fn a_flyer_pitches_short_of_straight_up() {
        // (a drag up of a thousand pixels, a pixel an event: it stops at 88.2°, where the cosine's square is 0.001)
        let mut pitch = 0.0;
        for _ in 0..1000 {
            pitch = fly_pitch(pitch, MOUSE_TURN);
        }
        assert!(pitch < std::f32::consts::FRAC_PI_2 && (pitch.to_degrees() - 88.2).abs() < 0.3, "{}", pitch.to_degrees());
        // (and comes down again, and goes as far down)
        assert!(fly_pitch(pitch, -2.0 * MOUSE_TURN) < pitch);
        for _ in 0..2000 {
            pitch = fly_pitch(pitch, -MOUSE_TURN);
        }
        assert!(pitch > -std::f32::consts::FRAC_PI_2 && (pitch.to_degrees() + 88.2).abs() < 0.3, "{}", pitch.to_degrees());
        // (the old limit of 1.4 is passed; a step over the top is not taken at all)
        assert_eq!(fly_pitch(1.4, 0.1), 1.4 + 0.1);
        assert_eq!(fly_pitch(1.5, 0.2), 1.5);
        // (near the pole a small step back is dropped too, as the original's product rule has it; a larger one is taken)
        assert_eq!(fly_pitch(1.55, -0.005), 1.55);
        assert_eq!(fly_pitch(1.55, -0.05), 1.55 - 0.05);
        assert_eq!(fly_pitch(0.0, 3.0), 0.0);
        assert_eq!(fly_pitch(0.3, -0.1), 0.3 - 0.1);
    }

    #[test]
    fn a_windows_place_is_two_numbers() {
        assert_eq!(window_at("286,-40"), Some((286, -40)));
        assert_eq!(window_at(" 12 , 7 "), Some((12, 7)));
        assert_eq!(window_at("12"), None);
        assert_eq!(window_at("a,b"), None);
    }

    #[test]
    fn the_camera_sits_behind_the_character() {
        // A character facing +Z (heading 0) is looked at from -Z: the camera's offset from it points to -Y of the Z-up world.
        let yaw = yaw_behind(0.0);
        assert!((yaw.cos()).abs() < 1e-5 && (yaw.sin() + 1.0).abs() < 1e-5);
        // Facing +X (heading pi/2): the camera is at -X.
        let yaw = yaw_behind(std::f32::consts::FRAC_PI_2);
        assert!((yaw.cos() + 1.0).abs() < 1e-5 && yaw.sin().abs() < 1e-5);
        // Steering with the camera and reading the heading back round-trips.
        for h in [-2.5f32, -0.7, 0.0, 1.3, 3.0] {
            let back = heading_from_yaw(yaw_behind(h));
            assert!(((back - h + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI).abs() < 1e-4, "{h} -> {back}");
        }
    }
}

/// The liquid passes' textures, by the names the original loads (`VisualLiquid_t`'s frame: `water5.png`, `toxicwater.png`,
/// `env_lava2.png`), given to the renderer.
pub(crate) fn liquid_textures(renderer: &mut Renderer, gpu: &Gpu, textures: &Textures) {
    let [water, toxic, lava] = ["water5.png", "toxicwater.png", "env_lava2.png"].map(|n| textures.sheet(n));
    for (name, t) in [("water5.png", &water), ("toxicwater.png", &toxic), ("env_lava2.png", &lava)] {
        if t.is_none() {
            eprintln!("liquid: no texture {name}");
        }
    }
    renderer.set_liquid_textures(gpu, water.as_ref(), toxic.as_ref(), lava.as_ref());
    // (the textures that are ice, for the client's own ice)
    renderer.ice_textures = textures.ice();
}

/// What a frame draws that is no part of the playfield, for a screenshot's notes: the sky's layers in the order drawn
/// (each with what it is, `labels`, its sheet and whether the card has it — one it has not is drawn white —, its
/// blending, and where its corners lie from the eye: how far, and how high in degrees), the twelve widest of the
/// effects' sheets, and the largest of the sparks. Places are the scene's (x, z, height), as the eye's.
///
/// Made when the user's shots of Nascense showed pale sheets across the sky that no offline picture of that place and
/// camera had (2026-11-28): the notes are to say which draw they are.
fn drawn_notes(backdrops: &[mao_render::Backdrop], labels: &[String], shells: &[mao_render::Shell], particles: &[mao_render::Particle], on_card: &dyn Fn(u16) -> bool, eye: [f32; 3]) -> Vec<String> {
    let sheet = |s: u16| {
        if s == mao_render::NO_SPRITE {
            "no sheet".to_string()
        } else if on_card(s) {
            format!("sheet {s:#x}")
        } else {
            format!("sheet {s:#x} NOT on the card (drawn white)")
        }
    };
    // (nearest and farthest corner from the eye, lowest and highest in degrees over its level, and the box's diagonal)
    let reach = |vertices: &[mao_render::ShellVertex]| {
        let (mut near, mut far, mut low, mut high) = (f32::MAX, 0.0f32, f32::MAX, f32::MIN);
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for v in vertices {
            let r = [v.position[0] - eye[0], v.position[1] - eye[1], v.position[2] - eye[2]];
            let d = (r[0] * r[0] + r[1] * r[1] + r[2] * r[2]).sqrt();
            let e = r[2].atan2(r[0].hypot(r[1])).to_degrees();
            (near, far, low, high) = (near.min(d), far.max(d), low.min(e), high.max(e));
            for k in 0..3 {
                (lo[k], hi[k]) = (lo[k].min(v.position[k]), hi[k].max(v.position[k]));
            }
        }
        let span = (0..3).map(|k| (hi[k] - lo[k]).powi(2)).sum::<f32>().sqrt();
        (near, far, low, high, span)
    };
    let mut out = vec![format!("{} sky layers, in the order drawn (behind the world):", backdrops.len())];
    for (i, b) in backdrops.iter().enumerate() {
        let what = labels.get(i).map_or("?", String::as_str);
        if b.vertices.is_empty() {
            out.push(format!("  {i}: {what}: nothing"));
            continue;
        }
        let (near, far, low, high, _) = reach(&b.vertices);
        out.push(format!("  {i}: {what}; {}, {:?}{}, {} corners {near:.0}..{far:.0} from the eye, {low:.0}..{high:.0} degrees up, first colour {:.2?}", sheet(b.sprite), b.blend, if b.points { " points" } else { "" }, b.vertices.len(), b.vertices[0].colour));
    }
    let mut wide: Vec<(f32, String)> = shells
        .iter()
        .filter(|s| !s.vertices.is_empty())
        .map(|s| {
            let (near, far, low, high, span) = reach(&s.vertices);
            (span, format!("  {span:.1} across, {near:.1}..{far:.1} from the eye, {low:.0}..{high:.0} degrees up: {}, {}, {} corners, first at {:.1?} colour {:.2?}", sheet(s.sprite), if s.additive { "added" } else { "blended" }, s.vertices.len(), s.vertices[0].position, s.vertices[0].colour))
        })
        .collect();
    wide.sort_by(|a, b| b.0.total_cmp(&a.0));
    out.push(format!("{} effect sheets; the widest:", shells.len()));
    out.extend(wide.into_iter().take(12).map(|(_, line)| line));
    let mut large: Vec<&mao_render::Particle> = particles.iter().collect();
    large.sort_by(|a, b| b.size.max(b.tall).total_cmp(&a.size.max(a.tall)));
    out.push(format!("{} sparks; the largest:", particles.len()));
    for p in large.into_iter().take(6) {
        let d = (0..3).map(|k| (p.position[k] - eye[k]).powi(2)).sum::<f32>().sqrt();
        out.push(format!("  size {:.1} (tall {:.1}) {d:.1} from the eye at {:.1?}: {}, colour {:.2?}", p.size, p.tall, p.position, sheet(p.sprite), p.colour));
    }
    out
}

#[cfg(test)]
mod drawn_notes_tests {
    use super::drawn_notes;
    use mao_render::{Backdrop, BackdropBlend, Particle, Shell, ShellVertex};

    /// The notes name each sky layer with its label, say when the card has no sheet for it, and put the widest effect
    /// sheet first.
    #[test]
    fn the_notes_say_what_is_drawn_and_where() {
        let v = |p: [f32; 3]| ShellVertex { position: p, uv: [0.0; 2], colour: [1.0, 0.5, 0.25, 1.0] };
        let backdrops = vec![
            Backdrop { sprite: 0xa002, blend: BackdropBlend::AlphaFogged, vertices: vec![v([10.0, 0.0, 0.0]), v([0.0, 30.0, 40.0]), v([0.0, 0.0, 100.0])], points: false },
            Backdrop { sprite: 0xa003, blend: BackdropBlend::AddOne, vertices: Vec::new(), points: false },
        ];
        let labels = vec!["mesh shadowlands_vortex.abiff (effect 4, sorting 50)".to_string()];
        let shells = vec![
            Shell { sprite: mao_render::NO_SPRITE, additive: true, vertices: vec![v([1.0, 0.0, 0.0]), v([2.0, 0.0, 0.0]), v([1.0, 1.0, 0.0])] },
            Shell { sprite: 7, additive: false, vertices: vec![v([0.0, 0.0, 0.0]), v([300.0, 0.0, 0.0]), v([0.0, 400.0, 0.0])] },
        ];
        let particles = vec![Particle { size: 2.0, ..Particle::dot([3.0, 4.0, 0.0], 2.0, [1.0; 4]) }, Particle { size: 9.0, ..Particle::dot([0.0, 0.0, 12.0], 9.0, [1.0; 4]) }];
        let lines = drawn_notes(&backdrops, &labels, &shells, &particles, &|s| s == 7, [0.0; 3]);
        assert_eq!(lines[0], "2 sky layers, in the order drawn (behind the world):");
        assert!(lines[1].starts_with("  0: mesh shadowlands_vortex.abiff (effect 4, sorting 50); sheet 0xa002 NOT on the card (drawn white), AlphaFogged, 3 corners 10..100 from the eye, 0..90 degrees up"), "{}", lines[1]);
        assert_eq!(lines[2], "  1: ?: nothing");
        assert_eq!(lines[3], "2 effect sheets; the widest:");
        assert!(lines[4].starts_with("  500.0 across, 0.0..400.0 from the eye") && lines[4].contains("sheet 0x7, blended, 3 corners"), "{}", lines[4]);
        assert!(lines[5].contains("no sheet, added"), "{}", lines[5]);
        assert_eq!(lines[6], "2 sparks; the largest:");
        assert!(lines[7].starts_with("  size 9.0 (tall 0.0) 12.0 from the eye"), "{}", lines[7]);
    }
}

/// The viewer's caches for the effect scripts' sky: their meshes by name, the meshes' texture sheets, the named sheets.
struct SkyCaches<'a> {
    meshes: &'a mut std::collections::HashMap<String, Option<Model>>,
    mesh_sheets: &'a mut std::collections::HashMap<(u32, u32), u16>,
    named: &'a mut std::collections::HashMap<String, u16>,
    /// When asked for (a screenshot's notes, `drawn_notes`): what each backdrop made is, one line a backdrop.
    labels: Option<&'a mut Vec<String>>,
}

/// The effect scripts' draws made triangles (`fxs::visuals`): each placed at the camera (`place`, the view distance 1000),
/// a mesh's parts through their own frames then the draw's, lit as D3D lights them when the draw is (the blob's material,
/// else the part's), times the draw's factor; the server's frame (Y up) made the world's (Z up). The backdrops in order,
/// the others as shells.
fn sky_draws(frame: &crate::fxs::visuals::Frame, eye: [f32; 3], forward: [f32; 3], distance: f32, fog: Option<([f32; 3], f32, f32, bool)>, textures: &crate::Textures, renderer: &mut mao_render::Renderer, gpu: &mao_render::Gpu, c: &mut SkyCaches) -> (Vec<mao_render::Backdrop>, Vec<mao_render::Shell>) {
    use crate::fxs::visuals::{self, Blend, Shape};
    let world = |p: [f32; 3]| [p[0], p[2], p[1]];
    let named_sheet = |named: &mut std::collections::HashMap<String, u16>, renderer: &mut mao_render::Renderer, name: &str| -> u16 {
        if let Some(&id) = named.get(name) {
            return id;
        }
        let id = 0xb200 + named.len() as u16;
        if let Some(t) = textures.sheet(name) {
            renderer.add_sprite(gpu, id, &t);
        }
        named.insert(name.to_string(), id);
        id
    };
    let (mut backdrops, mut shells) = (Vec::new(), Vec::new());
    // (`MAO_SKY_NOFOG`: the sky's draws left out of the fog, to see what the fog does to each)
    let fog = fog.filter(|_| std::env::var_os("MAO_SKY_NOFOG").is_none());
    for d in &frame.draws {
        let m = visuals::place(d, eye, forward, distance);
        // (each part with its blending: the draw's, or its own material's over a blob that left the blending off)
        let mut parts: Vec<(u16, Vec<mao_render::ShellVertex>, Blend)> = Vec::new();
        let scaled = |c: [f32; 4]| [c[0] * d.factor[0], c[1] * d.factor[1], c[2] * d.factor[2], c[3] * d.factor[3]];
        // (a point list stays one: `BlueprintRender`'s dots)
        let points = matches!(d.shape, Shape::Points(_));
        match &d.shape {
            Shape::Triangles(t) | Shape::Points(t) => {
                let sprite = d.texture.as_deref().map_or(mao_render::NO_SPRITE, |n| named_sheet(c.named, renderer, n));
                parts.push((sprite, t.iter().map(|v| mao_render::ShellVertex { position: world(visuals::transform(&m, v.pos)), uv: visuals::texture_uv(d, v.uv), colour: scaled(v.colour) }).collect(), d.blend));
            }
            Shape::Mesh(name) => {
                let Some(model) = c.meshes.entry(name.clone()).or_insert_with(|| textures.mesh_named(name)).as_ref() else { continue };
                let placements: Vec<(usize, mao_formats::model::Matrix)> =
                    if model.instances.is_empty() { (0..model.parts.len()).map(|i| (i, mao_formats::model::IDENTITY)).collect() } else { model.instances.clone() };
                for (index, instance) in placements {
                    let Some(part) = model.parts.get(index) else { continue };
                    // (the mesh pool's data: the triangle mesh as stored, its frames not applied, FUN_10061505; read here as
                    // (-z, y, -x), see `flip` below. `MAO_SKY_VARIANT` compares other readings: `zneg,rev` the one used
                    // before 2026-11-29 with the other `[ROT]` order (see `fxs`), `xz` the swap the other way round, `shown`
                    // the frames applied.)
                    let variant = std::env::var("MAO_SKY_VARIANT").unwrap_or_else(|_| "xzn".into());
                    let own = if variant.contains("shown") { mao_formats::model::multiply(&part.world, &instance) } else { instance };
                    let zneg = variant.contains("zneg");
                    let sprite = match part.material.textures.first() {
                        Some(&key) => match c.mesh_sheets.get(&key) {
                            Some(&id) => id,
                            None => {
                                let id = 0xa000 + c.mesh_sheets.len() as u16;
                                if let Some(t) = textures.get(key.0, key.1) {
                                    renderer.add_sprite(gpu, id, &t);
                                }
                                c.mesh_sheets.insert(key, id);
                                id
                            }
                        },
                        None => d.texture.as_deref().map_or(mao_render::NO_SPRITE, |n| named_sheet(c.named, renderer, n)),
                    };
                    // (the pool makes the mesh's material plain white with nothing else; a blob's material over it)
                    let material = match d.material {
                        Some(b) => ([b[0], b[1], b[2], b[3]], [b[4], b[5], b[6]], [b[12], b[13], b[14]]),
                        None => ([1.0, 1.0, 1.0, 1.0], [0.0; 3], [0.0; 3]),
                    };
                    // (MAO_SKY_DEBUG: each sky mesh part's own frame and its stored height range)
                    if std::env::var_os("MAO_SKY_DEBUG").is_some() {
                        let range = |k: usize| part.vertices.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v.position[k]), b.max(v.position[k])));
                        let (x, y, z) = (range(0), range(1), range(2));
                        eprintln!("  mesh {name} part {index} '{}': x {:.1}..{:.1} y {:.1}..{:.1} z {:.1}..{:.1}, frame {:?}", part.name, x.0, x.1, y.0, y.1, z.0, z.1, part.world);
                    }
                    // (a mesh whose own frame is a half turn about x, `diag(1, -1, -1)`: Borealis's mountain ring
                    // (`backdrop_mountains`, stored y-up and upside down) and the moons. That frame negates z as the
                    // reading above does and also turns y over: applied in place of the bare negation, the ring stands on
                    // the horizon the right way up where it hung over the sky upside down; the moons, plain spheres, are
                    // where they were. The domes' frame, the exporter's quarter turn, stays left out as before.
                    //
                    // Then, since 2026-11-29, x and z swapped and negated: (x, y, z) read as (-z, y, -x), the bare z negation
                    // followed by a quarter turn about y. With `[ROT]` composed as the original this is the reading under
                    // which the scripts come out as drawn: the Shadowlands' vortex (stored along y, `spin about y [ROT] tilt
                    // about x`) spins about its own axis behind the light, and the horizons of Rubi-Ka and Jobe (rings
                    // stored z-up, `v(0,0,1),90 [ROT] v(0,1,0),90`) lie level; the domes and clouds of Rubi-Ka look as before.
                    // Under the bare negation the two scripts asked for opposite orders. The moons, whose spheres lie off
                    // their mesh's middle, stand a quarter of their orbit from where they stood. Still a guess, fitted to
                    // the scripts: docs/DEVIATIONS.md RND-108.)
                    let w = &part.world;
                    let framed_half = [w[0], w[5], w[10]].iter().zip([1.0f32, -1.0, -1.0]).all(|(a, b)| (a - b).abs() < 1e-3) && [w[1], w[2], w[4], w[6], w[8], w[9]].iter().all(|a| a.abs() < 1e-3);
                    let half_turn = zneg && framed_half;
                    let (xz, xzn) = (variant.contains("xz"), variant.contains("xzn"));
                    let vertices = part
                        .indices
                        .iter()
                        .filter_map(|&i| part.vertices.get(i as usize))
                        .map(|v| {
                            let flip = |p: [f32; 3]| {
                                if xz {
                                    let b = if framed_half { [p[0], -p[1], -p[2]] } else { p };
                                    if xzn { [-b[2], b[1], -b[0]] } else { [b[2], b[1], b[0]] }
                                } else if half_turn {
                                    [p[0], -p[1], -p[2]]
                                } else if zneg {
                                    [p[0], p[1], -p[2]]
                                } else {
                                    p
                                }
                            };
                            let p = visuals::transform(&m, visuals::transform(&own, flip(v.position)));
                            let n = visuals::turn(&m, visuals::turn(&own, flip(v.normal)));
                            let colour = if d.light.is_some() { visuals::lit(d, n, material) } else { [1.0, 1.0, 1.0, material.0[3].max(0.0)] };
                            mao_render::ShellVertex { position: world(p), uv: visuals::texture_uv(d, v.uv), colour: scaled(colour) }
                        })
                        .collect();
                    // (the mesh is rasterised after the blob is set (`VisualGenericMeshObject`'s draw, DisplaySystem
                    // FUN_1005c334: `blob_set`, then the visual's rasterising), and each of its materials sets its own
                    // delta state over the blob's: one that turns the blending on (`ALPHABLENDENABLE`, as the
                    // Shadowlands' vortex's does) is blended although its blob turned it off, by the factors the blob
                    // left; one that also names the destination one is added. Drawn opaque, the vortex, whose texture
                    // is see-through but for its swirl, was a black sheet over the atmosphere's blue.)
                    let blend = match (d.blend, part.material.blend) {
                        (Blend::Opaque, mao_formats::model::Blend::Alpha) => d.blending,
                        (Blend::Opaque, mao_formats::model::Blend::Add) => Blend::Add,
                        (own, _) => own,
                    };
                    parts.push((sprite, vertices, blend));
                }
            }
        }
        if std::env::var_os("MAO_SKY_DEBUG").is_some() {
            let el: Vec<f32> = parts.iter().flat_map(|(_, v, _)| v.iter()).map(|v| {
                let r = [v.position[0] - eye[0], v.position[1] - eye[2], v.position[2] - eye[1]];
                (r[2] / (r[0] * r[0] + r[1] * r[1]).sqrt()).atan().to_degrees()
            }).collect();
            let (lo, hi) = el.iter().fold((f32::MAX, f32::MIN), |(a, b), &x| (a.min(x), b.max(x)));
            let far = parts.iter().flat_map(|(_, v, _)| v.iter()).map(|v| ((v.position[0] - eye[0]).powi(2) + (v.position[1] - eye[2]).powi(2) + (v.position[2] - eye[1]).powi(2)).sqrt()).fold((f32::MAX, 0.0f32), |(a, b), x| (a.min(x), b.max(x)));
            eprintln!("sky draw {} sorting {}: elevations {lo:.1}..{hi:.1} distances {:.0}..{:.0} fogged {} {:?}", d.kind, d.sorting, far.0, far.1, d.fogged, d.fog_colour);
            let colours: Vec<[f32; 4]> = parts.iter().filter_map(|(_, v, _)| v.first().map(|v| v.colour)).collect();
            eprintln!("  shape {:?} blend {:?} backdrop {} factor {:?} texture {:?} light {} material {} parts {:?} first colours {:.2?}", match &d.shape { Shape::Mesh(n) => n.clone(), Shape::Triangles(t) => format!("{} triangles", t.len() / 3), Shape::Points(t) => format!("{} points", t.len()) }, d.blend, d.backdrop, d.factor, d.texture, d.light.is_some(), d.material.is_some(), parts.iter().map(|(s, v, _)| (*s, v.len())).collect::<Vec<_>>(), colours);
        }
        // (`MAO_SKY_SOLID`: each sky mesh drawn solid, its texture's see-through parts too: the mesh itself to be seen)
        let solid = std::env::var_os("MAO_SKY_SOLID").is_some() && matches!(d.shape, Shape::Mesh(_));
        for (sprite, mut vertices, part_blend) in parts {
            let part_blend = if solid { Blend::Opaque } else { part_blend };
            if d.backdrop {
                let mut blend = match part_blend {
                    Blend::Opaque => mao_render::BackdropBlend::Opaque,
                    Blend::Alpha => mao_render::BackdropBlend::Alpha,
                    Blend::Add => mao_render::BackdropBlend::Add,
                    Blend::AddOne => mao_render::BackdropBlend::AddOne,
                };
                // (a draw whose blob turns the fog on fades into it by its depth, as the world does: Direct3D's fog takes
                // the colour towards the fog's before the blending, whatever the blending. The fog is the frame's own,
                // `sky_fog`: randy31's vertex fog, linear (`SetFogParameters`: `FOGVERTEXMODE` 3, no table mode) and by
                // the depth along the view, range fog being off (`RANGEFOGENABLE` 0 among the device's first states).
                // An opaque or alpha-blended draw in the frame's fog colour is fogged by the renderer, each pixel by
                // its depth and in the colours as they are shown, as Direct3D mixes them (`OpaqueFogged`,
                // `AlphaFogged`). A fog of black, which the blobs of the added draws set, only darkens the colour: by
                // each corner's depth here. The colours go to the renderer as the scripts name them: it blends the
                // backdrops as shown colours (`particle.wgsl`). Until 2026-11-23 the fog's share was a second, added
                // draw: it took no account of the texture's alpha, and it and the fog's colour were mixed as light,
                // not as shown colours, which made a fog of two fifths look like one of four.)
                if let (true, Some((_, start, end, _))) = (d.fogged, fog) {
                    if d.fog_colour.is_some_and(|c| c.iter().all(|c| *c <= 0.0)) {
                        let ahead = [forward[0], forward[2], forward[1]];
                        for v in &mut vertices {
                            let r = [v.position[0] - eye[0], v.position[1] - eye[2], v.position[2] - eye[1]];
                            let depth = r[0] * ahead[0] + r[1] * ahead[1] + r[2] * ahead[2];
                            let f = ((depth - start) / (end - start).max(1.0)).clamp(0.0, 1.0);
                            for c in &mut v.colour[..3] {
                                *c *= 1.0 - f;
                            }
                        }
                    } else if d.fog_colour.is_none() {
                        blend = match blend {
                            mao_render::BackdropBlend::Opaque => mao_render::BackdropBlend::OpaqueFogged,
                            mao_render::BackdropBlend::Alpha => mao_render::BackdropBlend::AlphaFogged,
                            other => other,
                        };
                    }
                }
                if let Some(labels) = c.labels.as_mut() {
                    let shape = match &d.shape {
                        Shape::Mesh(n) => format!("mesh {n}"),
                        Shape::Triangles(t) => format!("{} triangles", t.len() / 3),
                        Shape::Points(t) => format!("{} points", t.len()),
                    };
                    labels.push(format!("{shape} (effect {}, sorting {}), scale {:.2} of type {}, at {:.1?} of type {}, turned {:.3?}, texture {:?}, fogged {} {:?}", d.kind, d.sorting, d.scale, d.scale_type, d.position, d.position_type, d.rotation, d.texture, d.fogged, d.fog_colour));
                }
                backdrops.push(mao_render::Backdrop { sprite, blend, vertices, points });
            } else if !points {
                // (the shells are triangle lists: a point list drawn with the depth test has none to go to; no script has one)
                shells.push(mao_render::Shell { sprite, additive: matches!(part_blend, Blend::Add | Blend::AddOne), vertices });
            }
        }
    }
    (backdrops, shells)
}

#[cfg(test)]
mod window_tests {
    use super::{fit_window, on_the_screens, place_from_text, place_text};

    /// A framed window larger than the work area is made to fit it and centred; one that fits stays as and where it is.
    #[test]
    fn a_framed_window_is_kept_on_its_monitor() {
        // (the tester's case: a size the monitor's own, plus the frame, on a 2560x1440 monitor less a 48-pixel taskbar)
        let area = (0, 0, 2560, 1392);
        assert_eq!(fit_window((2560, 1440), (16, 39), (26, 26), area), ((2544, 1353), (0, 0)));
        // (wider only: the height stays, the window is centred)
        assert_eq!(fit_window((3000, 800), (16, 39), (26, 26), area), ((2544, 800), (0, (1392 - 839) / 2)));
        // (it fits where it is: nothing changes)
        assert_eq!(fit_window((1280, 800), (16, 39), (26, 26), area), ((1280, 800), (26, 26)));
        // (it fits but runs off the edge where it is: centred at its size)
        assert_eq!(fit_window((1280, 800), (16, 39), (2000, 26), area), ((1280, 800), ((2560 - 1296) / 2, (1392 - 839) / 2)));
        // (a monitor to the left of the main one, and a window with no place yet)
        assert_eq!(fit_window((1920, 1080), (16, 39), (i32::MIN, i32::MIN), (-1920, 0, 1920, 1032)), ((1904, 993), (-1920, 0)));
    }

    /// The kept place (`DisplayXPos` / `DisplayYPos`) is written and read back; it is taken where the framed window lies
    /// on the screens there (their union, as the original's virtual screen), on any monitor, and not where any of it
    /// would be off them.
    #[test]
    fn the_window_opens_where_it_was_kept_when_it_is_on_the_screens() {
        assert_eq!(place_from_text(&place_text((-1500, 40))), Some((-1500, 40)));
        assert_eq!(place_from_text("DisplayXPos = 12\n"), None);
        let screens = [(0, 0, 2560, 1440), (-1920, 200, 1920, 1080)];
        // (on the main monitor, and on the one to its left)
        assert!(on_the_screens((100, 100), (1296, 839), &screens));
        assert!(on_the_screens((-1900, 250), (1296, 839), &screens));
        // (across both: still inside their union)
        assert!(on_the_screens((-600, 300), (1296, 839), &screens));
        // (off the right edge, above the top, and the original's default -1, -1 on a single monitor)
        assert!(!on_the_screens((2000, 100), (1296, 839), &screens));
        assert!(!on_the_screens((100, -10), (1296, 839), &screens));
        assert!(!on_the_screens((-1, -1), (1296, 839), &[(0, 0, 2560, 1440)]));
        assert!(!on_the_screens((0, 0), (10, 10), &[]));
    }
}

/// The game's updates go on arriving while no frame is drawn (the window covered or minimized, the screen asleep or locked,
/// a zoning under way), and each one puts the models it changed into the card's buffers with `write_buffer`. Those writes
/// are held in staging memory until the queue is next submitted, which is otherwise done only by a drawn frame: a Mac left
/// with its screen asleep for twenty minutes held gigabytes of them, ran out of memory and stopped answering. An empty
/// submission hands them to the card, and the staging memory is freed once the card is through with it.
fn flush_uploads(gpu: &mao_render::Gpu) {
    gpu.queue.submit(std::iter::empty());
    let _ = gpu.device.poll(wgpu::PollType::Poll);
}
