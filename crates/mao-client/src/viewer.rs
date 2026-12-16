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
    /// Take everything from a corpse when it opens (a setting).
    pub auto_loot: bool,
    /// An item to take from the open container: a counter that steps with each, the container's handle and the item's place.
    pub take: (u8, u32, u32),
    /// An inventory item to put in the open container: a counter that steps with each, the container's identity and the item's place.
    pub put: (u8, u32, u32, u32),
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
        if let Some(visual) = gfx.and_then(|g| g.visual(id.parse().unwrap_or(0))) {
            scene.particles = crate::effects::pulse_particles(&visual, feet, 0.0, time, None);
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
            eprintln!("aura: {} shells", scene.shells.len());
            for shell in &scene.shells {
                let (lo, hi) = shell.vertices.iter().fold(([f32::MAX; 3], [f32::MIN; 3]), |(lo, hi), v| ([0, 1, 2].map(|k| lo[k].min(v.position[k])), [0, 1, 2].map(|k| hi[k].max(v.position[k]))));
                eprintln!("  shell of {} vertices from {lo:.2?} to {hi:.2?}, alpha {:.2}", shell.vertices.len(), shell.vertices.first().map_or(0.0, |v| v.colour[3]));
            }
        }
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
    let modern_storms = std::env::var("MAO_STORMS").ok().and_then(|v| crate::settings::modern_look(&v)).unwrap_or(true);
    if let Some(v) = crate::precipitation::forced().filter(|_| !scene.under_water) {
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
    if let Some(v) = crate::precipitation::forced().filter(|_| !modern_storms) {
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
    if let Some(v) = std::env::var("MAO_MOTES").ok() {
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
        let input = crate::breath::Input { on: true, eye, heads: &heads, cold, wind: [0.6, 0.2], light: scene.daylight };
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
    let mut camera = camera;
    let mut step = |camera: &mut Camera| {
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

/// Puts the window in a mode. `monitor` is the settings' choice for the borderless and full-screen modes: 0 the monitor
/// the window is on, else the system's n-th (the window's own when there is no such monitor).
pub(crate) fn apply_mode(window: &Window, mode: WindowMode, monitor: u32) {
    let chosen = if monitor == 0 { None } else { window.available_monitors().nth(monitor as usize - 1) };
    // (whether the game owns the screen, which `/start` asks: set true below where the exclusive mode is taken)
    crate::chatwindow::EXCLUSIVE.store(false, std::sync::atomic::Ordering::Relaxed);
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

/// Keeps a framed window on its monitor ([`fit_window`]): a size set larger than the screen made a window that ran off
/// it, which Windows then cut down to its largest size, and moved, at the first touch of a corner.
pub(crate) fn keep_on_screen(window: &Window) {
    let Some(monitor) = window.current_monitor().or_else(|| window.primary_monitor()) else { return };
    let (inner, outer) = (window.inner_size(), window.outer_size());
    let frame = (outer.width.saturating_sub(inner.width), outer.height.saturating_sub(inner.height));
    // (a window with no place yet, as one not shown on some systems: centred)
    let place = window.outer_position().map_or((i32::MIN, i32::MIN), |p| (p.x, p.y));
    let system = work_area(&monitor);
    let area = system.unwrap_or_else(|| {
        let (at, size) = (monitor.position(), monitor.size());
        let taskbar = (TASKBAR_POINTS * monitor.scale_factor()).round() as u32;
        (at.x, at.y, size.width, size.height.saturating_sub(taskbar))
    });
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
    if window.fullscreen().is_some() || window.is_minimized() == Some(true) || window.is_maximized() {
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
    if window.fullscreen().is_some() {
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
    let mut app = App { model, textures, live, state: None, dragging: false, last: (0.0, 0.0), buttons: [false; 2], look_right: None, heading: 0.0, behind_set: false, world_in: false, last_follow: std::time::Instant::now(), auras: Vec::new(), placed: Default::default(), placed_trails: Default::default(), pulses: Default::default(), fx_clock: std::time::Instant::now(), bursts: Vec::new(), shots: Vec::new(), flares: Vec::new(), bolts: Vec::new(), wrecks_due: Vec::new(), wrecks: Vec::new(), flare1s: Vec::new(), falls: None, statel_effects: Vec::new(), lamps: Vec::new(), area_fog_base: None, sky: Default::default(), tried_sprites: Default::default(), effect_meshes: Default::default(), mesh_sheets: Default::default(), fxs_frame: None, script_meshes: Default::default(), named_sheets: Default::default(), sky_labels: Vec::new(), trails: Default::default(), motions: Default::default(), shake: (0.0, 0), own_base: [0.0; 3], own_velocity: [0.0; 3], own_at: std::time::Instant::now(), own_turn: 0.0, own_steerable: false, follow_turn: 0.0, steered_to: None, ground: None, zones: None, collision: None, camera_body: crate::vehicle::Body::without_gravity(), look_target: Default::default(), interior: None, rooms_shown: Vec::new(), room_hint: None, attractor_at: std::time::Instant::now(), casters: Vec::new(), character_parts: Vec::new(), highlight_runs: Default::default(), highlight_fades: Default::default(), follow_shift: [0.0; 3], environment: Default::default(), quake: Default::default(), quake_offset: [0.0; 3], wind: Default::default(), weather_fx: Default::default(), storms: Default::default(), confetti: Default::default(), motes: Default::default(), breath: Default::default(), footprints: Default::default(), sway: Default::default(), underwater: Default::default(), wind_at: std::time::Instant::now(), perf_memory_at: std::time::Instant::now() - std::time::Duration::from_secs(10), daylight: 1.0, steering: crate::camera::SteeringCamera::new(camera_mode(&settings.camera_mode)), mouse_look: (0.0, 0.0), wheel: 0.0, cam_reset: false, sight_kept: Vec::new(), sight_frame: 0, applied_shadows: settings.shadows, applied_vsync: settings.vsync, focused: true, frame_due: std::time::Instant::now(), keys: Input::default(), last_sent: Input::default(), settings, modifiers: Default::default(), held: Default::default(), script_moves: Default::default(), camera_script: crate::test_hooks::var("MAO_CAMERA_SCRIPT").map_or_else(Vec::new, |v| v.split(',').filter_map(|s| s.split_once(':').and_then(|(t, c)| Some((t.trim().parse().ok()?, c.trim().to_string())))).collect()), script_clock: std::time::Instant::now(), script_held: Vec::new(), home: None, preferred: None, hud: Hud::default(), moved: 0.0, pointer: Default::default(), screenshot: false, autorun: false, logged_out: false, connection_failed: None, own_alpha: 1.0, input_stopped: false, pad: Default::default(), pad_reader: None, pad_held: Vec::new(), pad_look: 0.0, pad_steering: false, pad_pointer: (0.0, 0.0), pad_at: std::time::Instant::now() };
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
            apply_mode(&w.window, self.settings.mode, self.settings.monitor);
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
        apply_mode(&window, self.settings.mode, self.settings.monitor);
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
        let size = window.inner_size();
        let mut config = surface.get_default_config(&gpu.adapter, size.width.max(1), size.height.max(1)).expect("a surface format");
        config.present_mode = present_mode(&surface, &gpu, self.settings.vsync);
        crate::ui::set_monitors(crate::launchwindow::monitor_names(&window));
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
        let Some(w) = self.state.as_mut() else { return };
        // (dead: every key, mouse button, wheel step and pointer move is dropped and the pointer is off, until the
        // character is alive again: `net::INPUT_STOPPED`. What was held when it began is let go, and nothing is
        // held when it ends. The window itself can still be closed.)
        let stopped = self.live.is_some() && crate::net::INPUT_STOPPED.load(std::sync::atomic::Ordering::Relaxed);
        if stopped != self.input_stopped {
            self.input_stopped = stopped;
            self.held.clear();
            self.buttons = [false; 2];
            self.mouse_look = (0.0, 0.0);
            self.wheel = 0.0;
            self.autorun = false;
            w.window.set_cursor_visible(!stopped);
        }
        if stopped && matches!(event, WindowEvent::KeyboardInput { .. } | WindowEvent::MouseInput { .. } | WindowEvent::MouseWheel { .. } | WindowEvent::CursorMoved { .. } | WindowEvent::Ime(_)) {
            // (the program still hands it to `AddUserInput`, for being away: a press, not a release)
            if matches!(&event, WindowEvent::KeyboardInput { event: k, .. } if k.state == ElementState::Pressed) || matches!(event, WindowEvent::MouseInput { state: ElementState::Pressed, .. } | WindowEvent::MouseWheel { .. } | WindowEvent::CursorMoved { .. }) {
                crate::afk::INPUT_WHILE_STOPPED.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            // (two key chords are let through, pressed: `FrameProcess` keeps the inputs 0x8002a and 0xe002f)
            let chord = matches!(&event, WindowEvent::KeyboardInput { event: k, .. } if k.state == ElementState::Pressed && passes_input_stop(k.physical_key, self.modifiers));
            if !chord {
                return;
            }
        }
        if let Some(ui) = w.ui.as_mut() {
            // The key the options window waits for goes to it, not to the interface.
            let capturing = (ui.rebinding.is_some() || ui.option_panel.wants_key()) && matches!(event, WindowEvent::KeyboardInput { .. });
            // (a button let go that went down in the world is the world's, wherever the pointer is now)
            let world_release = match &event {
                WindowEvent::MouseInput { state: ElementState::Released, button: MouseButton::Left, .. } => self.buttons[0],
                WindowEvent::MouseInput { state: ElementState::Released, button: MouseButton::Right, .. } => self.buttons[1],
                _ => false,
            };
            // (the keys held, Shift, Ctrl and Alt: the interface is told of them and takes nothing by it)
            ui.held_keys(&w.window, &event);
            let taken = !capturing && !matches!(event, WindowEvent::RedrawRequested | WindowEvent::ModifiersChanged(_) | WindowEvent::CloseRequested | WindowEvent::Resized(_)) && ui.event(&w.window, &event);
            if taken && !world_release {
                // (MAO_MOUSE_LOG=1: where the buttons go and what the mouse picks)
                if let (WindowEvent::MouseInput { state, button, .. }, true) = (&event, std::env::var_os("MAO_MOUSE_LOG").is_some()) {
                    eprintln!("mouse {button:?} {state:?} at {:?}: taken by the interface ({})", self.last, ui.under_pointer());
                }
                if matches!(event, WindowEvent::MouseInput { state: ElementState::Released, .. }) {
                    self.dragging = false;
                    if self.buttons != [false; 2] {
                        self.buttons = [false; 2];
                        self.look_right = None;
                        w.window.set_cursor_visible(true);
                        let _ = w.window.set_cursor_grab(CursorGrabMode::None);
                        self.keys.face = None;
                        self.keys.looking = false;
                        if let Some(live) = &self.live {
                            let _ = live.input.send(self.keys);
                        }
                    }
                }
                w.window.request_redraw();
                return;
            }
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                w.config.width = size.width.max(1);
                w.config.height = size.height.max(1);
                w.surface.configure(&w.gpu.device, &w.config);
                w.window.request_redraw();
            }
            // Playing: GUI.dll's `ActionViewMouseHandler_c`. Held and moved (FUN_1002ccbe), the left button looks
            // round with the camera (`LMBMouseLook`, on by default: `N3Msg_CameraMouseLookMovement`) and the right
            // one turns the character (`N3Msg_MouseMovement`; with Ctrl the camera only). A click without
            // moving the mouse (its mouse-up FUN_1002cfac): the left button selects what is under the pointer, the
            // right one uses it (a character's default action, `N3Msg_DefaultActionOnDynel`; anything else
            // `N3Msg_UseItem`). The middle button does nothing (FUN_1002ce31 acts on buttons 1 and 2 only, and no key
            // of the default table is bound to it; the client's own camera reset on it went on 2026-11-25: the
            // reset keeps its key, `Action::CameraReset`). The wheel zooms.
            WindowEvent::MouseInput { state, button: button @ (MouseButton::Left | MouseButton::Right), .. } if self.live.is_some() => {
                if state == ElementState::Pressed && !self.buttons[0] && !self.buttons[1] {
                    self.moved = 0.0;
                }
                // (with an item in hand the buttons do nothing here: FUN_1002ce31 and FUN_1002cfac ask for no drag object)
                // (an item of a container window in hand is one too: until 2026-11-23 a right click on a statue with a
                // bag's garden key in hand was also taken as a use of the statue alone)
                let free = crate::gear::held().is_none() && !crate::loot::item_in_hand();
                // (the second press of a double click: `N3Msg_DefaultActionOnDynel` at once, FUN_1002ce31)
                if state == ElementState::Pressed && button == MouseButton::Left && free && self.pointer.second_press(std::time::Instant::now(), self.last) {
                    let own = self.hud.pickables.iter().find(|p| p.own).map(|p| p.id);
                    if let Some(((kind, id), deed)) = crate::picking::double_click(self.pointer.under.get(), own, crate::prefs::on("DoubleclickAction")) {
                        eprintln!("double click: {kind:x} {id:x}");
                        self.keys.pick = (self.keys.pick.0.wrapping_add(1), kind, id, deed);
                    }
                }
                // (a release is a click unless the mouse went on a look round: the left button only looks round with
                // `LMBMouseLook`. Neither button asks about the other.)
                let looked = self.moved >= crate::picking::CLICK_TRAVEL && (button == MouseButton::Right || crate::prefs::on("LMBMouseLook"));
                let released = state == ElementState::Released && !looked && free;
                let clicked = if released && button == MouseButton::Left && self.buttons[0] {
                    Some(false)
                } else if released && button == MouseButton::Right && self.buttons[1] {
                    Some(true)
                } else {
                    None
                };
                self.buttons[(button == MouseButton::Right) as usize] = state == ElementState::Pressed;
                // (the last button pressed is the look's; letting go of either ends it, the other held or not)
                self.look_right = (state == ElementState::Pressed).then_some(button == MouseButton::Right);
                let log = std::env::var_os("MAO_MOUSE_LOG").is_some();
                if log {
                    eprintln!("mouse {button:?} {state:?} at {:?}: moved {:.3}, click {:?}, {} pickables", self.last, self.moved, clicked, self.hud.pickables.len());
                }
                // (GUI.dll FUN_1002cfac: `picking`'s clicks, on what the pointer is on)
                if let Some(right) = clicked {
                    let under = self.pointer.under.get();
                    let picked = if right {
                        crate::picking::right_click(under)
                    } else {
                        crate::picking::left_click(&self.pointer.line, self.hud.selected, under, self.modifiers.control_key(), self.modifiers.shift_key())
                    };
                    // (for the log: what a click met and took, by id)
                    eprintln!("click ({}): on the line {:x?}, under the pointer {:x?}, selected {:x?}, took {:x?}", if right { "right" } else { "left" }, self.pointer.line.iter().map(|l| l.1).collect::<Vec<_>>(), under.map(|u| u.1), self.hud.selected, picked);
                    if let Some(((kind, id), deed)) = picked {
                        self.keys.pick = (self.keys.pick.0.wrapping_add(1), kind, id, deed);
                    }
                }
                // (the left button looks round only with `LMBMouseLook`)
                let any = match self.look_right {
                    Some(true) => true,
                    Some(false) => crate::prefs::on("LMBMouseLook"),
                    None => false,
                };
                if !any {
                    self.keys.looking = false;
                }
                w.window.set_cursor_visible(!any);
                if any {
                    if w.window.set_cursor_grab(CursorGrabMode::Locked).is_err() {
                        let _ = w.window.set_cursor_grab(CursorGrabMode::Confined);
                    }
                } else {
                    let _ = w.window.set_cursor_grab(CursorGrabMode::None);
                }
                // (a press turns nothing: the right button's steering starts from the heading the character has, at its
                // first movement; FUN_1002ce31 only sets the look's kind. Until 2026-11-21 the character was swung round
                // here to face the camera.)
                self.keys.face = None;
                self.keys.forward = self.held.contains(&Action::Forward) || self.pad_held.contains(&Action::Forward) || self.autorun;
                if let Some(live) = &self.live {
                    let _ = live.input.send(self.keys);
                }
            }
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => self.dragging = state == ElementState::Pressed,
            WindowEvent::CursorMoved { position, .. } => {
                if self.dragging && self.live.is_none() {
                    w.camera.yaw -= (position.x - self.last.0) as f32 * 0.01;
                    w.camera.pitch = (w.camera.pitch + (position.y - self.last.1) as f32 * 0.01).clamp(-1.5, 1.5);
                    w.window.request_redraw();
                }
                self.last = (position.x, position.y);
            }
            WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
            // Playing (a live window): the keys come from the settings.
            WindowEvent::KeyboardInput { event, .. } if self.live.is_some() => {
                let PhysicalKey::Code(code) = event.physical_key else { return };
                let down = event.state == ElementState::Pressed;
                if down && w.ui.as_ref().is_some_and(|u| u.option_panel.wants_key()) {
                    // The option window's "Bind Key" box takes the key with the modifiers held (BindView_c FUN_100bcc67);
                    // a modifier by itself is no key here, nor is a key this client has no name for.
                    let modifier_only = matches!(code, KeyCode::ShiftLeft | KeyCode::ShiftRight | KeyCode::ControlLeft | KeyCode::ControlRight | KeyCode::AltLeft | KeyCode::AltRight | KeyCode::SuperLeft | KeyCode::SuperRight);
                    let binding = Binding { key: code, shift: self.modifiers.shift_key(), ctrl: self.modifiers.control_key(), alt: self.modifiers.alt_key() };
                    if !modifier_only && crate::settings::parse_binding(&crate::settings::binding_name(&binding)).is_some() {
                        if let Some(ui) = w.ui.as_mut() {
                            ui.option_panel.key_entered(binding);
                        }
                        w.window.request_redraw();
                    }
                    return;
                }
                if let Some(action) = w.ui.as_ref().and_then(|u| u.rebinding).filter(|_| down) {
                    // The options window is waiting for this key.
                    let modifier_only = matches!(code, KeyCode::ShiftLeft | KeyCode::ShiftRight | KeyCode::ControlLeft | KeyCode::ControlRight | KeyCode::AltLeft | KeyCode::AltRight | KeyCode::SuperLeft | KeyCode::SuperRight);
                    if !modifier_only {
                        if let Some(ui) = w.ui.as_mut() {
                            ui.rebinding = None;
                        }
                        if code != KeyCode::Escape || self.modifiers.shift_key() || self.modifiers.control_key() || self.modifiers.alt_key() {
                            let binding = Binding { key: code, shift: self.modifiers.shift_key(), ctrl: self.modifiers.control_key(), alt: self.modifiers.alt_key() };
                            self.settings.keymap.assign(action, binding);
                            self.settings.save();
                        }
                        w.window.request_redraw();
                    }
                    return;
                }
                if !down {
                    // A released key ends every held action it started.
                    for action in self.settings.keymap.actions_for_key(code) {
                        self.held.remove(&action);
                    }
                } else {
                    // (every action the key is bound to acts, as the original's providers do: `Keymap::actions`)
                    for action in self.settings.keymap.actions(code, self.modifiers) {
                        if self.act(event_loop, action, event.repeat) {
                            return;
                        }
                    }
                }
                self.send_moves();
                if let Some(w) = self.state.as_ref() {
                    w.window.request_redraw();
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed && !event.repeat && matches!(self.settings.keymap.action_any(event.physical_key, self.modifiers), Some(Action::CycleWindowMode | Action::ToggleFullscreen)) => {
                let action = self.settings.keymap.action_any(event.physical_key, self.modifiers);
                self.settings.mode = if action == Some(Action::CycleWindowMode) {
                    self.settings.mode.next()
                } else if self.settings.mode == WindowMode::Windowed {
                    WindowMode::Borderless
                } else {
                    WindowMode::Windowed
                };
                apply_mode(&w.window, self.settings.mode, self.settings.monitor);
                eprintln!("window mode: {}", self.settings.mode.name());
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                // WASD moves the view point over the ground (relative to where the
                // camera faces), Q and E down and up; the step grows with the distance.
                let step = w.camera.distance * 0.05;
                let (sin, cos) = w.camera.yaw.sin_cos();
                let forward = mao_render::glam::Vec3::new(-cos, -sin, 0.0);
                let right = mao_render::glam::Vec3::new(sin, -cos, 0.0);
                let delta = match event.physical_key {
                    PhysicalKey::Code(KeyCode::KeyW) => forward * step,
                    PhysicalKey::Code(KeyCode::KeyS) => -forward * step,
                    PhysicalKey::Code(KeyCode::KeyA) => -right * step,
                    PhysicalKey::Code(KeyCode::KeyD) => right * step,
                    PhysicalKey::Code(KeyCode::KeyE) => mao_render::glam::Vec3::Z * step,
                    PhysicalKey::Code(KeyCode::KeyQ) => -mao_render::glam::Vec3::Z * step,
                    PhysicalKey::Code(KeyCode::Escape) => {
                        event_loop.exit();
                        return;
                    }
                    _ => return,
                };
                w.camera.target += delta;
                w.window.request_redraw();
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let lines = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.0,
                };
                if self.live.is_some() {
                    // (a notch up zooms the game's camera in, when the wheel over the world is set to zoom:
                    // `MouseWheel` 0, which N3.dll's camera connects its zoom by, 0x100215c8. 1 scrolls the rollup
                    // column instead (`rollup::wheel`); 2 does nothing.)
                    // (a notch moves the camera `ZoomSpeed` / 10 units, 2 at the default 20: N3.dll FUN_100200ef)
                    let mode = crate::prefs::get("MouseWheel").unwrap_or(0.0);
                    if mode == 0.0 {
                        self.wheel -= lines * crate::prefs::get("ZoomSpeed").unwrap_or(20.0) as f32 / 10.0;
                    } else if mode == 1.0 {
                        crate::rollup::wheel(lines);
                    }
                } else {
                    let closest = w.scene.radius * 0.1;
                    w.camera.distance = (w.camera.distance * (1.0 - lines * 0.1)).max(closest);
                }
                w.window.request_redraw();
            }
            WindowEvent::RedrawRequested => {
                let mut prof_t = std::time::Instant::now();
                // Queued hotbar presses fire as soon as something in their slot is ready.
                if let Some(ui) = w.ui.as_mut() {
                    let now = ui.now();
                    for action in ui.hotbars.tick(now) {
                        fire_action(&action, &mut self.keys, &mut self.hud);
                    }
                    // Only a change goes to the network thread (a redraw can come thousands of times a second).
                    if let Some(live) = &self.live {
                        if self.keys != self.last_sent {
                            self.last_sent = self.keys;
                            let _ = live.input.send(self.keys);
                        }
                    }
                    // (what the client said since the last frame goes to the chat window as its feedback lines, where
                    // the original writes its messages: there is no message box of the client's own)
                    for text in self.hud.told.drain(..) {
                        ui.chat.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, text));
                    }
                }
                // The game's camera is stepped once the character's place for this frame is known (below).
                let dt = self.last_follow.elapsed().as_secs_f32().min(0.25);
                self.last_follow = std::time::Instant::now();
                if let Some(live) = &mut self.live {
                    // Every update counts; the last one's picture is drawn.
                    let mut updates: Vec<Update> = live.overlays.try_iter().collect();
                    // The game's connection thread ends with the connection: the server logged the character out, or
                    // the thread failed, which is told once the window is gone.
                    if matches!(live.overlays.try_recv(), Err(std::sync::mpsc::TryRecvError::Disconnected)) && !self.logged_out {
                        self.logged_out = true;
                        self.connection_failed = live.connection.take().and_then(crate::crash::panic_of);
                        event_loop.exit();
                    }
                    for u in &mut updates {
                        self.hud.target = u.target.take();
                        self.hud.selected = u.selected;
                        if let Some(bars) = u.target_bars.take() {
                            self.hud.target_bars = bars;
                        }
                        if let Some(d) = u.destinations.take() {
                            self.hud.destinations = Some(d);
                        }
                        if let Some(ui) = w.ui.as_mut() {
                            if let Some(offers) = u.missions.take() {
                                ui.mission.set_offers(offers);
                            }
                            if let Some(status) = u.mission_status.take() {
                                ui.mission.status = status;
                            }
                            if std::mem::take(&mut u.mission_accepted) {
                                ui.mission.accepted();
                            }
                            if let Some(entries) = u.mail_entries.take() {
                                ui.mail.set_entries(entries);
                            }
                            if let Some(opened) = u.mail_opened.take() {
                                ui.mail.opened = Some(opened);
                            }
                            for url in std::mem::take(&mut u.info_urls) {
                                ui.info.show_url(&url);
                            }
                            for which in std::mem::take(&mut u.notices) {
                                ui.notice(which);
                            }
                            for name in std::mem::take(&mut u.open_windows) {
                                match name {
                                    // (the laser target's window is the orbital attack's or the airstrike's)
                                    "laser" => ui.laser.show_kind(false),
                                    "airstrike" => ui.laser.show_kind(true),
                                    _ => {
                                        ui.set_window(name, true);
                                    }
                                }
                            }
                            if let Some(request) = u.browser.take() {
                                ui.browser.show_page(request);
                            }
                            if let Some(state) = u.shop.take() {
                                ui.shop.set(state);
                            }
                            for change in std::mem::take(&mut u.shop_changes) {
                                ui.shop.apply(change);
                            }
                            for what in std::mem::take(&mut u.mission_log) {
                                ui.mission_log.arrived(what);
                            }
                            for id in std::mem::take(&mut u.missions_removed) {
                                ui.mission_log.remove(id);
                            }
                            if !u.npc_chat.is_empty() {
                                ui.npc_chat.own_name = self.hud.character_name.clone();
                                for event in std::mem::take(&mut u.npc_chat) {
                                    ui.npc_chat.apply(event);
                                }
                            }
                            if let Some((id, flags)) = u.mail_flags.take() {
                                ui.mail.set_flags(id, flags);
                            }
                            if let Some(rows) = u.teleport.take() {
                                ui.teleport.set(rows);
                            }
                            if let Some(place) = u.queue_place.take() {
                                ui.signup.set_place(place);
                            }
                            if let Some(tags) = u.laser_tags.take() {
                                ui.laser.set(tags);
                            }
                            for event in std::mem::take(&mut u.battle) {
                                // (an arrival and an invitation close the signup terminal)
                                if ui.battle.apply(event) {
                                    ui.signup.open = false;
                                }
                            }
                            if let Some(flags) = u.checklist.take() {
                                let line = ui.tower.set_flags(flags);
                                ui.tower.pending.extend(line);
                            }
                            if let Some(session) = u.city.take() {
                                ui.city_terminal.set(session);
                            }
                            if let Some(data) = u.city_map.take() {
                                ui.city_terminal.set_map(data);
                            }
                            if let Some(n) = u.mail_count.take() {
                                ui.mail.count = Some(n);
                            }
                        }
                        if let Some((name, stats, parts)) = u.stats.take() {
                            self.hud.character_name = name;
                            self.hud.stats = stats;
                            self.hud.stat_parts = parts;
                        }
                        if let (Some(patch), Some(ui)) = (u.map.take(), w.ui.as_mut()) {
                            if let Some(pf) = patch.playfield {
                                self.hud.playfield = pf;
                            }
                            ui.automap.apply(patch);
                        }
                        if let Some(ui) = w.ui.as_mut() {
                            for line in std::mem::take(&mut u.chat_lines) {
                                ui.chat.log = true;
                                ui.chat.push(line);
                            }
                        }
                        if let Some(loot) = u.loot.take() {
                            self.hud.loot = loot;
                        }
                        if let Some(bags) = u.bags.take() {
                            self.hud.bags = bags;
                        }
                        if let Some(perks) = u.perk_list.take() {
                            self.hud.perk_state = perks;
                        }
                        if let Some(programs) = u.programs.take() {
                            self.hud.programs = programs;
                        }
                        if let Some(perks) = u.perk_actions.take() {
                            crate::actions::set_perks(&perks);
                            self.hud.perk_actions = perks;
                        }
                        for (what, flag, name) in u.duel.drain(..) {
                            // (a challenge puts its box up: received, or one's own sent; anything else takes it down)
                            self.hud.duel = (self.hud.duel.0.wrapping_add(1), (what == 0).then(|| (flag == 0, name.clone())));
                        }
                        if let Some(specials) = u.specials.take() {
                            self.hud.specials = Some(specials);
                        }
                        if let Some(friends) = u.friends.take() {
                            self.hud.friends = friends;
                        }
                        if let Some(items) = u.gear.take() {
                            self.hud.gear = items;
                        }
                        if let Some(flying) = u.flying.take() {
                            self.hud.flying = flying;
                            if !flying {
                                self.keys.pitch = 0.0;
                            }
                        }
                        if let Some((name, items)) = u.inspected.take() {
                            self.hud.inspected = (self.hud.inspected.0 + 1, name, items);
                        }
                        if let Some(nanos) = u.nanos.take() {
                            self.hud.nanos = nanos;
                        }
                        if let Some(lists) = u.target_nanos.take() {
                            self.hud.target_nanos = lists;
                        }
                        if let Some(name) = u.location.take() {
                            self.hud.location = name;
                        }
                        if let Some(p) = u.pickables.take() {
                            self.hud.pickables = p;
                        }
                        if let Some(ui) = w.ui.as_mut() {
                            let now = ui.now();
                            for (stat, seconds) in std::mem::take(&mut u.special_cooldowns) {
                                ui.hotbars.set_special_cooldown(stat, seconds as f64, now);
                                crate::actions::set_lock(stat, seconds);
                            }
                        }
                        if let Some(auras) = u.auras.take() {
                            self.auras = auras;
                        }
                        // (each effect made only while its category is on: Gamecode's `isEffectInCategoryActive`, the
                        // option panel's Effects switches; a shot's trail and flash are the tracers', a cast's the nano
                        // effects', a lone flare and a landing others', a strike the environment's)
                        let shown = crate::prefs::effect_category_active;
                        for shot in u.shots.take().unwrap_or_default() {
                            if shown(crate::prefs::TRACERS) {
                                // (a wreck in its hit is made as the hit lands, at its own start in the hit's sequence)
                                let flight = if shot.from != shot.to { crate::effects::FLIGHT } else { 0.0 };
                                for (wreck, start) in shot.hit.as_ref().map(crate::effects::visual_wrecks).unwrap_or_default() {
                                    self.wrecks_due.push((std::time::Instant::now() + std::time::Duration::from_secs_f32((flight + start).max(0.0)), shot.to, wreck.clone()));
                                }
                                self.shots.push((std::time::Instant::now(), shot));
                            }
                        }
                        for cast in u.bursts.take().unwrap_or_default() {
                            if shown(crate::prefs::NANO) {
                                self.bursts.push((std::time::Instant::now(), cast));
                            }
                        }
                        for bolt in std::mem::take(&mut u.bolts) {
                            if shown(crate::prefs::TRACERS) {
                                self.bolts.push(bolt);
                            }
                        }
                        for (at, flare) in std::mem::take(&mut u.flares) {
                            if shown(crate::prefs::OTHERS) {
                                self.flares.push((std::time::Instant::now(), at, flare));
                            }
                        }
                        for (at, flare) in std::mem::take(&mut u.flare1s) {
                            if shown(crate::prefs::OTHERS) {
                                let salt = at.iter().fold(self.flare1s.len() as u32, |h, v| h.rotate_left(7) ^ v.to_bits());
                                self.flare1s.push((std::time::Instant::now(), at, flare, salt));
                            }
                        }
                        if let Some(lamps) = u.lamps.take() {
                            self.lamps = lamps;
                        }
                        if let Some(list) = u.statel_effects.take() {
                            self.statel_effects = list.into_iter().map(|(visual, places)| (std::time::Instant::now(), visual, places)).collect();
                        }
                        if let Some((feet, visual)) = u.falls.take() {
                            self.falls = visual.filter(|_| !feet.is_empty()).map(|v| (std::time::Instant::now(), feet.into_iter().map(|p| [p[0], p[2], p[1]]).collect(), v));
                        }
                        let ground = self.ground.clone();
                        for (mut at, seed) in std::mem::take(&mut u.strikes) {
                            if shown(crate::prefs::ENVIRONMENT) {
                                // (the client's own lightning: struck nearer the character, and half the time a second
                                // strike close by a moment later, `crate::fxtest::queue`)
                                if self.settings.modern_lightning {
                                    let o = self.own_base;
                                    at = [o[0] + (at[0] - o[0]) * MODERN_NEARER, at[1], o[2] + (at[2] - o[2]) * MODERN_NEARER];
                                    let u = |k: u32| crate::lightning::unit(seed, k);
                                    if u(90) < 0.55 {
                                        let next = [at[0] + (u(92) - 0.5) * 300.0, at[1], at[2] + (u(93) - 0.5) * 300.0];
                                        crate::fxtest::queue(0.35 + 1.4 * u(91), crate::fxtest::Place::At(next), seed ^ 0x5bd1_e995);
                                    }
                                }
                                self.sky.strike(at, seed, &|x, z| ground.as_ref().map(|(t, o)| t.height_at(x, z, t.height_scale) + o));
                            }
                        }
                        if let Some(f) = u.sky_frame.take() {
                            self.fxs_frame = Some(f);
                        }
                        for (key, at, turn, visual) in std::mem::take(&mut u.placed) {
                            match (self.placed.get_mut(&key), visual) {
                                (Some(p), _) => (p.1, p.3) = (at, turn),
                                (None, Some(visual)) => {
                                    self.placed.insert(key, (std::time::Instant::now(), at, visual, turn));
                                }
                                (None, None) => {}
                            }
                        }
                        for key in std::mem::take(&mut u.placed_gone) {
                            self.placed.remove(&key);
                            self.placed_trails.remove(&key);
                        }
                        for at in std::mem::take(&mut u.landings) {
                            if shown(crate::prefs::OTHERS) {
                                self.sky.landing(at, &|x, z| ground.as_ref().map(|(t, o)| t.height_at(x, z, t.height_scale) + o));
                            }
                        }
                        // (a strike near shakes the view, as the original's does, unless the setting says not to)
                        for level in std::mem::take(&mut u.jolts) {
                            if self.settings.lightning_shake {
                                self.quake.jolt(level);
                            }
                        }
                        if let Some(labels) = u.labels.take() {
                            self.hud.labels = labels.into_iter().map(|(p, text)| Label { world: mao_render::glam::Vec3::from(p), text }).collect();
                        }
                    }
                    // (a scene, an environment or a daylight comes once, in one update: one that came before the last must
                    // not be lost with it, or a zoning's new playfield is never drawn and the loading screen stays)
                    let (mut scene, mut environment, mut daylight) = (None, None, None);
                    // (a new camera unless every scene of the lot is the same playfield again)
                    let mut keep_camera = true;
                    for u in updates.iter_mut() {
                        if let Some(s) = u.scene.take() {
                            scene = Some(s);
                            keep_camera &= u.keep_camera;
                        }
                        if let Some(e) = u.environment.take() {
                            environment = Some(e);
                        }
                        if let Some(d) = u.daylight.take() {
                            daylight = Some(d);
                        }
                    }
                    let latest = updates.into_iter().last();
                    if let Some(mut update) = latest {
                        (update.scene, update.environment, update.daylight) = (scene, environment, daylight);
                        update.keep_camera = keep_camera && update.scene.is_some();
                        // (the first world update after logging in: the world is in, and the loading screen goes once
                        // the window shows it, `StartClosingLoadscreenMessage`: see `LOAD_CLOSED`; the login's playfield
                        // was drawn before the window opened, so no scene comes with it)
                        self.world_in = true;
                        self.hud.position = update.own;
                        self.hud.heading = self.heading;
                        self.hud.map_dots = std::mem::take(&mut update.map_dots);
                        self.hud.pf_dots = std::mem::take(&mut update.pf_dots);
                        if let Some(towers) = update.towers.take() {
                            self.hud.towers = towers;
                        }
                        if let Some(map) = update.land_map.take() {
                            self.hud.land_map = map;
                        }
                        if let Some(info) = update.lc_district.take() {
                            self.hud.lc_district = info;
                        }
                        self.hud.nameplates = std::mem::take(&mut update.nameplates);
                        let now = std::time::Instant::now();
                        for (at, text, colour, own) in std::mem::take(&mut update.combat_texts) {
                            self.hud.combat_texts.push(crate::ui::CombatText { world: mao_render::glam::Vec3::from(at), text, colour, own, born: now });
                        }
                        self.hud.combat_texts.retain(|t| t.born.elapsed().as_secs_f32() < crate::ui::COMBAT_TEXT_LIFE);
                        self.hud.first_person = self.steering.is_first_person();
                        if let Some(h) = update.heading {
                            self.heading = h;
                            if !self.behind_set {
                                self.behind_set = true;
                                w.camera.yaw = yaw_behind(h);
                            }
                        }
                        self.ground = update.ground.take();
                        self.zones = update.zones.take();
                        if let Some(c) = update.collision.take() {
                            self.collision = Some(c);
                        }
                        if let Some(interior) = update.interior.take() {
                            self.interior = interior;
                            self.room_hint = None;
                            self.rooms_shown = Vec::new();
                            self.steering.attractor = None;
                        }
                        if let Some(shown) = update.rooms_shown.take() {
                            self.rooms_shown = shown;
                        }
                        if let Some(e) = update.environment.take() {
                            self.environment = e;
                        }
                        if let Some(d) = update.daylight.take() {
                            self.daylight = d;
                        }
                        if let Some(model) = &update.scene {
                            let uploading = std::time::Instant::now();
                            w.scene = w.renderer.upload(&w.gpu, model, &mut |k, i| self.textures.get_for_upload(k, i));
                            profile!("[profile] area scene upload {:?} ({} parts)", uploading.elapsed(), model.parts.len());
                            w.scene.fog = fog_for(self.settings.view_distance);
                            // (the world is in: the loading screen goes, `StartClosingLoadscreenMessage`)
                            crate::loading::done();
                        }
                        let own_started = std::time::Instant::now();
                        // (into the last update's buffers where the parts kept their sizes: `Renderer::reupload`)
                        w.renderer.reupload_follow(&w.gpu, &mut w.scene, &update.own_model, &mut |k, i| self.textures.get_for_upload(k, i));
                        crate::prof::add("upload-own", own_started.elapsed());
                        self.casters = std::mem::take(&mut update.casters);
                        self.character_parts = std::mem::take(&mut update.character_parts);
                        // (a playfield entered, the first one too: the original makes a new camera behind the character;
                        // the same when the server sets the character down elsewhere in the playfield it is in, which is
                        // the playfield's message again and so the original's `SetMainDynel` again: until 2026-11-11 the
                        // old camera was left to find its way from where the character died)
                        // (the wrecks standing in the playfield left are not this one's)
                        if update.scene.is_some() && !update.keep_camera {
                            self.wrecks.clear();
                            self.wrecks_due.clear();
                        }
                        if let (true, Some(p)) = ((update.scene.is_some() && !update.keep_camera) || update.new_camera, update.own) {
                            self.steering.create(p, self.heading);
                        }
                        if let Some(p) = update.own {
                            self.own_base = p;
                            self.own_velocity = update.own_velocity;
                            (self.own_turn, self.own_steerable) = (update.own_turn, update.own_steerable);
                            // (from when the character was there, not from when the update is read, a frame or two later:
                            // see `Update::own_time`)
                            self.own_at = update.own_time.unwrap_or_else(std::time::Instant::now);
                        }
                        let uploading = std::time::Instant::now();
                        w.renderer.reupload_overlay(&w.gpu, &mut w.scene, &update.model, &mut |k, i| self.textures.get_for_upload(k, i));
                        crate::prof::add("upload-overlay", uploading.elapsed());
                        if std::env::var_os("MAO_PROFILE").is_some() && uploading.elapsed() > std::time::Duration::from_millis(2) {
                            eprintln!("[profile] overlay upload {:?}", uploading.elapsed());
                        }
                    }
                    // Between updates the character and the camera move on at the speed it was walking at,
                    // so they glide at the frame rate instead of stepping with the network.
                    if self.hud.position.is_some() {
                        let ahead = self.own_at.elapsed().as_secs_f32().min(0.12);
                        let [x, y, z] = self.own_base;
                        // (turned on as the mouse or the keys turn it since: `own_turned`; the body about its feet)
                        // (the mouse's steering let go: the character stays at the heading it was steered to, which the
                        // network thread has taken, rather than going back to the last update's for a moment)
                        match self.keys.face {
                            Some(face) => self.steered_to = Some(face),
                            None => {
                                if let Some(face) = self.steered_to.take().filter(|_| self.own_steerable) {
                                    self.heading = face;
                                }
                            }
                        }
                        // (the keys' turn only while a turn key is still held here: let go, it stops at the update's heading)
                        self.follow_turn = own_turned(self.heading, self.keys.face, self.own_steerable, if self.keys.turn != 0 { self.own_turn } else { 0.0 }, ahead);
                        let [vx, _, vz] = turned_motion(self.own_velocity, self.follow_turn);
                        let (px, pz) = (x + vx * ahead, z + vz * ahead);
                        w.scene.move_follow_turned(&w.gpu, mao_render::glam::Vec3::new(vx * ahead, vz * ahead, 0.0), mao_render::glam::Vec3::new(x, z, y), -self.follow_turn);
                        self.follow_shift = [vx * ahead, vz * ahead, 0.0];
                        // (and its name tag with it: `nametag::Tag::own`)
                        for t in self.hud.nameplates.iter_mut().filter(|t| t.own) {
                            (t.at[0], t.at[1]) = (px, pz);
                        }
                        // The player's feet: the sun's shadow map is drawn round them.
                        w.scene.player = Some(mao_render::glam::Vec3::new(px, pz, y));
                        // The game's camera: the original's steered vehicle (see `camera.rs`), looking at the head, in the
                        // server's frame; the terrain stands in for its lines of sight.
                        // (the camera script's keys: see `camera_script`)
                        let now = std::time::Instant::now();
                        let mut script_pressed = false;
                        while self.camera_script.first().is_some_and(|(t, _)| self.script_clock.elapsed().as_secs_f32() >= *t) {
                            let (_, what) = self.camera_script.remove(0);
                            // (a step for the interface: its argument may hold a slash, as a chat command does)
                            // (`pitch@<radians>`: the flying character's elevation, as the right button's mouse gives it)
                            if let Some(v) = what.strip_prefix("pitch@") {
                                self.keys.pitch = v.trim().parse().unwrap_or(0.0);
                                continue;
                            }
                            // (`face@<radians>`: the heading the held right button's mouse steers the character to;
                            // `face@off`: the button let go)
                            if let Some(v) = what.strip_prefix("face@") {
                                self.keys.face = v.trim().parse().ok();
                                continue;
                            }
                            if what.contains('@') {
                                if !w.ui.as_mut().is_some_and(|ui| ui.script(&what)) {
                                    eprintln!("camera script: no step {what:?}");
                                }
                                continue;
                            }
                            let (name, secs) = what.split_once('/').map_or((what.as_str(), 1.0), |(n, s)| (n, s.parse().unwrap_or(1.0)));
                            match name {
                                "screenshot" => self.screenshot = true,
                                "log" => {
                                    // (the damage meter's figures, for a test of a fight)
                                    eprintln!("damage meter (all fights, pets apart):
{}taken:
{}", crate::damage::with(|m| m.report(&crate::damage::Query { view: crate::damage::View::All, ..Default::default() })), crate::damage::with(|m| m.report(&crate::damage::Query { view: crate::damage::View::All, mode: crate::damage::Mode::Taken, ..Default::default() })));
                                    let (e, t) = (w.camera.eye(), w.camera.target);
                                    eprintln!("camera: eye ({:.2}, {:.2}, {:.2}) target ({:.2}, {:.2}, {:.2}) look {:?} feet ({px:.2}, {y:.2}, {pz:.2}) {} own casters {:?}", e.x, e.z, e.y, t.x, t.z, t.y, self.look_target.local, self.steering.debug(), self.casters.iter().filter(|c| c.own).map(|c| (c.translation, c.attractors.iter().map(|(n, m)| (n.clone(), [m[12], m[13], m[14]])).collect::<Vec<_>>())).collect::<Vec<_>>());
                                    let nearest = self.falls.as_ref().and_then(|(_, feet, _)| feet.iter().map(|f| ((f[0] - e.x).powi(2) + (f[1] - e.y).powi(2) + (f[2] - e.z).powi(2)).sqrt()).fold(None, |m: Option<f32>, d| Some(m.map_or(d, |m| m.min(d)))));
                                    eprintln!("falls: {} feet, nearest {:?} from the eye, environment effects {}", self.falls.as_ref().map_or(0, |(_, f, _)| f.len()), nearest, crate::prefs::effect_category_active(crate::prefs::ENVIRONMENT));
                                }
                                _ => match crate::settings::ACTIONS.iter().find(|(_, n, _)| *n == name) {
                                    Some((a, _, _)) => {
                                        // (the keys that act once as they go down: the same counters the keyboard steps)
                                        let slot = match a {
                                            Action::NextHostileTarget => Some(0),
                                            Action::PrevHostileTarget => Some(1),
                                            Action::NextFriendlyTarget => Some(2),
                                            Action::PrevFriendlyTarget => Some(3),
                                            Action::Attack => Some(4),
                                            Action::SitStand => Some(5),
                                            Action::Use => Some(6),
                                            _ => None,
                                        };
                                        if let Some(slot) = slot {
                                            self.keys.commands[slot] = self.keys.commands[slot].wrapping_add(1);
                                            script_pressed = true;
                                        }
                                        // (and the options' key)
                                        if *a == Action::ToggleOptions {
                                            if let Some(ui) = w.ui.as_mut() {
                                                ui.toggle_options();
                                            }
                                        }
                                        if *a == Action::SelectSelf {
                                            self.keys.select_self = self.keys.select_self.wrapping_add(1);
                                            script_pressed = true;
                                        }
                                        self.script_held.push((*a, now + std::time::Duration::from_secs_f32(secs)))
                                    }
                                    None => eprintln!("camera script: no action {name:?}"),
                                },
                            }
                        }
                        self.script_held.retain(|(_, until)| *until > now);
                        // (the script's movement keys, held as long as the step says, go to the character as the keyboard's do)
                        let scripted = |a: Action| self.script_held.iter().any(|(x, _)| *x == a);
                        let moves = (scripted(Action::Forward), scripted(Action::Back), scripted(Action::Jump), scripted(Action::TurnRight) as i8 - scripted(Action::TurnLeft) as i8, scripted(Action::StrafeRight) as i8 - scripted(Action::StrafeLeft) as i8);
                        if moves != self.script_moves || script_pressed {
                            self.script_moves = moves;
                            let real = |a: Action| self.held.contains(&a) || self.pad_held.contains(&a);
                            self.keys.forward = real(Action::Forward) || self.autorun || moves.0;
                            self.keys.back = real(Action::Back) || moves.1;
                            self.keys.jump = real(Action::Jump) || moves.2;
                            self.keys.turn = (real(Action::TurnRight) as i8 - real(Action::TurnLeft) as i8 + moves.3).clamp(-1, 1);
                            self.keys.strafe = (real(Action::StrafeRight) as i8 - real(Action::StrafeLeft) as i8 + moves.4).clamp(-1, 1);
                            if let Some(live) = &self.live {
                                let _ = live.input.send(self.keys);
                            }
                        }
                        let held = |a: Action| self.held.contains(&a) || self.pad_held.contains(&a) || self.script_held.iter().any(|(x, _)| *x == a);
                        // (the controller's look up or down goes with the mouse's)
                        let pad_look = std::mem::take(&mut self.pad_look);
                        let inputs = crate::camera::Inputs {
                            rotate_left: held(Action::CameraRotateLeft),
                            rotate_right: held(Action::CameraRotateRight),
                            rotate_up: held(Action::CameraRotateUp),
                            rotate_down: held(Action::CameraRotateDown),
                            zoom_in: held(Action::CameraZoomIn),
                            zoom_out: held(Action::CameraZoomOut),
                            mouse: if self.buttons == [false; 2] { (0.0, pad_look) } else { (self.mouse_look.0, self.mouse_look.1 + pad_look) },
                            wheel: std::mem::take(&mut self.wheel),
                            reset: std::mem::take(&mut self.cam_reset),
                            hold_third: !crate::prefs::on("ZoomTo1stPerson"),
                        };
                        // (the own character's head, for its fading as the camera comes close)
                        let own_head = self.casters.iter().find(|c| c.own).map(|c| c.shifted(self.follow_shift)).and_then(|c| c.attractors.iter().find(|(n, _)| n == "Attractor01_head").map(|(_, m)| [m[12], m[13], m[14]]));
                        self.mouse_look = (0.0, 0.0);
                        // The look target: the body's camera attractor in the character's frame (the posed body moved on with the
                        // character), smoothed as the original smooths it, then turned by the facing and put at the feet.
                        let attractor = self.casters.iter().find(|c| c.own).map(|c| c.shifted(self.follow_shift)).and_then(|c| {
                            let find = |name: &str| c.attractors.iter().find(|(n, _)| n == name).map(|(_, m)| [m[12] - px, m[13] - y, m[14] - pz]);
                            // (no player body has the camera attractor: the head's, `AttractorMesh::GetName(0)`, stands in as in the original)
                            find("Attractor31_camera").or_else(|| find("Attractor01_head"))
                        });
                        let no_bob = crate::prefs::get("UseNoBobCamera").is_some_and(|v| v != 0.0);
                        // (`MAO_CAMERA_PER_FRAME=1`: the smoothing by the frame, as the original has it and as it was here until
                        // 2026-11-11, to compare: see `camera::ORIGINAL_FPS`)
                        static PER_FRAME: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
                        let per_frame = *PER_FRAME.get_or_init(|| std::env::var_os("MAO_CAMERA_PER_FRAME").is_some());
                        let local = self.look_target.update(if per_frame { 1.0 } else { dt * crate::camera::ORIGINAL_FPS }, attractor.map(|a| crate::camera::rotate_y(a, -self.heading)), self.steering.is_first_person(), no_bob);
                        // (the attractor stands as the update posed the body, at `self.heading`; the body is drawn turned on
                        // by `follow_turn`, and the camera goes with it)
                        let shown_heading = self.heading + self.follow_turn;
                        let look = {
                            let t = crate::camera::rotate_y(local, shown_heading);
                            [px + t[0], y + t[1], pz + t[2]]
                        };
                        let ground = self.ground.clone();
                        // (the playfield as the camera's vehicle asks for it, `camera::Surface`: the zones' surfaces and the tile-map
                        // ground as `n3TilemapSurface_t` has them, the rooms, and without surfaces the props' meshes)
                        let mut surface = CameraSurface {
                            ground: self.zones.clone().map(|z| crate::vehicle::Ground { zones: z, terrain: ground.as_ref().map(|(t, _)| (t.clone(), t.height_scale)), offset: ground.as_ref().map_or(0.0, |(_, o)| *o) }),
                            terrain: ground.clone(),
                            collision: self.collision.clone(),
                            interior: self.interior.clone(),
                            rooms_shown: self.rooms_shown.clone(),
                            hint: self.room_hint,
                            body: &mut self.camera_body,
                        };
                        let mut los = |a: [f32; 3], b: [f32; 3]| -> bool { crate::camera::Surface::line_of_sight(&mut surface, a, b) };
                        let speed = (vx * vx + vz * vz).sqrt();
                        // The room's camera attractors (`n3Playfield_t::RunCameraSelectionCollChecks`, every tenth of a second): of
                        // the room's enabled vantage points that see the character, the one of least cost (`PointCameraAttractor_t`'s
                        // table, slot 3) — the squared distance, or 10000 when it stands within half a unit of the character; a
                        // thousand per unit the character is beyond the guide's radius; a hundred when it looks at the character the
                        // way the camera's present point does; 10000 for a point under a tenth of a unit high. None, and the camera
                        // steers as usual.
                        if self.attractor_at.elapsed() >= std::time::Duration::from_millis(100) {
                            self.attractor_at = std::time::Instant::now();
                            let target = look;
                            let guide_now = self.steering.attractor.unwrap_or(target);
                            self.steering.attractor = self.interior.as_ref().and_then(|interior| {
                                let room = interior.room_at([px, y, pz], self.room_hint)?;
                                self.room_hint = Some(room);
                                let mut best: Option<(f32, [f32; 3])> = None;
                                for a in interior.rooms.rooms[room].attractors.iter().filter(|a| a.enabled()) {
                                    if !los(a.position, target) {
                                        continue;
                                    }
                                    let d = [target[0] - a.position[0], target[1] - a.position[1], target[2] - a.position[2]];
                                    let mut cost = if d[0].hypot(d[2]) >= 0.5 { d[0] * d[0] + d[1] * d[1] + d[2] * d[2] } else { 10000.0 };
                                    let g = ((a.guide[0] - target[0]).powi(2) + (a.guide[1] - target[1]).powi(2) + (a.guide[2] - target[2]).powi(2)).sqrt();
                                    if g > a.radius {
                                        cost += (g - a.radius) * 1000.0;
                                    }
                                    let n = [guide_now[0] - a.position[0], guide_now[1] - a.position[1], guide_now[2] - a.position[2]];
                                    let (ln, ld) = ((n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt(), (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt());
                                    if ln > 0.5 && ld > 0.0 && (n[0] * d[0] + n[1] * d[1] + n[2] * d[2]) / (ln * ld) > 0.9 {
                                        cost += 100.0;
                                    }
                                    if a.position[1] < 0.1 {
                                        cost += 10000.0;
                                    }
                                    if best.is_none_or(|(c, _)| cost < c) {
                                        best = Some((cost, a.position));
                                    }
                                }
                                best.map(|(_, at)| at)
                            });
                        }
                        let (eye, at) = self.steering.update(dt, look, shown_heading, speed, inputs, &mut surface);
                        // (the own body: not drawn in first person unless `ShowMyCharacter` is on, N3.dll's
                        // `n3VisualDynel_t::Run` 0x10019927; else faded as the camera nears its head, `own_fade`)
                        self.own_alpha = if self.steering.is_first_person() && !crate::prefs::get("ShowMyCharacter").is_some_and(|v| v != 0.0) {
                            0.0
                        } else {
                            let pref = |name: &str, or: f32| crate::prefs::get(name).map_or(or, |v| v as f32);
                            let distance = own_head.map(|h| ((h[0] - eye[0]).powi(2) + (h[1] - eye[1]).powi(2) + (h[2] - eye[2]).powi(2)).sqrt());
                            match distance {
                                Some(d) if pref("FadeCharacter", 1.0) != 0.0 => own_fade(d, pref("FadeCharacterStartDist", 1.5), pref("FadeCharacterEndDist", 0.7), pref("FadeCharacterEndAlpha", 0.15)),
                                _ => 1.0,
                            }
                        };
                        // (`MAO_CAMERA_TRACE=1`: every frame's time, eye, look target and feet, to measure how steadily the
                        // camera goes)
                        static TRACE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
                        if *TRACE.get_or_init(|| std::env::var_os("MAO_CAMERA_TRACE").is_some()) {
                            eprintln!("cam-trace {:.4} eye {:.4} {:.4} {:.4} look {:.4} {:.4} {:.4} feet {:.4} {:.4} {:.4}", self.script_clock.elapsed().as_secs_f64(), eye[0], eye[1], eye[2], at[0], at[1], at[2], px, y, pz);
                        }
                        w.camera = mao_render::Camera::looking(mao_render::glam::Vec3::new(eye[0], eye[2], eye[1]), mao_render::glam::Vec3::new(at[0], at[2], at[1]));
                        if self.steering.is_first_person() {
                            // (looking out of the head: the target is a step ahead, the eye at the head)
                            w.camera.distance = 0.01;
                        }
                    }
                }
                // The sparks of the running nano programs, where they are now (the character's own glides with it).
                {
                    let time = self.fx_clock.elapsed().as_secs_f32();
                    // (the wind run on from the weather's wind, entry 7, and handed to the effects that it pushes)
                    let frame_time = self.wind_at.elapsed().as_secs_f32();
                    self.wind.advance(self.environment.weather[7], frame_time);
                    // (the quake: its sound, or stopped, and the eye's shake)
                    let (quake, offset) = self.quake.step(self.environment.weather[12], frame_time.min(0.5));
                    let quake_id = mao_formats::sound::sound_id("SM_Sandy_Env_Quake");
                    match quake {
                        Some(volume) => crate::ambience::play(quake_id, volume),
                        None if self.quake_offset != [0.0; 3] => {
                            crate::audio::with(|m| m.stop_sample(quake_id));
                        }
                        None => {}
                    }
                    self.quake_offset = offset;
                    // (the winds' sounds, FUN_100bff68, at the weather's shares and the gust)
                    for (id, volume) in crate::ambience::winds(&self.environment.weather, self.wind.gust_length()) {
                        crate::ambience::play(id, volume);
                    }
                    self.wind_at = std::time::Instant::now();
                    crate::effects::set_wind(self.wind.now(), self.wind.smooth());
                    let ahead = self.own_at.elapsed().as_secs_f32().min(0.12);
                    let own_motion = turned_motion(self.own_velocity, self.follow_turn);
                    let own_feet = [self.own_base[0] + own_motion[0] * ahead, self.own_base[2] + own_motion[2] * ahead, self.own_base[1]];
                    let mut sparks = Vec::new();
                    let mut shells = Vec::new();
                    // (the lightning's flashes and bolts, with the environment's textures 0 and 7 as their sheets; the
                    // flashes turned down or steadied by the client's own settings, and with its own lightning their light
                    // on the world)
                    self.sky.dim = 1.0 - self.settings.lightning_flash.clamp(0.0, 1.0);
                    self.sky.steady = self.settings.soft_flashes;
                    self.sky.modern = self.settings.modern_lightning;
                    let terrain_ground = self.ground.clone();
                    // (strikes come due from `/fxscript strike` and the client's own second strikes: placed, thundering)
                    for (place, seed) in crate::fxtest::due() {
                        let o = self.own_base;
                        let at = match place {
                            crate::fxtest::Place::Ahead { ahead, right } => {
                                let (e, t) = (w.camera.eye(), w.camera.target);
                                let f = (t - e).truncate().normalize_or_zero();
                                [t.x + f.x * ahead + f.y * right, t.z + 30.0, t.y + f.y * ahead - f.x * right]
                            }
                            crate::fxtest::Place::At(p) => p,
                        };
                        crate::fxtest::thunder(((at[0] - o[0]).powi(2) + (at[2] - o[2]).powi(2)).sqrt());
                        self.sky.strike(at, seed, &|x, z| terrain_ground.as_ref().map(|(t, o)| t.height_at(x, z, t.height_scale) + o));
                    }
                    self.sky.step(frame_time.min(0.5), &|x, z| terrain_ground.as_ref().map(|(t, o)| t.height_at(x, z, t.height_scale) + o));
                    if !self.sky.is_empty() {
                        if !w.renderer.has_sprite(crate::lightning::LINE_SHEET) {
                            w.renderer.add_sprite(&w.gpu, crate::lightning::LINE_SHEET, &crate::lightning::line_texture());
                        }
                        for (id, name) in [(BOLT_SHEET, "newsun_frame01.png"), (CLOUD_SHEET, "dustcloud.png")] {
                            if !w.renderer.has_sprite(id) && self.tried_sprites.insert(id) {
                                if let Some(texture) = self.textures.sheet(name) {
                                    w.renderer.add_sprite(&w.gpu, id, &texture);
                                }
                            }
                        }
                        shells.extend(self.sky.shells(BOLT_SHEET, CLOUD_SHEET, w.camera.eye().to_array(), game_clip(self.settings.view_distance).1));
                        shells.extend(self.sky.splash_shells());
                    }
                    w.scene.flash = self.sky.flash().filter(|_| self.settings.modern_lightning).map(|(at, level)| strike_flash([at[0], at[2], at[1]], level, self.daylight, w.camera.eye()));
                    // (a character's posed mesh: the caster standing nearest a point, and the feet it stands on)
                    let follow = self.follow_shift;
                    let body_at = |point: [f32; 3]| {
                        self.casters
                            .iter()
                            .filter(|c| !c.surface.positions.is_empty())
                            .map(|c| ((c.translation[0] - point[0]).hypot(c.translation[1] - point[1]), c))
                            .filter(|(d, _)| *d < 2.0)
                            .min_by(|a, b| a.0.total_cmp(&b.0))
                            .map(|(_, c)| if c.own { c.shifted(follow) } else { c.clone() })
                    };
                    self.pulses.begin_frame();
                    let mut meshes = Vec::new();
                    let mut rocks = Vec::new();
                    let eye_now = {
                        let e = w.camera.eye();
                        [e.x, e.y, e.z]
                    };
                    let mut shaking = 0.0f32;
                    // (the highlight effects' tints on the bodies this frame: by character, the tint, whether it is the player's own
                    // and whether only its items are tinted)
                    let mut tints: std::collections::HashMap<u32, ([f32; 4], bool, bool)> = std::collections::HashMap::new();
                    let terrain = self.ground.clone();
                    let ground = |x: f32, y: f32| terrain.as_ref().map(|(t, o)| t.height_at(x, y, t.height_scale) + o);
                    // (the playfield the toggles test: its number and its record's first flag word, `RDBPlayfield_t` +0x1c
                    // and +0x50, read once per playfield)
                    let toggle_playfield = {
                        static READ: std::sync::Mutex<(u32, u32)> = std::sync::Mutex::new((u32::MAX, 0));
                        let mut read = READ.lock().unwrap_or_else(|e| e.into_inner());
                        if read.0 != self.hud.playfield {
                            let record = self.textures.db().get(mao_formats::resource::Id { kind: mao_formats::playfield::KIND, instance: self.hud.playfield }).ok().flatten();
                            *read = (self.hud.playfield, record.as_deref().and_then(mao_formats::playfield::flag_words).map_or(0, |w| w[0]));
                        }
                        *read
                    };
                    for (id, own, at, heading, body, auras) in &self.auras {
                        let feet = if *own && self.hud.position.is_some() { own_feet } else { *at };
                        let heading = if *own { self.heading + self.follow_turn } else { *heading };
                        // (moving forward: over a tenth of a second at least, faster than 0.5 a second along the facing, as
                        // FUN_10112580 asks the vehicle for a speed above 0 forwards)
                        let motion = {
                            let entry = self.motions.entry(*id).or_insert((feet, time, Default::default()));
                            let dt = time - entry.1;
                            if dt >= 0.1 {
                                let d = [feet[0] - entry.0[0], feet[1] - entry.0[1]];
                                let forward = d[0] * heading.sin() + d[1] * heading.cos();
                                let moving = d[0].hypot(d[1]) / dt > 0.5 && forward > 0.0;
                                if moving && !entry.2.moving {
                                    entry.2.started = Some(time);
                                }
                                entry.2.moving = moving;
                                (entry.0, entry.1) = (feet, time);
                            }
                            entry.2
                        };
                        // (the character's posed body, found once: its surface for the shells, its attractors for the meshes on them)
                        let mut posed: Option<Option<crate::blobshadow::Caster>> = None;
                        // (the running nano programs' visuals on the characters: the buffs, while `BuffsFX` is on)
                        let buffs = crate::prefs::effect_category_active(crate::prefs::BUFFS);
                        for (nano, aura) in auras.iter().filter(|_| buffs) {
                            let (period, life, plays) = crate::effects::pulse_timing(aura);
                            if let Some(age) = self.pulses.tick(*id, *nano, period, life, plays, time) {
                                // (its toggles started by the vehicle's motion, the times as the effect's)
                                let motion = crate::effects::Motion { moving: motion.moving, started: motion.started.map(|s| age - (time - s)) };
                                let resolved = crate::effects::resolve_toggles(aura, age, &motion, toggle_playfield);
                                let aura = &resolved;
                                let c = posed.get_or_insert_with(|| body_at(feet));
                                if let Some(c) = c {
                                    shells.extend(crate::effects::visual_shells(aura, &c.surface, c.translation, heading, age));
                                }
                                let attractors = c.as_ref().map_or(&[][..], |c| c.attractors.as_slice());
                                // (an Atrox's hoverbike circles are its own meshes: FUN_1010d457 with the breed 4)
                                let atrox = body.is_some_and(|b| b.0 == 4);
                                // (at the feet the dynel's frame carries the body's scale, which flag 0x200 grows a mesh by: FUN_1010ce9c's
                                // GetBodyScale)
                                let at_feet = crate::effects::Locator { scale: crate::effects::body_scale(attractors), ..crate::effects::Locator::feet(feet, heading) };
                                meshes.extend(crate::effects::visual_meshes(aura, at_feet, age, &|attach| crate::effects::Locator::attractor(attach, attractors)).into_iter().map(|(m, l, t)| (m, l, t, atrox)));
                                shells.extend(crate::effects::visual_ground_shells_on(aura, feet, age, &ground, crate::effects::torso_lengths(attractors)));
                                shaking = shaking.max(crate::effects::shake(aura, feet, age, eye_now));
                                rocks.extend(crate::effects::visual_rocks(aura, feet, age).into_iter().map(|(r, at, t)| (r, at, t, id ^ nano.rotate_left(16))));
                                // (the trails, each keeping its samples from frame to frame)
                                let forward = [heading.sin(), heading.cos(), 0.0];
                                for (k, (trail, place, t)) in crate::effects::visual_trails(aura, crate::effects::Locator::feet(feet, heading), age, &|attach| crate::effects::Locator::attractor(attach, attractors)).into_iter().enumerate() {
                                    let (state, ran) = self.trails.entry((*id, *nano, k)).or_default();
                                    state.step(&trail, &place, t, time, forward);
                                    *ran = true;
                                    shells.extend(state.shells(&trail));
                                }
                                // (made at their attach points where they are on the posed body)
                                let place = |attach: i32| c.as_ref().and_then(|c| crate::effects::body_place(attach, &c.attractors, c.translation));
                                sparks.extend(crate::effects::pulse_particles_on(aura, feet, heading, age, *body, &place));
                                // (a highlight tints the body itself: the last one running on it is the one seen, as the original's
                                // controls set the frame in turn; a sustained one is remembered for its fade-out)
                                for (k, (h, local)) in crate::effects::visual_highlights(aura, age).into_iter().enumerate() {
                                    if h.sustained() {
                                        self.highlight_runs.insert((*id, *nano, k), (h.clone(), local, time, *own));
                                        self.highlight_fades.remove(&(*id, *nano, k));
                                    }
                                    if let Some([a, r, g, b]) = h.at(local, None) {
                                        tints.insert(*id, ([r, g, b, a], *own, h.items_only()));
                                    }
                                }
                            }
                        }
                    }
                    self.pulses.end_frame();
                    // (a sustained highlight whose program has gone is told to stop: FUN_100e2d91 sets the duration to its age plus
                    // the fade, and the run then fades the body back over it)
                    let stale: Vec<_> = self.highlight_runs.iter().filter(|(_, r)| r.2 != time).map(|(k, r)| (*k, r.clone())).collect();
                    for (key, (h, age, _, own)) in stale {
                        self.highlight_runs.remove(&key);
                        self.highlight_fades.insert(key, (h, age, time, own));
                    }
                    self.highlight_fades.retain(|&(id, _, _), (h, stop_age, stopped_at, own)| match h.at(*stop_age + (time - *stopped_at), Some(*stop_age)) {
                        Some([a, r, g, b]) => {
                            tints.entry(id).or_insert(([r, g, b, a], *own, h.items_only()));
                            true
                        }
                        None => false,
                    });
                    // (mode 3 tints the worn items alone, which the parts do not tell apart: not drawn)
                    let mut overlay_tints: Vec<(std::ops::Range<usize>, [f32; 4])> = Vec::new();
                    let mut follow_tint = None;
                    for (id, (tint, own, items_only)) in &tints {
                        if *items_only {
                            continue;
                        }
                        if *own {
                            follow_tint = Some(*tint);
                        } else {
                            overlay_tints.extend(self.character_parts.iter().filter(|(c, _)| c == id).map(|(_, r)| (r.clone(), *tint)));
                        }
                    }
                    // (the own body's fade is its alpha, over whatever tint it is under)
                    let follow_tint = match follow_tint {
                        Some([r, g, b, a]) => Some([r, g, b, a * self.own_alpha]),
                        None if self.own_alpha < 1.0 => Some([0.0, 0.0, 0.0, self.own_alpha]),
                        None => None,
                    };
                    w.scene.set_tints(&w.gpu, &overlay_tints, follow_tint);
                    self.shake.0 = shaking;
                    // (a trail that did not run this frame has ended)
                    self.trails.retain(|_, (_, ran)| std::mem::take(ran));
                    // (a cast effect emits for a second and lives out its particles' lives)
                    self.bursts.retain(|(began, cast)| began.elapsed().as_secs_f32() < cast.length);
                    for (began, cast) in &self.bursts {
                        // (the hand parts at the caster's posed hands)
                        let c = body_at(cast.feet);
                        let place = |attach: i32| c.as_ref().and_then(|c| crate::effects::body_place(attach, &c.attractors, c.translation));
                        sparks.extend(crate::effects::cast_particles_on(cast, began.elapsed().as_secs_f32(), &place));
                    }
                    // (a lone flare lasts its duration, or a while for one that runs for ever)
                    self.flares.retain(|(began, _, f)| began.elapsed().as_secs_f32() < if f.duration >= 0.0 { f.duration } else { 30.0 });
                    for (began, at, f) in &self.flares {
                        sparks.extend(crate::effects::flare_particles(f, *at, began.elapsed().as_secs_f32(), f32::INFINITY, None));
                    }
                    // (a kind-1006 flare lives until its last burst has lived out, `flare1_end`)
                    self.flare1s.retain(|(began, _, f, _)| began.elapsed().as_secs_f32() < crate::effects::flare1_end(f));
                    for (began, at, f, salt) in &self.flare1s {
                        sparks.extend(crate::effects::flare1_particles(f, *at, began.elapsed().as_secs_f32(), *salt));
                    }
                    // (an effect at a place: its sparks, what it lays on the ground and its shake, while its object lives;
                    // an effect's own end is in its parts, which draw nothing past theirs)
                    for (key, (began, at, visual, turn)) in &self.placed {
                        let (age, eye) = (began.elapsed().as_secs_f32(), w.camera.eye());
                        sparks.extend(crate::effects::placed_particles(visual, *at, age, [eye.x, eye.y, eye.z]));
                        shells.extend(crate::effects::visual_ground_shells(visual, *at, age, &ground));
                        shells.extend(crate::effects::placed_shells(visual, *at, age, [eye.x, eye.y, eye.z], (w.camera.target - eye).to_array()));
                        // (a trail samples where its object is each frame, `GfxVisualTrail::Render` taking its place first)
                        let parts = crate::effects::visual_trail_parts(visual);
                        if !parts.is_empty() {
                            let rings = self.placed_trails.entry(*key).or_insert_with(|| parts.iter().map(|_| crate::effects::TrailRing::new(50)).collect());
                            for (trail, ring) in parts.iter().zip(rings.iter_mut()) {
                                ring.sample(*at, *turn, age);
                                shells.extend(crate::effects::trail_shells(trail, ring, *at, age, (w.camera.target - eye).to_array()));
                            }
                        }
                        shaking = shaking.max(crate::effects::shake(visual, *at, age, eye_now));
                    }
                    // (the waterfalls' feet: the fall effect at each, an environment effect, hidden past 80 units from the eye as
                    // its mode is)
                    // (the statels' own effects: environment effects; each place a little apart in time so that they do not
                    // flicker as one. The original sets no distance of its own for them; those past the view distance, where
                    // the fog has hidden everything, are not made)
                    if crate::prefs::effect_category_active(crate::prefs::ENVIRONMENT) {
                        let eye = w.camera.eye();
                        let reach = self.settings.view_distance;
                        for (began, visual, places) in &self.statel_effects {
                            let age = began.elapsed().as_secs_f32();
                            for (i, stand) in places.iter().enumerate() {
                                let at = stand.at;
                                if (at[0] - eye.x).powi(2) + (at[1] - eye.y).powi(2) + (at[2] - eye.z).powi(2) < reach * reach {
                                    sparks.extend(crate::effects::placed_particles_in(visual, at, stand.axes.as_ref(), age + (i % 16) as f32 * 0.37, [eye.x, eye.y, eye.z]));
                                    shells.extend(crate::effects::placed_shells(visual, at, age + (i % 16) as f32 * 0.37, [eye.x, eye.y, eye.z], (w.camera.target - eye).to_array()));
                                }
                            }
                        }
                    }
                    if let Some((began, feet, visual)) = &self.falls {
                        if crate::prefs::effect_category_active(crate::prefs::ENVIRONMENT) {
                            let eye = w.camera.eye();
                            let age = began.elapsed().as_secs_f32();
                            for at in feet {
                                sparks.extend(crate::effects::placed_particles(visual, *at, age, [eye.x, eye.y, eye.z]));
                            }
                        }
                    }
                    // (the wrecks: each made where its attach point is on the target's posed body as the hit lands, at the target's
                    // feet when the body is not drawn, on the ground under that with flag 0x100, its height over it; then it stands
                    // there for its time whatever becomes of the target, as its control goes on without the dynel. A tower does
                    // not move, so the place is taken once, where the original asks the locator each frame)
                    let now = std::time::Instant::now();
                    let (due, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.wrecks_due).into_iter().partition(|(at, _, _)| *at <= now);
                    self.wrecks_due = later;
                    for (began, feet, wreck) in due {
                        let Some(mesh) = wreck.as_mesh() else { continue };
                        let mut place = body_at(feet).and_then(|c| crate::effects::body_place(wreck.attach, &c.attractors, c.translation)).unwrap_or(feet);
                        if wreck.flags & 0x100 != 0 {
                            place[2] = ground(place[0], place[1]).unwrap_or(feet[2]);
                        }
                        place[2] += wreck.height;
                        self.wrecks.push((began, place, mesh));
                    }
                    self.wrecks.retain(|(began, _, m)| began.elapsed().as_secs_f32() < m.duration);
                    for (began, place, m) in &self.wrecks {
                        meshes.push((m.clone(), crate::effects::Locator::feet(*place, 0.0), began.elapsed().as_secs_f32(), false));
                    }
                    // (the tracers between two bodies: each end where its attach point is on the posed body now, as the hit
                    // location takes the two places once as it is made; with a body not drawn, or one with neither that point
                    // nor a head's, none is made)
                    for bolt in std::mem::take(&mut self.bolts) {
                        let end = |feet: [f32; 3], attach: i32| body_at(feet).and_then(|c| crate::effects::body_place(attach, &c.attractors, c.translation));
                        if let (Some(from), Some(to)) = (end(bolt.from, bolt.attach.0), end(bolt.to, bolt.attach.1)) {
                            self.shots.push((std::time::Instant::now(), crate::effects::Shot { from, to, tracer: Some(bolt.visual), hit: None }));
                        }
                    }
                    self.shots.retain(|(began, shot)| began.elapsed().as_secs_f32() < shot.lasts());
                    for (began, shot) in &self.shots {
                        // (the target's posed surface, for the hits thrown from it: the character nearest the shot's end)
                        let body = self
                            .casters
                            .iter()
                            .filter(|c| !c.points.is_empty() && c.points.len() == c.normals.len())
                            .map(|c| ((c.translation[0] - shot.to[0]).hypot(c.translation[1] - shot.to[1]), c))
                            .filter(|(d, _)| *d < 2.0)
                            .min_by(|a, b| a.0.total_cmp(&b.0))
                            .map(|(_, c)| crate::effects::Body { points: &c.points, normals: &c.normals });
                        // (the hit made at its attach point on the target's posed body)
                        let target = body_at(shot.to);
                        let place = |attach: i32| target.as_ref().and_then(|c| crate::effects::body_place(attach, &c.attractors, c.translation));
                        sparks.extend(shot.particles_on(began.elapsed().as_secs_f32(), body, &place));
                        // (its streaks, across the line as the last frame's eye sees it)
                        let eye = w.camera.eye();
                        shells.extend(shot.shells(began.elapsed().as_secs_f32(), [eye.x, eye.y, eye.z]));
                        // (a hit that is a shield: the shell over the target from the landing)
                        if let Some(hit) = &shot.hit {
                            let landed = began.elapsed().as_secs_f32() - if shot.from != shot.to { crate::effects::FLIGHT } else { 0.0 };
                            if landed >= 0.0 {
                                let c = &target;
                                if let Some(c) = &c {
                                    // (the target's facing is not known here: the shell's model frame unturned, as the hit's meshes)
                                    shells.extend(crate::effects::visual_shells(hit, &c.surface, c.translation, 0.0, landed));
                                }
                                let attractors = c.as_ref().map_or(&[][..], |c| c.attractors.as_slice());
                                meshes.extend(crate::effects::visual_meshes(hit, crate::effects::Locator::feet(shot.to, 0.0), landed, &|attach| crate::effects::Locator::attractor(attach, attractors)).into_iter().map(|(m, l, t)| (m, l, t, false)));
                                shells.extend(crate::effects::visual_ground_shells(hit, shot.to, landed, &ground));
                                shaking = shaking.max(crate::effects::shake(hit, shot.to, landed, eye_now));
                                rocks.extend(crate::effects::visual_rocks(hit, shot.to, landed).into_iter().map(|(r, at, t)| (r, at, t, shot.to[0].to_bits() ^ shot.to[1].to_bits().rotate_left(7))));
                            }
                        }
                    }
                    // (the effect meshes as shells: each loaded once by name, its textures made sheets once; seen from the last frame's eye)
                    let eye = {
                        let e = w.camera.eye();
                        [e.x, e.y, e.z]
                    };
                    for (m, at, t, atrox) in &meshes {
                        let Some(name) = m.mesh_file(*atrox) else { continue };
                        let textures = &self.textures;
                        let Some(model) = self.effect_meshes.entry(name).or_insert_with(|| textures.mesh_named(name)).as_ref() else { continue };
                        for part in &model.parts {
                            let Some(&key) = part.material.textures.first() else { continue };
                            if !self.mesh_sheets.contains_key(&key) {
                                let id = 0xa000 + self.mesh_sheets.len() as u16;
                                if let Some(texture) = self.textures.get(key.0, key.1) {
                                    w.renderer.add_sprite(&w.gpu, id, &texture);
                                }
                                self.mesh_sheets.insert(key, id);
                            }
                        }
                        let sheets = &self.mesh_sheets;
                        shells.extend(crate::effects::effect_mesh_shells(m, model, &|k, i| sheets.get(&(k, i)).copied().unwrap_or(mao_render::NO_SPRITE), at, Some(eye), *t));
                    }
                    // (the thrown rocks, their meshes loaded and their textures made sheets as the effect meshes')
                    // (the vulcan rocks' and the lightning's)
                    let mut thrown: Vec<crate::effects::Rock> = rocks.iter().flat_map(|(r, from, t, seed)| crate::effects::vulcan_rocks(r, *from, *t, *seed, &ground)).collect();
                    thrown.extend(self.sky.rocks());
                    {
                        for rock in thrown {
                            let textures = &self.textures;
                            let Some(model) = self.effect_meshes.entry(rock.mesh).or_insert_with(|| textures.mesh_named(rock.mesh)).as_ref() else { continue };
                            for part in &model.parts {
                                let Some(&key) = part.material.textures.first() else { continue };
                                if !self.mesh_sheets.contains_key(&key) {
                                    let id = 0xa000 + self.mesh_sheets.len() as u16;
                                    if let Some(texture) = self.textures.get(key.0, key.1) {
                                        w.renderer.add_sprite(&w.gpu, id, &texture);
                                    }
                                    self.mesh_sheets.insert(key, id);
                                }
                            }
                            let sheets = &self.mesh_sheets;
                            shells.extend(crate::effects::rock_shells(&rock, model, &|k, i| sheets.get(&(k, i)).copied().unwrap_or(mao_render::NO_SPRITE)));
                        }
                    }
                    // (the shells' sheets too)
                    let sheets: Vec<mao_render::Particle> = shells
                        .iter()
                        .map(|s: &mao_render::Shell| mao_render::Particle { sprite: s.sprite, ..mao_render::Particle::dot([0.0; 3], 0.0, [0.0; 4]) })
                        .collect();
                    load_sprites(&mut w.renderer, &w.gpu, &self.textures, &sheets, &mut self.tried_sprites);
                    load_sprites(&mut w.renderer, &w.gpu, &self.textures, &sparks, &mut self.tried_sprites);
                    // (the effect scripts' sky: its backdrops behind the world, its other visuals among the shells, its ground
                    // light the world's sun)
                    if let Some(frame) = &self.fxs_frame {
                        let e = w.camera.eye();
                        let t = w.camera.target;
                        let (eye, forward) = ([e.x, e.z, e.y], {
                            let f = (t - e).normalize_or_zero();
                            [f.x, f.z, f.y]
                        });
                        // (a screenshot asked for: what each of the sky's layers is, for its notes)
                        let mut labels = self.screenshot.then(Vec::new);
                        let mut caches = SkyCaches { meshes: &mut self.script_meshes, mesh_sheets: &mut self.mesh_sheets, named: &mut self.named_sheets, labels: labels.as_mut() };
                        let (backdrops, others) = sky_draws(frame, eye, forward, self.settings.view_distance as f32, sky_fog(&w.scene), &self.textures, &mut w.renderer, &w.gpu, &mut caches);
                        if let Some(labels) = labels {
                            self.sky_labels = labels;
                        }
                        w.scene.backdrops = backdrops;
                        shells.extend(others);
                        w.scene.sun = frame.lights.ground.map(|l| mao_render::glam::Vec3::new(-l.direction[0], -l.direction[2], -l.direction[1]));
                        w.scene.water_light = frame.lights.water.map(|l| mao_render::WaterLight { colour: l.colour, to_light: mao_render::glam::Vec3::new(-l.direction[0], -l.direction[2], -l.direction[1]), specular: frame.lights.specular });
                    }
                    // (the weather's rain or snow and its storms round the eye, outdoors: `Environment_t`'s frame. The
                    // storms' lines follow the `UseStormParticles` preference; the rain and the storms' tints follow none.)
                    // (under the "Modern" storms setting, the client's own storms in their place: `storms.rs`)
                    w.scene.storm = None;
                    if self.ground.is_some() && self.settings.modern_storms {
                        let (eye, forward) = (w.camera.eye(), (w.camera.target - w.camera.eye()).normalize_or_zero());
                        let wind = self.wind.now();
                        let ground = w.scene.player.map_or(eye.z - 1.7, |p| p.z);
                        let storm = self.storms.frame(&self.environment.weather, eye, forward, [wind[0], wind[1]], self.daylight, ground, crate::prefs::on("UseStormParticles"));
                        if !storm.shells.is_empty() && !w.renderer.has_sprite(crate::storms::STREAK_SHEET) {
                            for (id, texture) in crate::storms::sheets() {
                                w.renderer.add_sprite(&w.gpu, id, &texture);
                            }
                        }
                        w.scene.storm = storm.storm;
                        shells.extend(storm.shells);
                    } else if self.ground.is_some() {
                        let (eye, forward) = (w.camera.eye(), (w.camera.target - w.camera.eye()).normalize_or_zero());
                        let wind = self.wind.now();
                        let sheets = self.weather_fx.frame(&self.environment.weather, [eye.x, eye.z, eye.y], [forward.x, forward.z, forward.y], [wind[0], wind[2], wind[1]], self.daylight, crate::prefs::on("UseStormParticles"));
                        shells.extend(crate::precipitation::shell(sheets));
                    }
                    // (under the "Modern" wind setting, the plants sway in the wind outdoors: `sway.rs`)
                    w.scene.plant_wind = None;
                    if self.ground.is_some() && self.settings.modern_wind {
                        let weather = self.settings.modern_storms.then_some(&self.environment.weather);
                        w.scene.plant_wind = Some(self.sway.advance(&self.wind, weather, frame_time));
                    }
                    // (the client's own confetti parades: in the cities on their days, and for ten minutes in the cities of the
                    // side that took a tower base [`victory.rs`], outdoors and out of the water, or held by `/fxscript
                    // confetti`; `confetti.rs`)
                    {
                        let eye = w.camera.eye();
                        let wanted = crate::confetti::held() || (self.settings.modern_confetti && (self.confetti.calendar(self.hud.playfield) || crate::victory::celebrating(self.hud.playfield)));
                        let on = wanted && self.ground.is_some() && water_medium(eye).is_none();
                        if on || self.confetti.active() {
                            let forward = (w.camera.target - eye).normalize_or_zero();
                            let wind = self.wind.now();
                            let sun = w.scene.sun.unwrap_or_else(mao_render::sun);
                            let falling = self.confetti.frame(on, eye, forward, [wind[0], wind[1]], sun, self.daylight);
                            if !falling.is_empty() && !w.renderer.has_sprite(crate::confetti::PAPER_SHEET) {
                                for (id, texture) in crate::confetti::sheets() {
                                    w.renderer.add_sprite(&w.gpu, id, &texture);
                                }
                            }
                            shells.extend(falling);
                        }
                    }
                    // (the client's own ambient particles: fireflies, pollen and leaves among the plants outdoors, dust
                    // indoors; `motes.rs`)
                    {
                        let eye = w.camera.eye();
                        let key = (self.hud.playfield, w.scene.part_count());
                        if self.settings.modern_ambient && self.motes.wants_plants(key) {
                            self.motes.set_plants(key, w.scene.plants());
                        }
                        if self.settings.modern_ambient || self.motes.active() {
                            let wind = self.wind.now();
                            let input = crate::motes::Input {
                                outdoors: self.ground.is_some() && water_medium(eye).is_none(),
                                eye,
                                forward: (w.camera.target - eye).normalize_or_zero(),
                                ground: w.scene.player.map_or(eye.z - 1.7, |p| p.z),
                                wind: [wind[0], wind[1]],
                                sun: w.scene.sun.unwrap_or_else(mao_render::sun),
                                light: self.daylight,
                                weather: self.environment.weather,
                            };
                            let motes = self.motes.frame(self.settings.modern_ambient && water_medium(eye).is_none(), &input);
                            if !motes.is_empty() && !w.renderer.has_sprite(crate::motes::GLOW_SHEET) {
                                for (id, texture) in crate::motes::sheets() {
                                    w.renderer.add_sprite(&w.gpu, id, &texture);
                                }
                            }
                            shells.extend(motes);
                        }
                    }
                    // (the client's own breath in the cold: puffs of vapour from the characters' mouths among snow and ice
                    // or in falling snow, outdoors and out of the water; `breath.rs`)
                    {
                        let eye = w.camera.eye();
                        let on = self.settings.modern_breath && self.ground.is_some() && water_medium(eye).is_none();
                        if on || self.breath.active() {
                            let snow = crate::storms::Weather::of(&self.environment.weather).snow;
                            let cold = crate::breath::coldness(&crate::breath::cold_spots(), eye, snow);
                            let follow = self.follow_shift;
                            // (each body's head: its attractor, the server's frame, moved on with the own character as its parts are)
                            let heads: Vec<crate::breath::Head> = self
                                .casters
                                .iter()
                                .filter_map(|c| {
                                    let m = c.attractors.iter().find(|(n, _)| n == "Attractor01_head")?.1;
                                    let by = if c.own { follow } else { [0.0; 3] };
                                    let head = mao_render::glam::Vec3::new(m[12] + by[0], m[14] + by[1], m[13] + by[2]);
                                    Some(crate::breath::Head::of(if c.own { u32::MAX } else { c.id }, head, &c.body.place, 0.0))
                                })
                                .collect();
                            let wind = self.wind.now();
                            let input = crate::breath::Input { on, eye, heads: &heads, cold, wind: [wind[0], wind[1]], light: self.daylight };
                            self.breath.step(frame_time.min(0.5), &input);
                            self.breath.particles(self.daylight, &mut sparks);
                        }
                    }
                    // (the client's own footprints and splashes: prints where the characters walk on the open ground, rings
                    // and drops where they wade, outdoors with the eye out of the water; `footprints.rs`)
                    {
                        let eye = w.camera.eye();
                        let on = self.settings.modern_footprints && self.ground.is_some() && water_medium(eye).is_none();
                        if on || self.footprints.active() {
                            let follow = self.follow_shift;
                            let feet: Vec<crate::footprints::Foot> = self
                                .casters
                                .iter()
                                .map(|c| {
                                    let by = if c.own { follow } else { [0.0; 3] };
                                    let at = [c.translation[0] + by[0], c.translation[1] + by[1], c.translation[2] + by[2]];
                                    crate::footprints::Foot { who: if c.own { u32::MAX } else { c.id }, at, height: c.size.top }
                                })
                                .collect();
                            let height = self.ground.as_ref().map(|(t, o)| (t.clone(), *o));
                            let ground = |x: f32, y: f32| height.as_ref().map(|(t, o)| t.height_at(x, y, t.height_scale) + o);
                            let water = |p: [f32; 3]| crate::footprints::water_at(p);
                            let weather = crate::storms::Weather::of(&self.environment.weather);
                            let spots = crate::footprints::snow_spots();
                            let input = crate::footprints::Input {
                                on,
                                eye,
                                forward: (w.camera.target - eye).normalize_or_zero(),
                                light: self.daylight,
                                wet: weather.rain.max(weather.snow),
                                ground: &ground,
                                water: &water,
                                snow: &spots,
                            };
                            self.footprints.step(&feet, &input, frame_time.min(0.5));
                            let marks = self.footprints.shells(&input);
                            if !marks.is_empty() && !w.renderer.has_sprite(crate::footprints::PRINT_SHEET) {
                                for (id, texture) in crate::footprints::sheets() {
                                    w.renderer.add_sprite(&w.gpu, id, &texture);
                                }
                            }
                            shells.extend(marks);
                        }
                    }
                    // (the client's own underwater look: silt round the eye under a water surface, and the breath bubbles
                    // from the character's head while it is under one: `underwater.rs`)
                    if w.renderer.modern_underwater {
                        let head = w.scene.player.map(|p| p + mao_render::glam::Vec3::Z * 1.65);
                        let breathing = head.and_then(|h| water_medium(h).map(|m| (h, m.surface)));
                        self.underwater.step(frame_time.min(0.5), breathing);
                        let eye = w.camera.eye();
                        let medium = water_medium(eye);
                        if medium.is_some() || self.underwater.has_bubbles() {
                            if !w.renderer.has_sprite(crate::underwater::BUBBLE_SHEET) {
                                w.renderer.add_sprite(&w.gpu, crate::underwater::BUBBLE_SHEET, &crate::underwater::bubble_texture());
                            }
                        }
                        if let Some(m) = medium {
                            self.underwater.silt(eye, m.surface, self.daylight, &mut sparks);
                        }
                        self.underwater.particles(eye, self.daylight, &mut sparks);
                    }
                    w.scene.particles = sparks;
                    w.scene.shells = shells;
                    // (an interior's rooms the character cannot see into are not drawn: `n3RoomMonitor_t`)
                    w.scene.hidden.clear();
                    if let Some(interior) = &self.interior
                        && self.rooms_shown.len() == interior.parts.len()
                    {
                        for (range, _) in interior.parts.iter().zip(&self.rooms_shown).filter(|(_, shown)| !**shown) {
                            w.scene.hidden.extend(range.clone());
                        }
                    }
                }
                prof_t = crate::prof::lap("update", prof_t);
                // (the wait for the monitor's refresh, when the options window changed it: the surface is set up anew
                // between two frames, before this one's picture is taken from it)
                if self.applied_vsync != self.settings.vsync {
                    self.applied_vsync = self.settings.vsync;
                    w.config.present_mode = present_mode(&w.surface, &w.gpu, self.settings.vsync);
                    w.surface.configure(&w.gpu.device, &w.config);
                    eprintln!("present mode: {:?}", w.config.present_mode);
                }
                // (a zoning under way: no frame, the last picture stays, as the original's 3D view is off between
                // `TeleportStartedMessage` and the new playfield: `loading::frozen`)
                if crate::loading::frozen() {
                    flush_uploads(&w.gpu);
                    return;
                }
                let frame = match w.surface.get_current_texture() {
                    wgpu::CurrentSurfaceTexture::Success(frame) | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
                    // (macOS: a window not on the screen is given no picture to draw into, so the window that waits hidden
                    // for its first frame would wait for ever, drawing nothing and setting the surface up anew at every
                    // turn, which cost graphics memory by the gigabyte. It is shown, and its next frame is drawn. A window
                    // that is truly out of sight, minimized or on another desktop, is left alone and asked again shortly.)
                    wgpu::CurrentSurfaceTexture::Occluded | wgpu::CurrentSurfaceTexture::Timeout => {
                        flush_uploads(&w.gpu);
                        if w.window.is_visible() == Some(false) {
                            w.window.set_visible(true);
                        } else {
                            std::thread::sleep(std::time::Duration::from_millis(5));
                        }
                        return;
                    }
                    _ => {
                        flush_uploads(&w.gpu);
                        w.surface.configure(&w.gpu.device, &w.config);
                        return;
                    }
                };
                let window_view = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());
                prof_t = crate::prof::lap("acquire", prof_t);
                let size = (w.config.width, w.config.height);
                // (the colour filter for players who do not tell some colours apart, the client's own: with it on the
                // frame, world and interface, is drawn into the filter's picture and that goes to the window through the
                // filter's matrix at the end; off, the frame goes to the window as before and the pass is let go)
                let filter_matrix = (self.settings.colour_filter != mao_render::colourfilter::ColourVision::Usual && self.settings.colour_strength > 0.0)
                    .then(|| mao_render::colourfilter::matrix(self.settings.colour_filter, self.settings.colour_strength));
                let view = match filter_matrix {
                    Some(_) => w.filter.get_or_insert_with(|| mao_render::colourfilter::ColourFilter::new(&w.gpu, w.config.format)).target(&w.gpu, size),
                    None => {
                        w.filter = None;
                        window_view.clone()
                    }
                };
                if self.live.is_some() {
                    w.scene.fog = fog_for(self.settings.view_distance);
                    w.scene.clip = Some(game_clip(self.settings.view_distance));
                    // (an interior has no ground: it is seen against the dark, not the daylight sky)
                    let interior = self.ground.is_none() && self.behind_set;
                    w.scene.sky = if interior { mao_render::DARK_SKY } else { mao_render::DAY_SKY };
                    // The day's light and the area's environment (`Environment_t`'s per-frame work, see `mao_formats::areas`): an
                    // interior is lit as it is; outside, the area's ambient is kept against the sky light and its fog, when it has
                    // one, is lit by the fog light (`AddFogLightIntensity`: the day's intensity, at least a half).
                    // (the effect scripts' lighting and, outdoors, their haze: the atmosphere's fog colour; an interior has no
                    // directional light at all, `indoor_lighting`)
                    w.scene.lighting = if interior { Some(indoor_lighting(self.fxs_frame.as_ref())) } else { self.fxs_frame.as_ref().and_then(|f| f.lights.ground.map(|g| (f.lights.ambient, g.colour))) };
                    let script_fog = self.fxs_frame.as_ref().and_then(|f| f.fog).filter(|_| !interior);
                    if let Some((colour, _)) = script_fog {
                        w.scene.sky.0 = colour;
                    }
                    let e = self.environment;
                    // (the clouds' `1 − [2] / 2.333`, `environment::Environment::sky`, reaches only the effect scripts'
                    // `CloudTranspariency`: the light and the sky are not dimmed by it)
                    w.scene.daylight = if interior { 1.0 } else { self.daylight };
                    // (a playfield of rooms takes no sun shadows: its light is its rooms' own)
                    w.scene.interior = interior || self.interior.is_some();
                    // (the playfield's lamps, given again to a scene uploaded anew)
                    if w.scene.lights.len() != self.lamps.len() {
                        w.scene.lights = self.lamps.clone();
                    }
                    w.scene.ambient = e.ambient;
                    // (the atmosphere's `AddFog` is gathered with the area's into the one `VisualFog_t` fog, lit by the
                    // same fog light: the original hazes every outdoor playfield whose scripts add one, the Shadowlands at
                    // 0.1, Rubi-Ka at 0.025)
                    self.area_fog_base = if interior { None } else { script_fog.map_or(e.fog, |(colour, weight)| crate::environment::add_fog(e.fog, colour, weight, e.fog_light).or(e.fog)) };
                    w.scene.area_fog = fog_mode(self.area_fog_base, crate::prefs::get("FogMode"));
                    if self.keys.char_distance != self.settings.char_distance || self.keys.auto_loot != self.settings.auto_loot {
                        self.keys.char_distance = self.settings.char_distance;
                        self.keys.auto_loot = self.settings.auto_loot;
                        if let Some(live) = &self.live {
                            let _ = live.input.send(self.keys);
                        }
                    }
                }
                w.renderer.render_scale = self.settings.render_scale;
                w.renderer.sharpness = self.settings.sharpness;
                w.renderer.antialiasing = self.settings.antialiasing;
                w.renderer.modern_water = self.settings.modern_water;
                w.renderer.modern_vapour = self.settings.modern_smoke;
                w.renderer.modern_lighting = self.settings.modern_lighting;
                w.renderer.modern_underwater = self.settings.modern_underwater;
                w.renderer.modern_bloom = self.settings.modern_bloom;
                w.renderer.modern_effect_lights = self.settings.modern_effect_lights;
                w.renderer.modern_ao = self.settings.modern_ao;
                w.renderer.modern_liquids = self.settings.modern_liquids;
                w.renderer.modern_fog = self.settings.modern_fog;
                // (the options window's other choices, each as it changes: the shadow map made anew at its size, the
                // textures uploaded from now on in blocks or plain, the wait for the monitor's refresh)
                if self.applied_shadows != self.settings.shadows {
                    self.applied_shadows = self.settings.shadows;
                    w.renderer.set_shadows(&w.gpu, self.settings.shadows);
                }
                w.renderer.compress_textures = self.settings.texture_compression;
                // The camera stays above the ground (else the ground's back is culled and the sky shows through it).
                let mut camera = w.camera;
                // (a ground shake moves the eye by a random vector of its size each frame: `n3Camera_t` +0x1d4)
                // (the environment's quake shakes it too: Y up made Z up)
                camera.target += mao_render::glam::Vec3::new(self.quake_offset[0], self.quake_offset[2], self.quake_offset[1]);
                if self.shake.0 > 0.0 {
                    self.shake.1 = self.shake.1.wrapping_add(1);
                    let r = |salt: u32| {
                        let mut x = self.shake.1.wrapping_mul(0x9e37_79b1) ^ salt.wrapping_mul(0x85eb_ca6b);
                        x ^= x >> 15;
                        x = x.wrapping_mul(0x2c1b_3c6d);
                        x ^= x >> 12;
                        (x & 0xffff) as f32 / 65535.0 * 2.0 - 1.0
                    };
                    camera.target += mao_render::glam::Vec3::new(r(1), r(2), r(3)) * self.shake.0;
                }
                // (not where the camera's vehicle has settled against the playfield's surfaces and tile-map ground, as the
                // original's does, `Vehicle_t::EnsureSurfaceAlignment`: only where it had none to settle against)
                let settled = self.hud.position.is_some() && self.zones.is_some();
                if let Some((terrain, offset)) = self.ground.as_ref().filter(|_| !settled) {
                    for _ in 0..24 {
                        let eye = camera.eye();
                        if eye.z >= terrain.height_at(eye.x, eye.y, terrain.height_scale) + offset + 0.6 || camera.distance < 0.8 {
                            break;
                        }
                        camera.distance *= 0.88;
                    }
                }
                // The characters' blob shadows (the original's only cast shadows), laid on the ground under each.
                {
                    let eye = camera.eye();
                    let light = -mao_render::sun();
                    let interior = self.ground.is_none();
                    let height = self.ground.as_ref().map(|(t, o)| (t.clone(), *o));
                    let height_at = |x: f32, y: f32| height.as_ref().map_or(0.0, |(t, o)| t.height_at(x, y, t.height_scale) + o);
                    let mut blobs = Vec::new();
                    // (the ground shadows while `Shadows` is on: the option panel's Effects page)
                    for caster in self.casters.iter().filter(|_| crate::prefs::on("Shadows")) {
                        let shifted;
                        let caster = if caster.own {
                            shifted = caster.shifted(self.follow_shift);
                            &shifted
                        } else {
                            caster
                        };
                        let feet = caster.translation;
                        let (ground, alpha) = if interior {
                            (crate::blobshadow::Ground { point: feet, normal: [0.0, 0.0, 1.0], height: None }, crate::blobshadow::ALPHA_DUNGEON)
                        } else {
                            let h = height_at(feet[0], feet[1]);
                            if (feet[2] - h).abs() > 0.2 {
                                // standing on something other than the ground: the plane at the feet, nothing laid on the heightmap
                                (crate::blobshadow::Ground { point: feet, normal: [0.0, 0.0, 1.0], height: None }, crate::blobshadow::ALPHA_OUTDOORS)
                            } else {
                                let (dx, dy) = ((height_at(feet[0] + 0.5, feet[1]) - height_at(feet[0] - 0.5, feet[1])) / 1.0, (height_at(feet[0], feet[1] + 0.5) - height_at(feet[0], feet[1] - 0.5)) / 1.0);
                                let len = (dx * dx + dy * dy + 1.0).sqrt();
                                (crate::blobshadow::Ground { point: [feet[0], feet[1], h], normal: [-dx / len, -dy / len, 1.0 / len], height: Some(&height_at) }, crate::blobshadow::ALPHA_OUTDOORS)
                            }
                        };
                        let light = if interior { [0.0, 0.0, -1.0] } else { [light.x, light.y, light.z] };
                        for (p, c) in crate::blobshadow::blob(caster, light, [eye.x, eye.y, eye.z], &ground, alpha) {
                            blobs.push(mao_render::BlobVertex { position: p, colour: c });
                        }
                    }
                    w.scene.blobs = blobs;
                }
                // The camera under a liquid (Gamecode's FUN_100b77cb each frame of the playfield's state: the liquid's surface at the
                // eye, a tenth lower, above it): the liquid is drawn 0.2 higher (`VisualLiquid_t`'s frame) and the view is fogged in
                // the liquid's colour (`VisualFog_t::AddFog`, gathered after the environment's fogs).
                let under = under_water(camera.eye());
                w.scene.under_water = under.is_some();
                // (the client's own underwater look, where it is on, takes the place of that fog: `mao_render` drops it)
                w.scene.water_medium = water_medium(camera.eye());
                if let Some((colour, weight)) = under.and_then(under_water_fog) {
                    w.scene.area_fog = fog_mode(crate::environment::add_fog(self.area_fog_base, colour, weight, self.environment.fog_light), crate::prefs::get("FogMode"));
                }
                if std::mem::take(&mut self.screenshot) {
                    // (the window as it shows, with its open windows and the web page: `screenshot.rs`; else the scene and
                    // the HUD rendered offscreen)
                    #[cfg(windows)]
                    let shown = crate::screenshot::capture(&w.window);
                    #[cfg(not(windows))]
                    let shown = None;
                    // (the interface hidden by its key: the offscreen shot is the world alone, as the window shows it)
                    let hidden = w.ui.as_ref().is_some_and(|ui| ui.is_hidden());
                    let (width, height, pixels) = shown.unwrap_or_else(|| {
                        let (width, height) = size;
                        let (aspect, radius, shot_camera) = (width as f32 / height.max(1) as f32, w.scene.radius, camera);
                        let format = w.config.format;
                        let pixels = w.renderer.render_to_image_with(&w.gpu, &w.scene, &camera, width, height, &mut |image| {
                            let project = |p: mao_render::glam::Vec3| shot_camera.project(p, aspect, radius);
                            if hidden {
                                return;
                            }
                            let mut settings = Settings::load();
                            crate::ui::paint_headless(&w.gpu, image, format, (width, height), &mut settings, &self.hud, &project, false);
                        });
                        (width, height, pixels)
                    });
                    let name = crate::screenshot::local_stamp().unwrap_or_else(|| {
                        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
                        let (day, time) = crate::chatlog::stamp(now);
                        format!("{}-{}", day.trim_end_matches(".txt"), time.replace(':', ""))
                    });
                    let dir = Settings::local_file("screenshots");
                    let path = dir.join(format!("{name}.png"));
                    let saved = std::fs::create_dir_all(&dir).is_ok() && image::save_buffer(&path, &pixels, width, height, image::ColorType::Rgba8).is_ok();
                    // (the picture's notes, `shotnotes`: where it was taken and what the server said of the characters' looks)
                    if saved && self.live.is_some() {
                        let eye = camera.eye();
                        let mut heading = vec![
                            format!("screenshot {name}"),
                            format!("place {:?}, the character at {:?} (x, height, z)", self.hud.location, self.hud.position),
                            format!("camera eye ({:.1}, {:.1}, {:.1}) (x, z, height)", eye.x, eye.y, eye.z),
                            format!("target {:?}", self.hud.target),
                        ];
                        // (and what the frame draws round the eye that is no part of the playfield: `drawn_notes`)
                        heading.push(String::new());
                        heading.push(format!("view distance {}, fog {:?} (the sky's {:?}), area fog {:?}, planes {:?}, under a liquid {}", self.settings.view_distance, w.scene.fog, sky_fog(&w.scene), w.scene.area_fog, w.scene.clip, w.scene.under_water));
                        heading.extend(drawn_notes(&w.scene.backdrops, &self.sky_labels, &w.scene.shells, &w.scene.particles, &|s| w.renderer.has_sprite(s), [eye.x, eye.y, eye.z]));
                        let _ = std::fs::write(dir.join(format!("{name}.txt")), crate::shotnotes::text(&heading, self.hud.target.as_deref()));
                    }
                    // (nothing is said: `FlowControlModule_t::SlotScreenshot`, 0x1002848e, only asks for the picture; a
                    // failure goes to the log)
                    if !saved {
                        eprintln!("the screenshot could not be saved to {}", path.display());
                    }
                }
                prof_t = crate::prof::lap("scene", prof_t);
                w.renderer.draw(&w.gpu, &w.scene, &camera, &view, size);
                prof_t = crate::prof::lap("draw", prof_t);
                let stats = w.renderer.stats;
                for (name, took) in stats.times {
                    if !name.is_empty() {
                        crate::prof::add(name, took);
                    }
                }
                self.hud.draw_info = format!("{} of {} parts in {} draws, {} in shadow", stats.drawn, stats.parts, stats.calls, stats.shadow_drawn);
                if self.settings.perf_overlay {
                    let g = &mut self.hud.gpu;
                    if g.adapter.is_empty() {
                        let info = w.gpu.adapter.get_info();
                        g.adapter = format!("{}, {:?}", info.name, info.backend);
                    }
                    g.gpu_ms = w.renderer.gpu_ms;
                    // (the memory report walks every allocation: once in a while is enough)
                    if self.perf_memory_at.elapsed() > std::time::Duration::from_secs(2) {
                        self.perf_memory_at = std::time::Instant::now();
                        g.gpu_memory = Renderer::gpu_memory(&w.gpu);
                    }
                    g.drawn = (stats.drawn, stats.parts, stats.shadow_drawn, stats.calls);
                    let scale = w.renderer.render_scale.clamp(0.4, 1.0);
                    g.window_size = size;
                    g.render_size = if scale < 0.999 { ((size.0 as f32 * scale).round() as u32, (size.1 as f32 * scale).round() as u32) } else { size };
                    g.antialiasing = w.renderer.antialiasing.name();
                }
                if let Some(ui) = w.ui.as_mut() {
                    let (camera, radius) = (w.camera, w.scene.radius);
                    let aspect = size.0 as f32 / size.1.max(1) as f32;
                    let project = |p: mao_render::glam::Vec3| camera.project(p, aspect, radius);
                    self.hud.camera_yaw = w.camera.yaw;
                    // (a name behind a wall is hidden, as the original's tag sprite in the world is: only the tags that
                    // would be drawn are looked at, and each of those every few frames, `nametag::update_sight`)
                    if let Some(z) = self.zones.as_ref() {
                        let e = w.camera.eye();
                        let eye = [e.x, e.z, e.y];
                        self.sight_frame = self.sight_frame.wrapping_add(1);
                        let tall = size.1 as f32;
                        let in_view = |t: &crate::nametag::Tag| {
                            let centre = mao_render::glam::Vec3::from(t.at);
                            match (project(centre), project(centre - mao_render::glam::Vec3::new(0.0, 0.0, 0.3))) {
                                // (on the screen, with a margin for the tag's width, and at least half a pixel tall:
                                // `nametag::draw` leaves out what is under a point tall)
                                (Some(c), Some(low)) => (-0.2..=1.2).contains(&c[0]) && (-0.2..=1.2).contains(&c[1]) && ((low[1] - c[1]) * tall).abs() >= 0.5,
                                _ => false,
                            }
                        };
                        crate::nametag::update_sight(&mut self.hud.nameplates, &mut self.sight_kept, self.sight_frame, &in_view, &mut |t| z.line(eye, [t.at[0], t.at[2], t.at[1]]).is_some());
                    }
                    // (the Action window's pictures, however it was opened: its key, `/open`, the control center, or kept open)
                    if ui.actions.open {
                        ui.actions.load_icons(&self.textures);
                    }
                    prof_t = crate::prof::lap("ui-sight", prof_t);
                    let (frame, mut requests) = ui.run(&w.window, &mut self.settings, &self.hud, &project);
                    prof_t = crate::prof::lap("ui", prof_t);
                    // (the web page follows its window: opened when it opens, moved with it, gone when it closes)
                    #[cfg(any(windows, target_os = "macos"))]
                    match ui.browser_bounds() {
                        Some(bounds) => {
                            // (a page for another request replaces it, the old one let go only once the new one is up so that
                            // WebView2's browser, and the site's session, stay)
                            let mut retired = None;
                            if ui.browser.fresh {
                                ui.browser.fresh = false;
                                match w.page.as_mut() {
                                    Some(page) if ui.browser.request.as_ref() == Some(&page.request) => page.reopen(),
                                    _ => {
                                        retired = w.page.take();
                                        if retired.as_ref().is_some_and(|p| p.claims_on_close()) {
                                            crate::net::request_claims(false);
                                        }
                                    }
                                }
                            }
                            if w.page.is_none() {
                                if let Some(request) = ui.browser.request.clone() {
                                    let data = crate::settings::Settings::local_path().parent().map_or_else(|| std::path::PathBuf::from("Browser"), |d| d.join("Browser"));
                                    match crate::browser::Page::open(&w.window, &request, bounds, data, ui.browser.event_sink()) {
                                        Ok(page) => w.page = Some(page),
                                        Err(e) => {
                                            ui.browser.open = false;
                                            eprintln!("the web page could not be opened: {e}");
                                        }
                                    }
                                }
                            }
                            if let Some(page) = w.page.as_mut() {
                                // (the interface hidden by its key: the page, a window of its own, goes with it)
                                if ui.is_hidden() {
                                    page.hide();
                                } else {
                                    page.place(bounds);
                                }
                                for what in std::mem::take(&mut ui.browser.navigate) {
                                    page.navigate(what);
                                }
                                ui.browser.status = page.url();
                            }
                            drop(retired);
                        }
                        None => {
                            if let Some(page) = w.page.as_mut() {
                                // (the daily rewards' window gone: the server is asked to hand over what was claimed)
                                if page.claims_on_close() {
                                    crate::net::request_claims(false);
                                }
                                page.hide();
                            }
                        }
                    }
                    for event in ui.browser.take_events() {
                        match event {
                            // (SlotOpenMarketSendWindow: only with the Alien Invasion expansion, stat 389's bit 8)
                            crate::browser::Event::OpenMarketSendWindow => {
                                if self.hud.stats.get(&389).copied().unwrap_or(0) & 8 != 0 {
                                    ui.market_send.show_window();
                                } else {
                                    self.hud.say(crate::feedback::plain("Feedback_YouMustHaveAlienInvasion"));
                                }
                            }
                        }
                    }
                    // (over the world the pointer shows what is under it, `InputConfig_t::CheckObjectUnderMouse`: the thing
                    // GetObjectUnderColLine gives, as a right click would take it)
                    let world_look = self.live.is_some().then(|| {
                        let under = crate::picking::under_line(&self.pointer.line, self.hud.selected);
                        let class = under.and_then(|(kind, id)| self.hud.pickables.iter().find(|p| p.kind == kind && p.id == id)).map_or(crate::picking::Class::Nothing, |p| p.class);
                        let look = crate::pointer::world(class, self.modifiers.control_key(), self.modifiers.shift_key(), crate::prefs::on("DoubleclickAction"));
                        crate::pointer::with_mode(look, crate::prefs::get("MouseCursorMode").map_or(2, |v| v as i64))
                    });
                    ui.pointer(event_loop, &w.window, frame.cursor, world_look);
                    for out in requests.chat.drain(..) {
                        match out {
                            // (this one is for the client itself)
                            crate::chatwindow::Out::Camp => self.keys.camp = self.keys.camp.wrapping_add(1),
                            crate::chatwindow::Out::Pet(line) => crate::net::pet_line(line),
                            crate::chatwindow::Out::Tower(rest) => crate::net::tower_line(rest),
                            crate::chatwindow::Out::Duel(what) => {
                                self.keys.duel = (self.keys.duel.0.wrapping_add(1), what);
                                // (an answer, typed or pressed, takes the challenge's box down)
                                if what != 0 {
                                    self.hud.duel = (self.hud.duel.0.wrapping_add(1), None);
                                }
                            }
                            crate::chatwindow::Out::PetDuel(what) => self.keys.pet_duel = (self.keys.pet_duel.0.wrapping_add(1), what),
                            crate::chatwindow::Out::Server(text) => crate::net::server_command(text),
                            crate::chatwindow::Out::TextCommand { action, value } => crate::net::text_command(action, value),
                            crate::chatwindow::Out::OrgCommand { command, targeted, text } => crate::net::org_command(command, targeted, text),
                            crate::chatwindow::Out::RaidCommand { command, ids } => crate::net::raid_command(command, ids),
                            crate::chatwindow::Out::RolePlay => crate::net::role_play(),
                            // (the client's own test words, `crate::fxtest`, or a script of the game's)
                            crate::chatwindow::Out::FxScript(line) => match crate::fxtest::parse(&line) {
                                Some(crate::fxtest::Test::Strike { metres, count }) => {
                                    let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.subsec_nanos());
                                    for k in 0..count {
                                        let right = (crate::lightning::unit(seed, k * 2) - 0.5) * metres * if count > 1 { 0.6 } else { 0.0 };
                                        crate::fxtest::queue(k as f32 * 1.3, crate::fxtest::Place::Ahead { ahead: metres, right }, seed.wrapping_add(k.wrapping_mul(0x9e37_79b1)));
                                    }
                                }
                                Some(crate::fxtest::Test::Weather(v)) => crate::precipitation::hold(v),
                                Some(crate::fxtest::Test::Confetti(on)) => crate::confetti::hold(on),
                                Some(crate::fxtest::Test::Victory(side)) => crate::victory::hold(side),
                                Some(crate::fxtest::Test::List) => {}
                                None => crate::net::fxs_command(line),
                            },
                            crate::chatwindow::Out::Perf => {
                                self.settings.perf_overlay = !self.settings.perf_overlay;
                                self.settings.save();
                            }
                            crate::chatwindow::Out::Quit => event_loop.exit(),
                            crate::chatwindow::Out::ToggleWindow { name } => {
                                // (FUN_100b7da5: a name it does not know does nothing)
                                let open = !ui.window_open(name.trim().to_lowercase().as_str());
                                ui.set_window(&name, open);
                            }
                            crate::chatwindow::Out::Assist { name } => crate::net::assist(name),
                            crate::chatwindow::Out::Window { name, open } => {
                                ui.set_window(&name, open);
                            }
                            crate::chatwindow::Out::Waypoint { x, z } => {
                                self.keys.goto = (self.keys.goto.0.wrapping_add(1), [x, z]);
                                if let Some(live) = &self.live {
                                    let _ = live.input.send(self.keys);
                                }
                            }
                            crate::chatwindow::Out::SelectSelf => self.keys.select_self = self.keys.select_self.wrapping_add(1),
                            // (a yes/no value of the original's own, as `ShowFightTargetNCU`: set where the control center
                            // keeps them)
                            crate::chatwindow::Out::SetOption { name, value } if ui.control_center.as_ref().is_some_and(|cc| matches!(cc.store.get(&name), Some(crate::gui::variant::Variant::Bool(_)))) => {
                                let on = matches!(value.to_lowercase().as_str(), "on" | "true" | "1" | "yes");
                                if let Some(cc) = ui.control_center.as_mut() {
                                    cc.store.set_user(&name, crate::gui::variant::Variant::Bool(on));
                                }
                                ui.chat.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, format!("{name} {}", if on { "on" } else { "off" })));
                            }
                            crate::chatwindow::Out::SetOption { name, value } => {
                                let line = self.settings.set_option(&name, &value);
                                // (a camera chosen so takes over at once)
                                let mode = camera_mode(&self.settings.camera_mode);
                                if self.steering.mode != mode && self.steering.mode != crate::camera::Mode::First {
                                    self.steering.set_mode(mode);
                                }
                                ui.chat.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, line));
                                self.settings.save();
                            }
                            // (`/dvalue`, FUN_100b7716: a value of the original's shown, or set to what the text works out
                            // to as an expression, held to the value's range; one that is not there is made)
                            crate::chatwindow::Out::DValue { name, value } => {
                                let escape = |t: &str| t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
                                let shown = |v: &crate::gui::variant::Variant| escape(&String::from_utf8_lossy(&v.as_string()));
                                let line = match (ui.control_center.as_mut(), value) {
                                    (None, _) => "The stored settings are not loaded.".to_string(),
                                    (Some(cc), None) => match cc.store.get(&name) {
                                        Some(v) => format!("Variable &lt;{}&gt; is &lt;{}&gt;", escape(&name), shown(v)),
                                        None => format!("Can't find option &lt;{}&gt;.", escape(&name)),
                                    },
                                    (Some(cc), Some(text)) => {
                                        let old = cc.store.get(&name).map_or("none".to_string(), &shown);
                                        match cc.store.eval(&text, &self.hud.stats, &|_| None) {
                                            Some(mut new) => {
                                                if let Some((low, high)) = cc.store.range(&name) {
                                                    let n = new.as_double();
                                                    if n < low || n > high {
                                                        let held = n.clamp(low, high);
                                                        new = match new {
                                                            crate::gui::variant::Variant::Float(_) => crate::gui::variant::Variant::Float(held as f32),
                                                            crate::gui::variant::Variant::Double(_) => crate::gui::variant::Variant::Double(held),
                                                            _ => crate::gui::variant::Variant::Int32(held as i32),
                                                        };
                                                    }
                                                }
                                                let said = shown(&new);
                                                cc.store.set_user(&name, new);
                                                format!("Changed variable &lt;{}&gt; from &lt;{old}&gt; to &lt;{said}&gt;", escape(&name))
                                            }
                                            None => format!("Invalid syntax: {} . Use /dvalue &lt;OptionName&gt; [value]", escape(&text)),
                                        }
                                    }
                                };
                                ui.chat.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, mao_net::chat::plain(&line)).with_markup("", &line));
                            }
                            crate::chatwindow::Out::Inspect => self.keys.inspect = self.keys.inspect.wrapping_add(1),
                            crate::chatwindow::Out::Follow => self.keys.follow = self.keys.follow.wrapping_add(1),
                            // (`/viewdist`, `/chardist`: the original's preference and value set, which the option
                            // window shows, and this client's distances from them as the option window maps them)
                            crate::chatwindow::Out::ViewDist(share) => {
                                if let Some(cc) = ui.control_center.as_mut() {
                                    cc.store.set_user("ViewDistance", crate::gui::variant::Variant::Float(share));
                                }
                                self.settings.view_distance = crate::chat_commands::view_distance_metres(share);
                                self.settings.save();
                            }
                            crate::chatwindow::Out::CharDist(d) => {
                                if let Some(cc) = ui.control_center.as_mut() {
                                    cc.store.set_user("DisplayCharViewDistance", crate::gui::variant::Variant::Int32(d));
                                }
                                self.settings.char_distance = crate::chat_commands::char_distance_metres(d);
                                self.settings.save();
                            }
                            crate::chatwindow::Out::Vicinity { kind, text } => crate::net::speak(kind, text, Vec::new()),
                            crate::chatwindow::Out::Social { id } => self.keys.social = (self.keys.social.0.wrapping_add(1), id),
                            other => crate::net::send_chat(other),
                        }
                    }
                    if let Some(deposit) = requests.market_send.take() {
                        self.keys.market = (self.keys.market.0.wrapping_add(1), deposit);
                    }
                    for command in std::mem::take(&mut requests.mission_log) {
                        if let Some(live) = &self.live {
                            let _ = live.mission_log.send(command);
                        }
                    }
                    // (FUN_10067956: a waypoint goes for its own mission; FUN_10067d5f: a new one takes the old one's place)
                    if let Some(gone) = requests.waypoint_gone.take() {
                        if crate::missionlog::waypoint_goes(self.hud.waypoint_of, gone) {
                            (self.hud.waypoint, self.hud.waypoint_of) = (None, None);
                        }
                    }
                    if let Some(waypoint) = requests.waypoint.take() {
                        (self.hud.waypoint, self.hud.waypoint_of) = (Some(waypoint), requests.waypoint_of.take());
                    }
                    for line in std::mem::take(&mut requests.lines) {
                        self.hud.say(line);
                    }
                    for name in std::mem::take(&mut requests.feedback) {
                        self.hud.say(crate::feedback::plain(name));
                    }
                    for command in std::mem::take(&mut requests.npc_chat) {
                        if let Some(live) = &self.live {
                            let _ = live.npc_chat.send(command);
                        }
                    }
                    if let Some(command) = requests.shop.take() {
                        if let Some(live) = &self.live {
                            let _ = live.shop.send(command);
                        }
                    }
                    if let Some(command) = requests.mail.take() {
                        if let Some(live) = &self.live {
                            let _ = live.mail.send(command);
                        }
                    }
                    if let Some(command) = requests.mission {
                        self.keys.mission = (self.keys.mission.0.wrapping_add(1), command);
                        if let Some(live) = &self.live {
                            let _ = live.input.send(self.keys);
                        }
                    }
                    // (the AGG/DEF slider let go: `N3Msg_SetAggDef` at once, as the original; stat 51 itself stays as the
                    // server has it, the slider keeping the value it was let go at, `vitals::aggdef_shown`)
                    if let Some(v) = requests.aggdef {
                        self.keys.aggdef = (self.keys.aggdef.0.wrapping_add(1), v);
                        if let Some(live) = &self.live {
                            let _ = live.input.send(self.keys);
                        }
                    }
                    if let Some(which) = requests.target {
                        match which {
                            0 => self.keys.select_self = self.keys.select_self.wrapping_add(1),
                            // (the other control's button: `N3Msg_PerformSpecialAction(0xb)`, GUI.dll 0x10073651, which
                            // the attack key does too)
                            1 => self.keys.commands[4] = self.keys.commands[4].wrapping_add(1),
                            // (the camera modes: first person, third person, and which third person)
                            2 => self.steering.set_mode(crate::camera::Mode::First),
                            3 => {
                                if self.steering.is_first_person() {
                                    self.steering.toggle_view();
                                }
                            }
                            _ => {
                                self.settings.camera_mode = ["lock", "rubber", "trail"][(which as usize - 4).min(2)].to_string();
                                self.settings.save();
                                // (changed without a word: the game's texts have none for it)
                                self.steering.set_mode(camera_mode(&self.settings.camera_mode));
                            }
                        }
                        if let Some(live) = &self.live {
                            let _ = live.input.send(self.keys);
                        }
                    }
                    if let Some(g) = requests.goto {
                        self.keys.goto = (self.keys.goto.0.wrapping_add(1), g);
                        if let Some(live) = &self.live {
                            let _ = live.input.send(self.keys);
                        }
                    }
                    if let Some(slot) = requests.press {
                        press_slot(ui, slot, &mut self.keys, &mut self.hud);
                    }
                    if let Some(take) = requests.loot_take.take() {
                        match take {
                            crate::loot::Take::One { handle, place } => {
                                self.keys.take = (self.keys.take.0.wrapping_add(1), handle, place);
                                // (the item leaves its window at once: the shared one's, or a backpack's by the handle)
                                if let Some(loot) = self.hud.loot.iter_mut().find(|l| l.handle == handle) {
                                    loot.items.retain(|i| i.slot != place);
                                }
                                if let Some(bag) = self.hud.bags.iter_mut().find(|b| b.handle == handle) {
                                    bag.items.retain(|i| i.slot != place);
                                }
                            }
                            crate::loot::Take::Put { identity, from } => {
                                self.keys.put = (self.keys.put.0.wrapping_add(1), identity.0, identity.1, from);
                            }
                            crate::loot::Take::Join { handle, onto, held } => {
                                self.keys.bag_join = (self.keys.bag_join.0.wrapping_add(1), handle, onto, held);
                            }
                            crate::loot::Take::Split { handle, place, count } => {
                                self.keys.bag_split = (self.keys.bag_split.0.wrapping_add(1), handle, place, count);
                            }
                            crate::loot::Take::Delete { handle, place, low, high } => {
                                self.keys.bag_delete = (self.keys.bag_delete.0.wrapping_add(1), handle, place, low, high);
                            }
                            crate::loot::Take::Use { handle, place } => {
                                self.keys.bag_use = (self.keys.bag_use.0.wrapping_add(1), handle, place);
                            }
                        }
                    }
                    if let Some((rank, train)) = requests.train_perk.take() {
                        self.keys.train_perk = (self.keys.train_perk.0.wrapping_add(1), rank, train);
                    }
                    if let Some(id) = requests.select_id.take() {
                        self.keys.select_id = (self.keys.select_id.0.wrapping_add(1), id);
                    }
                    if let Some((kind, id)) = requests.use_object.take() {
                        self.keys.pick = (self.keys.pick.0.wrapping_add(1), kind, id, crate::picking::Deed::SelectAndUse);
                    }
                    if let Some(nano) = requests.cast_id.take() {
                        self.keys.cast = (self.keys.cast.0.wrapping_add(1), nano);
                    }
                    if let Some(nano) = requests.cancel_nano.take() {
                        self.keys.cancel = (self.keys.cancel.0.wrapping_add(1), nano);
                    }
                    if let Some(answer) = requests.teleport.take() {
                        self.keys.grid = (self.keys.grid.0.wrapping_add(1), answer);
                    }
                    if requests.signup != crate::signup::Ask::None {
                        self.keys.signup = (self.keys.signup.0.wrapping_add(1), std::mem::take(&mut requests.signup));
                    }
                    if let Some(command) = requests.city.take() {
                        self.keys.city = (self.keys.city.0.wrapping_add(1), command);
                    }
                    // (the info view's item pages: N3's item descriptions, built here from the database; a mission's from the
                    // journal's list)
                    for url in ui.info.take_requests() {
                        // (a mission's experience is told by who reads it and where: `missionlog::Reader`)
                        let record = self.textures.db().get(mao_formats::resource::Id { kind: mao_formats::playfield::KIND, instance: self.hud.playfield }).ok().flatten();
                        let shadowlands = record.as_deref().and_then(mao_formats::playfield::flag_words).is_some_and(|w| w[0] & 2 != 0);
                        let reader = crate::missionlog::Reader::of(&self.hud.stats, shadowlands);
                        let mission = ui.mission_log.page(&url, crate::gametime::server_now(), reader, self.textures.db()).or_else(|| ui.mission.page(&url, crate::gametime::server_now(), reader, self.textures.db()));
                        if let Some(page) = mission.or_else(|| crate::gui::iteminfo::page(self.textures.db(), &url, &self.hud.stats)) {
                            ui.info.show_page(&url, &page);
                        }
                    }
                    // The mouse's line, cut short where it meets the ground or a surface of the playfield, and what it meets
                    // now and then (`picking`; `n3Camera_t::SetMousePos`, FUN_1001fe47). What is under the pointer is looked
                    // at every frame (`InputConfig_t::CheckObjectUnderMouse`).
                    if self.live.is_some() {
                        if self.pointer.due(std::time::Instant::now()) {
                            let size = w.window.inner_size();
                            let aspect = size.width as f32 / size.height.max(1) as f32;
                            let (from, along) = camera.ray(self.last.0 as f32 / size.width.max(1) as f32, self.last.1 as f32 / size.height.max(1) as f32, aspect, radius);
                            let mut to = from + along * crate::picking::LENGTH;
                            if let Some((hit, _)) = self.zones.as_ref().and_then(|z| z.line([from.x, from.z, from.y], [to.x, to.z, to.y])) {
                                to = mao_render::glam::Vec3::new(hit[0], hit[2], hit[1]);
                            }
                            if let Some(p) = self.ground.as_ref().and_then(|(terrain, offset)| ground_on_line(from, along, &|x, y| terrain.height_at(x, y, terrain.height_scale) + offset)) {
                                let p = mao_render::glam::Vec3::new(p[0], p[2], p[1]);
                                if (p - from).length() < (to - from).length() {
                                    to = p;
                                }
                            }
                            self.pointer.line = crate::picking::on_line(&self.hud.pickables, from.into(), to.into(), self.steering.is_first_person());
                        }
                        let under = crate::picking::under_line(&self.pointer.line, self.hud.selected);
                        self.pointer.under.set(under, std::time::Instant::now());
                    }
                    // (an item let go over something in the world is used on it: `N3Msg_UseItemOnItem`)
                    if let Some((item, at)) = requests.use_on.take() {
                        let size = w.window.inner_size();
                        match self.pointer.under.get() {
                            // (the identity type 0x9c52 takes nothing: GUI.dll's FUN_100cbcb5)
                            Some((0x9c52, _)) => crate::dropitem::forget(),
                            Some((kind, id)) => {
                                crate::dropitem::forget();
                                self.keys.use_on = (self.keys.use_on.0.wrapping_add(1), item, (kind, id));
                                if let Some(live) = &self.live {
                                    let _ = live.input.send(self.keys);
                                }
                            }
                            // (nothing there but the ground: the drop's tests and boxes, `dropitem`. Where there is no
                            // terrain, inside, nothing is met and nothing happens.)
                            None => {
                                let (from, along) = camera.ray(at.0 / size.width.max(1) as f32, at.1 / size.height.max(1) as f32, size.width as f32 / size.height.max(1) as f32, radius);
                                let met = self.ground.as_ref().and_then(|(terrain, offset)| ground_on_line(from, along, &|x, y| terrain.height_at(x, y, terrain.height_scale) + offset));
                                match (met, self.hud.position) {
                                    (Some(point), Some(own)) => {
                                        let distance = ((point[0] - own[0]).powi(2) + (point[1] - own[1]).powi(2) + (point[2] - own[2]).powi(2)).sqrt();
                                        crate::dropitem::over_terrain(point, distance);
                                    }
                                    _ => crate::dropitem::forget(),
                                }
                            }
                        }
                    }
                    if let Some((item, position)) = requests.item_drop.take() {
                        self.keys.drop = (self.keys.drop.0.wrapping_add(1), item, position);
                    }
                    for place in requests.item_uses.drain(..) {
                        self.keys.fire = (self.keys.fire.0.wrapping_add(1), place);
                    }
                    for (from, onto) in requests.item_combines.drain(..) {
                        self.keys.combine = (self.keys.combine.0.wrapping_add(1), from, onto);
                    }
                    // (an item used on another of one's own: the same message as an item used on something in the world)
                    for (item, onto) in requests.item_use_ons.drain(..) {
                        self.keys.use_on = (self.keys.use_on.0.wrapping_add(1), item, onto);
                    }
                    for (onto, held) in requests.item_joins.drain(..) {
                        self.keys.join = (self.keys.join.0.wrapping_add(1), onto, held);
                    }
                    for (place, count) in requests.item_splits.drain(..) {
                        self.keys.split = (self.keys.split.0.wrapping_add(1), place, count);
                    }
                    for place in requests.item_deletes.drain(..) {
                        self.keys.delete = (self.keys.delete.0.wrapping_add(1), place);
                    }
                    for (from, to) in requests.item_moves.drain(..) {
                        self.keys.mv = (self.keys.mv.0.wrapping_add(1), from, to);
                    }
                    if let Some(action) = requests.action.take() {
                        fire_action(&action, &mut self.keys, &mut self.hud);
                        if let Some(live) = &self.live {
                            let _ = live.input.send(self.keys);
                        }
                    }
                    if requests.hotbars_changed {
                        crate::hotbar::save(&ui.hotbars);
                    }
                    if requests.shortcuts_changed {
                        crate::shortcutbar::save(&ui.shortcut_bars);
                    }
                    prof_t = crate::prof::lap("ui-requests", prof_t);
                    ui.paint(&w.gpu, &view, size, frame);
                    prof_t = crate::prof::lap("paint", prof_t);
                    if let Some(theme) = requests.theme {
                        self.settings.theme = theme;
                        ui.switch_theme(&self.settings);
                        self.settings.save();
                    }
                    if let Some(dir) = requests.gui_dir {
                        self.settings.gui_dir = dir;
                        ui.switch_theme(&self.settings);
                        self.settings.save();
                    }
                    if let Some(preset) = requests.preset {
                        preset.apply(&mut self.settings);
                    }
                    // (a stack being split by the mouse: the pointer goes back to where the button went down after every
                    // move, `WindowController_c::SetMousePosition` in FUN_10041ca4)
                    if let Some((x, y)) = crate::gear::count_hold() {
                        let _ = w.window.set_cursor_position(winit::dpi::PhysicalPosition::new(x, y));
                    }
                    if let Some(mode) = requests.mode {
                        self.settings.mode = mode;
                        apply_mode(&w.window, mode, self.settings.monitor);
                        self.settings.save();
                    }
                    if let Some((width, height)) = requests.size {
                        let _ = w.window.request_inner_size(PhysicalSize::new(width, height));
                        if self.settings.mode == WindowMode::Windowed {
                            keep_on_screen(&w.window);
                        }
                        self.settings.save();
                    }
                    if requests.save {
                        self.settings.save();
                    }
                    if requests.quit {
                        event_loop.exit();
                    }
                }
                if let (Some(matrix), Some(filter)) = (&filter_matrix, &w.filter) {
                    filter.apply(&w.gpu, matrix, &window_view);
                }
                w.window.pre_present_notify();
                w.gpu.queue.present(frame);
                if w.window.is_visible() == Some(false) {
                    w.window.set_visible(true);
                }
                // (`MAO_WINDOW_UP=<file>`: written once the window shows what it draws, the third frame presented; the
                // character list's window, which kept the loading screen up until now, goes when it sees it: `launcher.rs`)
                let shown = FRAMES_SHOWN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if shown == 2
                    && let Some(file) = std::env::var_os("MAO_WINDOW_UP")
                {
                    let _ = std::fs::write(file, b"up");
                }
                // (the login's loading screen starts to go once the world is in and the window shows it: the window's
                // first frames take seconds, all that is in sight read in them, and begun with the first update the
                // screen was half gone before it was seen)
                if shown >= 2 && self.world_in && !LOAD_CLOSED.swap(true, std::sync::atomic::Ordering::Relaxed) {
                    crate::loading::done();
                }
                crate::prof::lap("present", prof_t);
                crate::prof::frame();
                // (`MAO_QUIT_AFTER=<seconds>`: the window closes by itself that long after it opened, for a timed run such
                // as a `MAO_PROFILE` one)
                static QUIT_AFTER: std::sync::OnceLock<Option<(std::time::Instant, f32)>> = std::sync::OnceLock::new();
                if let Some((opened, after)) = QUIT_AFTER.get_or_init(|| std::env::var("MAO_QUIT_AFTER").ok().and_then(|v| v.parse().ok()).map(|s| (std::time::Instant::now(), s)))
                    && opened.elapsed().as_secs_f32() >= *after
                {
                    event_loop.exit();
                }
            }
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
