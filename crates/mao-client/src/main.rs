//! The Modern Anarchy Online client. For now a mesh viewer:
//!
//! ```text
//! mao-client <game dir> list [name]                             the playfields
//! mao-client <game dir> map <number or name>                    the ground (add --image)
//! mao-client <game dir> <mesh type> <instance>                  a window
//! mao-client <game dir> <mesh type> <instance> --image out.png  headless
//! ```
//!
//! mao-client net <game dir> chars                               log in, list characters
//! mao-client net parse-capture <capture.log>                    read a proxy capture
//!
//! The type and instance are hexadecimal (for example `f6951 1893`). Drag to
//! orbit, scroll to zoom, WASD to move the view point, Q/E down and up.

// With the `hide-console` feature (the packages: tools/package.ps1) the Windows program is one without a console: started
// from Explorer, no console window opens beside the launcher. What it prints then goes only where its output was sent
// (a file, a pipe); crash.log has its errors either way. A build without the feature keeps the console, for the
// commands that print.
#![cfg_attr(all(windows, feature = "hide-console"), windows_subsystem = "windows")]

/// Prints timings (`MAO_PROFILE=1`): how long a playfield takes to load and to reach the graphics card.
macro_rules! profile {
    ($($arg:tt)*) => {
        if std::env::var_os("MAO_PROFILE").is_some() {
            eprintln!($($arg)*);
        }
    };
}

mod actions;
mod breath;
mod buffwatch;
mod lamps;
mod afk;
mod allbags;
mod chatfilter;
mod macros;
mod orgcommands;
mod owntween;
mod keybindings;
mod raidcommands;
mod orgboxes;
mod scripts;
mod search;
mod test_hooks;
mod interior;
mod perf;
mod crash;
mod factions;
mod damage;
mod extras;
mod healer;
mod bagrules;
mod bankrules;
mod itemfind;
mod itemindex;
mod craftguide;
mod ccscene;
mod charcreate;
mod launchwindow;
mod installcmd;
mod launchinstall;
mod launchskin;
mod shotnotes;
mod hall;
mod dimensions;
mod dropitem;
mod picking;
mod bareskin;
mod meshswap;
mod missing;
mod confetti;
mod motes;
mod footprints;
mod loading;
mod whiteout;
mod missionlog;
mod npcchat;
mod planetmaps;
mod planetwindow;
mod screenshot;
mod prof;
mod zonetime;
mod sight;
mod vehicle;
mod charinfo;
mod chat_commands;
mod chatconfig;
mod chatgroups;
mod chatwindow;
mod chatlog;
mod audio;
mod feedback;
mod mixer;
mod ambience;
mod music;
mod sounds;
mod span;
mod deskpick;
mod hazards;
mod spelllist;
mod lightning;
mod underwater;
mod fxtest;
mod liquid;
mod voices;
mod friends;
mod gamepad;
mod implants;
mod fxs;
mod icon;
mod ignorelist;
mod knowledge;
mod precipitation;
mod storms;
mod sway;
mod lft;
mod raid;
mod raidbars;
mod help;
mod helpwindow;
mod launcher;
mod loginviews;
mod look;
mod layout;
mod charprefs;
mod prefsimport;
mod settingsfolder;
mod loot;
mod houses;
mod places;
mod nanoprograms;
mod perks;
mod notices;
mod requirements;
// (the web page itself is WebView2, Windows only: elsewhere the window says so and the page's helpers go unused)
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
mod browser;
mod marketsend;
mod prefs;
mod ncu;
mod skills;
mod ipdist;
mod skillcost;
mod skillwindow;
mod stats;
mod trickle_data;
mod chrome;
mod citymap;
mod cityterminal;
mod rollup;
mod docks;
mod aoprefs;
mod combat;
mod nametag;
mod font;
mod gui;
mod pointer;
mod pulses;
mod skin;
mod vitals;
mod automap;
mod actions_data;
mod anim;
mod derived;
mod gear;
mod gridfit;
mod gunfire;
mod blade;
mod specials;
mod invwindows;
mod mailbox;
mod mailmessage;
mod tips;
mod team;
mod signup;
mod battlestation;
mod laser;
mod towerbuild;
mod vehicles;
mod victory;
mod visualflags;
mod teleport;
mod pets;
mod tradeskill;
mod research;
mod shop;
mod mission;
mod hotbar;
mod shortcutbar;
mod net;
mod settings;
mod theme;
mod tidy;
mod blobshadow;
mod camera;
mod effects;
mod environment;
mod wind;
mod gametime;
mod notifications;
mod timers;
mod ui;
mod whompah;
pub(crate) mod viewer;

use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;

use mao_formats::mesh;
use mao_formats::model::{self, Model};
use mao_formats::resource::{Id, ResourceDatabase};
use mao_formats::texture::{self, Texture};

fn number(text: &str) -> Option<u32> {
    u32::from_str_radix(text.strip_prefix("0x").unwrap_or(text), 16).ok()
}

/// A playfield number: decimal (the statel files are named so), or hex with
/// `0x`.
fn playfield_number(text: &str) -> Option<u32> {
    match text.strip_prefix("0x") {
        Some(hex) => u32::from_str_radix(hex, 16).ok(),
        None => text.parse().ok(),
    }
}

static DECODE_NS: [std::sync::atomic::AtomicU64; 3] = [const { std::sync::atomic::AtomicU64::new(0) }; 3];

/// The textures of a game, decoded on request.
pub struct Textures {
    db: Arc<ResourceDatabase>,
    /// The name index of the database (read once), for icons found by file name.
    index: Arc<std::sync::OnceLock<Option<mao_formats::instances::Instances>>>,
    /// Textures decoded ahead (see [`Textures::prefetch`]), taken by the first `get` of each.
    ready: Arc<std::sync::Mutex<std::collections::HashMap<(u32, u32), Option<Texture>>>>,
    /// The textures handed to the renderer for an upload, which keeps every texture it was given: never decoded ahead again
    /// ([`Textures::prefetch_new`]).
    handed: Arc<std::sync::Mutex<std::collections::HashSet<(u32, u32)>>>,
    /// The textures being decoded beside the game ([`Textures::decode_behind`]).
    behind: Arc<std::sync::Mutex<Behind>>,
}

/// Where a texture is on its way to the graphics card ([`Textures::stage`]).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Stage {
    /// The renderer was handed it.
    There,
    /// Decoded, with so many texels.
    Ready(u64),
    Missing,
}

/// What is decoded beside the game: the textures asked for and not decoded yet, the ones of them no thread has taken up,
/// and how many threads are at it.
#[derive(Default)]
struct Behind {
    asked: std::collections::HashSet<(u32, u32)>,
    waiting: std::collections::VecDeque<(u32, u32)>,
    threads: usize,
}

impl Textures {
    pub fn new(db: Arc<ResourceDatabase>) -> Self {
        Textures { db, index: Default::default(), ready: Default::default(), handed: Default::default(), behind: Default::default() }
    }

    /// The resource database the textures come from.
    pub fn db(&self) -> &ResourceDatabase {
        &self.db
    }

    /// A static mesh (type 0xf6951) by its file name, e.g. `EP03_EMP_blast.abiff`, with its root transform (as a mesh hung
    /// from a `VisualMesh_t`'s frame: Y up).
    pub fn mesh_named(&self, name: &str) -> Option<Model> {
        let index = self.index.get_or_init(|| self.db.get(Id { kind: 0xf424a, instance: 1 }).ok().flatten().and_then(|o| mao_formats::instances::Instances::parse(&o).ok())).as_ref()?;
        let instance = index.find(0xf6951, name)?;
        load_model_attached(&self.db, Id { kind: 0xf6951, instance }).ok()
    }

    /// An icon (type 0xf6958) by its file name, e.g. `action_burst.png`.
    pub fn icon_named(&self, name: &str) -> Option<Arc<gear::Icon>> {
        let index = self.index.get_or_init(|| self.db.get(Id { kind: 0xf424a, instance: 1 }).ok().flatten().and_then(|o| mao_formats::instances::Instances::parse(&o).ok())).as_ref()?;
        let id = index.find(0xf6958, name)?;
        let t = self.get(0xf6958, id)?;
        Some(Arc::new(gear::Icon { id, width: t.width as usize, height: t.height as usize, rgba: t.rgba }))
    }

    /// Another handle on the same database.
    pub fn clone_handle(&self) -> Textures {
        Textures { db: self.db.clone(), index: self.index.clone(), ready: self.ready.clone(), handed: self.handed.clone(), behind: self.behind.clone() }
    }

    /// Whether a texture has no see-through pixel (a missing one counts as opaque); looks at a prefetched copy before decoding again.
    pub fn is_opaque(&self, kind: u32, instance: u32) -> bool {
        let opaque = |t: &Texture| t.rgba[..(t.width as usize * t.height as usize * 4).min(t.rgba.len())].chunks_exact(4).all(|p| p[3] >= 250);
        if let Some(texture) = self.ready.lock().unwrap_or_else(|e| e.into_inner()).get(&(kind, instance)) {
            return texture.as_ref().is_none_or(opaque);
        }
        self.get(kind, instance).is_none_or(|t| opaque(&t))
    }

    /// The sprite sheet of an effect material (a type-0xf6954 texture by file name, left as drawn: no skin tint).
    pub fn sheet(&self, name: &str) -> Option<Texture> {
        let index = self.index.get_or_init(|| self.db.get(Id { kind: 0xf424a, instance: 1 }).ok().flatten().and_then(|o| mao_formats::instances::Instances::parse(&o).ok())).as_ref()?;
        let id = index.find(0xf6954, name).or_else(|| index.find(0xf6954, &name.to_lowercase()))?;
        let object = self.db.get(Id { kind: 0xf6954, instance: id }).ok()??;
        texture::decode(&object).ok().map(Texture::with_mips)
    }

    /// The textures (type 0xf6954) that are ice, by their file names ([`model::is_ice_name`]).
    pub fn ice(&self) -> std::collections::HashSet<u32> {
        let Some(index) = self.index.get_or_init(|| self.db.get(Id { kind: 0xf424a, instance: 1 }).ok().flatten().and_then(|o| mao_formats::instances::Instances::parse(&o).ok())).as_ref() else {
            return Default::default();
        };
        index.iter().filter(|&(kind, name, _)| kind == 0xf6954 && model::is_ice_name(name)).map(|(_, _, instance)| instance).collect()
    }

    /// A texture for the renderer's upload: one decoded ahead by [`Textures::prefetch`] (mip levels and all), else decoded now.
    pub fn get_for_upload(&self, kind: u32, instance: u32) -> Option<Texture> {
        self.handed.lock().unwrap_or_else(|e| e.into_inner()).insert((kind, instance));
        if let Some(texture) = self.ready.lock().unwrap_or_else(|e| e.into_inner()).remove(&(kind, instance)) {
            return texture;
        }
        self.get(kind, instance)
    }

    /// Decodes the textures a model uses on every core, so the upload that follows (on the thread that owns the window) only has to hand
    /// them to the graphics card; decoding them one by one there froze the window for a second or more on a big playfield.
    ///
    /// A texture the renderer was handed before is left out: the renderer keeps every texture it was given, so the upload
    /// never asks for it again (a zoning decoded and packed all of a playfield's textures again, those shared with the
    /// last playfield and a playfield visited before too: 0.3 s of Newland City's 0.4 s on coming back to it).
    pub fn prefetch(&self, model: &Model) {
        let mut wanted: Vec<(u32, u32)> = model.parts.iter().filter_map(|p| p.material.textures.first().copied()).collect();
        wanted.sort_unstable();
        wanted.dedup();
        {
            let (handed, ready) = (self.handed.lock().unwrap_or_else(|e| e.into_inner()), self.ready.lock().unwrap_or_else(|e| e.into_inner()));
            wanted.retain(|k| !handed.contains(k) && !ready.contains_key(k));
        }
        profile!("[profile] prefetch: {} textures to decode", wanted.len());
        self.decode_ahead(&wanted);
    }

    /// The textures decoded ahead and not taken yet (`zonetime`).
    pub fn waiting(&self) -> usize {
        self.ready.lock().unwrap_or_else(|e| e.into_inner()).len()
    }

    /// Decodes ahead, as [`Textures::prefetch`] does, only the textures of a model that the renderer was never handed and
    /// that are not decoded yet: the characters' model, before each update takes it to the window's thread. A character
    /// that came into sight had its textures decoded (and their levels made) on that thread during the upload, a frame of
    /// 0.1 to 0.4 s. Returns how many it decoded.
    pub fn prefetch_new(&self, model: &Model) -> usize {
        let mut wanted: Vec<(u32, u32)> = model.parts.iter().filter_map(|p| p.material.textures.first().copied()).collect();
        wanted.sort_unstable();
        wanted.dedup();
        {
            let (handed, ready) = (self.handed.lock().unwrap_or_else(|e| e.into_inner()), self.ready.lock().unwrap_or_else(|e| e.into_inner()));
            wanted.retain(|k| !handed.contains(k) && !ready.contains_key(k));
        }
        self.decode_ahead(&wanted);
        wanted.len()
    }

    /// (`MAO_PROFILE`: the decoding's thread time, the levels' and the blocks')
    pub fn decode_times() -> [f64; 3] {
        DECODE_NS.each_ref().map(|n| n.swap(0, std::sync::atomic::Ordering::Relaxed) as f64 / 1e6)
    }

    /// Decodes these textures with their mip levels, and their blocks for the card (`mao_render::pack`), on every core into
    /// the ready ones.
    pub fn decode_ahead(&self, wanted: &[(u32, u32)]) {
        if wanted.is_empty() {
            return;
        }
        let next = std::sync::atomic::AtomicUsize::new(0);
        let workers = std::thread::available_parallelism().map_or(2, |n| n.get()).min(16).min(wanted.len().max(1));
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(&(kind, instance)) = wanted.get(i) else { break };
                    let texture = self.decode_whole(kind, instance);
                    self.ready.lock().unwrap_or_else(|e| e.into_inner()).insert((kind, instance), texture);
                });
            }
        });
    }

    /// A texture with its mip levels and its blocks for the card.
    fn decode_whole(&self, kind: u32, instance: u32) -> Option<Texture> {
        let t0 = std::time::Instant::now();
        let texture = self.get(kind, instance);
        let t1 = std::time::Instant::now();
        let texture = texture.map(Texture::with_mips);
        let t2 = std::time::Instant::now();
        let texture = texture.map(mao_render::pack);
        let t3 = std::time::Instant::now();
        for (total, spent) in DECODE_NS.iter().zip([t1 - t0, t2 - t1, t3 - t2]) {
            total.fetch_add(spent.as_nanos() as u64, std::sync::atomic::Ordering::Relaxed);
        }
        texture
    }

    /// Where a texture is on its way to the card.
    pub fn stage(&self, key: (u32, u32)) -> Stage {
        if self.handed.lock().unwrap_or_else(|e| e.into_inner()).contains(&key) {
            return Stage::There;
        }
        let ready = self.ready.lock().unwrap_or_else(|e| e.into_inner());
        ready.get(&key).map_or(Stage::Missing, |t| Stage::Ready(t.as_ref().map_or(0, |t| u64::from(t.width) * u64::from(t.height))))
    }

    /// Decodes textures beside the game, on a few threads of their own, into the ready ones; one asked for already is not
    /// asked for again.
    pub fn decode_behind(&self, wanted: &[(u32, u32)]) {
        let threads = (std::thread::available_parallelism().map_or(2, |n| n.get()) / 4).clamp(1, 4);
        let mut behind = self.behind.lock().unwrap_or_else(|e| e.into_inner());
        for &key in wanted {
            if behind.asked.insert(key) {
                behind.waiting.push_back(key);
            }
        }
        while behind.threads < threads.min(behind.waiting.len()) {
            let textures = self.clone_handle();
            let begun = std::thread::Builder::new().name("textures behind".into()).spawn(move || textures.work_behind());
            if let Err(e) = begun {
                eprintln!("no thread to decode textures: {e}");
                break;
            }
            behind.threads += 1;
        }
    }

    /// One of those threads: decodes what waits, until nothing does.
    fn work_behind(&self) {
        loop {
            let key = {
                let mut behind = self.behind.lock().unwrap_or_else(|e| e.into_inner());
                let Some(key) = behind.waiting.pop_front() else {
                    behind.threads -= 1;
                    return;
                };
                key
            };
            // (a texture whose decoding fails outright counts as one the game does not have: whoever wears it must not
            // wait for it for ever)
            let texture = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.decode_whole(key.0, key.1))).unwrap_or(None);
            self.ready.lock().unwrap_or_else(|e| e.into_inner()).insert(key, texture);
            self.behind.lock().unwrap_or_else(|e| e.into_inner()).asked.remove(&key);
        }
    }

    pub fn get(&self, kind: u32, instance: u32) -> Option<Texture> {
        self.decode(kind, instance)
    }

    fn decode(&self, kind: u32, instance: u32) -> Option<Texture> {
        // (what a character wears over its naked skin: `bareskin`)
        if kind == bareskin::KIND {
            let ((top_kind, top), naked) = bareskin::pair(instance)?;
            let top = self.decode(top_kind, top)?;
            return Some(self.load(0xf695b, naked).and_then(|naked| bareskin::compose(&top, &naked)).unwrap_or(top));
        }
        // The original falls back through the other texture types when one
        // is missing; try the object itself and then those.
        let order: &[u32] = match kind {
            0xf6954 => &[0xf6954, 0xf6960, 0xf6961],
            0xf6960 => &[0xf6960, 0xf6954, 0xf6961],
            0xf6961 => &[0xf6961, 0xf6960, 0xf6954],
            other => return self.load(other, instance),
        };
        order.iter().find_map(|&k| self.load(k, instance))
    }

    fn load(&self, kind: u32, instance: u32) -> Option<Texture> {
        // (a mesh's stand-in from a file brings its own picture: `meshswap`)
        if kind == meshswap::TEXTURE_KIND {
            return meshswap::texture(instance);
        }
        // (a picture from a file in a database texture's place, and the textures written out: `meshswap`)
        if let Some(texture) = meshswap::texture_stand_in(kind, instance) {
            return Some(texture);
        }
        let object = self.db.get(Id { kind, instance }).ok()??;
        let texture = match kind {
            0xf6956 | 0xf6965 | 0xf6966 => texture::decode_ground(&object).ok(),
            mao_formats::item::ICON_TYPE => texture::decode(&object).ok().map(icon_key),
            _ => texture::decode(&object).ok(),
        };
        if let Some(texture) = &texture {
            meshswap::export_texture(kind, instance, texture);
        }
        texture
    }
}

/// A character mesh (type 0xf6952 or 0xf696b) in its rest pose.
fn load_cat(db: &ResourceDatabase, id: Id) -> Result<Model, String> {
    let object = db.get(id).map_err(|e| e.to_string())?.ok_or("no such object")?;
    let cat = mao_formats::catmesh::parse(&object).map_err(|e| e.to_string())?;
    eprintln!("{:?}: {} parts, {} bones", cat.name, cat.groups.iter().map(|g| g.lists.len()).sum::<usize>(), cat.bones.len());
    Ok(cat.rest_model(0xf6954))
}

/// An icon's pure-green areas are its key, as in the skin's pictures: nothing is drawn there, so the slot an item lies
/// in shows round it. The key is taken with some room for off-greens.
fn icon_key(mut t: Texture) -> Texture {
    for p in t.rgba.chunks_exact_mut(4) {
        if p[0] < 70 && p[1] > 190 && p[2] < 70 {
            p.copy_from_slice(&[0, 0, 0, 0]);
        }
    }
    t
}

/// A mesh placed in the world (a statel, a door, a machine): without its root frame's position (see `model::build_placed`).
pub(crate) fn load_model(db: &ResourceDatabase, id: Id) -> Result<Model, String> {
    let object = db.get(id).map_err(|e| e.to_string())?.ok_or("no such object")?;
    let mesh = mesh::parse(&object).map_err(|e| e.to_string())?;
    model::build_placed(&mesh).map_err(|e| e.to_string()).map(|m| meshswap::apply(db, id, m))
}

/// [`load_model`] with each part's animation.
pub(crate) fn load_model_animated(db: &ResourceDatabase, id: Id) -> Result<(Model, Vec<Option<mao_formats::model::Animated>>), String> {
    let object = db.get(id).map_err(|e| e.to_string())?.ok_or("no such object")?;
    let mesh = mesh::parse(&object).map_err(|e| e.to_string())?;
    model::build_placed_animated(&mesh).map_err(|e| e.to_string())
}

/// [`load_model_dynel`] with each part's animation.
pub(crate) fn load_model_dynel_animated(db: &ResourceDatabase, id: Id) -> Result<(Model, Vec<Option<mao_formats::model::Animated>>), String> {
    let object = db.get(id).map_err(|e| e.to_string())?.ok_or("no such object")?;
    let mesh = mesh::parse(&object).map_err(|e| e.to_string())?;
    model::build_dynel_animated(&mesh).map_err(|e| e.to_string())
}

/// A mesh of a dynel (a door, a vending machine, a terminal): without any of its root frame's transform (see `model::build_dynel`).
pub(crate) fn load_model_dynel(db: &ResourceDatabase, id: Id) -> Result<Model, String> {
    let object = db.get(id).map_err(|e| e.to_string())?.ok_or("no such object")?;
    let mesh = mesh::parse(&object).map_err(|e| e.to_string())?;
    model::build_dynel(&mesh).map_err(|e| e.to_string()).map(|m| meshswap::apply(db, id, m))
}

/// A mesh attached to a body (a head, worn gear): with its whole root transform.
pub(crate) fn load_model_attached(db: &ResourceDatabase, id: Id) -> Result<Model, String> {
    let object = db.get(id).map_err(|e| e.to_string())?.ok_or("no such object")?;
    let mesh = mesh::parse(&object).map_err(|e| e.to_string())?;
    model::build(&mesh).map_err(|e| e.to_string()).map(|m| meshswap::apply(db, id, m))
}

/// The ground of a playfield.
/// The ground's height grid of a playfield.
pub(crate) fn load_terrain_data(db: &ResourceDatabase, playfield: u32) -> Result<mao_formats::terrain::Terrain, String> {
    let object = db.get(Id { kind: 0xf4249, instance: playfield }).map_err(|e| e.to_string())?.ok_or("no tile-map for that playfield")?;
    let map = mao_formats::tilemap::parse_old(&object).map_err(|e| e.to_string())?;
    mao_formats::terrain::build(&map).map_err(|e| e.to_string())
}

pub(crate) fn load_terrain(db: &ResourceDatabase, playfield: u32) -> Result<Model, String> {
    let terrain = load_terrain_data(db, playfield)?;
    eprintln!("terrain {}x{} points, {} tile types", terrain.width, terrain.height, terrain.tile_types.len());
    let mut model = terrain.model(0xf6966, terrain.height_scale);
    // The playfield's own water polygons (the Anarchy part of its definition object): its only water, as in the original.
    if let Some(anarchy) = mao_formats::playfield::load_anarchy(db, playfield) {
        if !anarchy.water.is_empty() {
            // (MAO_WATER_DUMP=1 lists the polygons' triangles: type, depth value and corners)
            if std::env::var_os("MAO_WATER_DUMP").is_some() {
                for t in &anarchy.water {
                    eprintln!("water triangle: type {} value {} {:?}", t.kind, t.value, t.points);
                }
            }
            let surfaces = mao_formats::liquid::surfaces(anarchy.water.iter().map(|t| (t.kind, t.points)));
            let level = anarchy.water.iter().flat_map(|t| t.points.iter().map(|p| p[1])).fold(f32::MIN, f32::max);
            let (lo, hi) = surfaces.iter().flat_map(|s| s.points.iter()).fold(([f32::MAX; 2], [f32::MIN; 2]), |(lo, hi), p| ([lo[0].min(p[0]), lo[1].min(p[1])], [hi[0].max(p[0]), hi[1].max(p[1])]));
            eprintln!("water: {} triangles from the playfield, {} surfaces (highest {level:.1}, over x {:.0}..{:.0}, y {:.0}..{:.0})", anarchy.water.len(), surfaces.len(), lo[0], hi[0], lo[1], hi[1]);
            model.water = Some(mao_formats::model::Water { level, min: [0.0; 2], max: [0.0; 2], surfaces });
        }
        // (the liquid for the effects and the camera that ask where it is: `liquid.rs`)
        let liquid = crate::liquid::Liquid::new(&anarchy.water);
        // (the falls' feet over the tile-map ground, held 1.2 under the liquid, as the surface's closest point has it)
        let closest = |p: [f32; 3]| Some(liquid.at([p[0], p[1] - 0.5, p[2]]).map_or(terrain.height_at(p[0], p[2], terrain.height_scale), |s| terrain.height_at(p[0], p[2], terrain.height_scale).max(s.height - 1.2)));
        crate::liquid::set_falls(crate::liquid::fall_effects(&anarchy.water, &closest));
        crate::liquid::set_current(Some(std::sync::Arc::new(liquid)));
    }
    for p in model.parts.iter().take(4) {
        eprintln!("part {} {} vertices, textures {:?}", p.name, p.vertices.len(), p.material.textures);
    }
    eprintln!("heights {:?}", &terrain.heights[..8.min(terrain.heights.len())]);
    eprintln!("water: {:?}", terrain.water(terrain.height_scale).map(|w| w.level));
    // MAO_PROBE=x,z,x,z...: the ground's height at those places (to compare with the props standing there).
    if let Ok(v) = std::env::var("MAO_PROBE") {
        let n: Vec<f32> = v.split(',').filter_map(|t| t.trim().parse().ok()).collect();
        for p in n.chunks(2).filter(|c| c.len() == 2) {
            eprintln!("ground at ({}, {}): {:.2} (scale {})", p[0], p[1], terrain.height_at(p[0], p[1], terrain.height_scale), terrain.height_scale);
        }
    }
    {
        let mut beyond: std::collections::BTreeMap<u16, usize> = std::collections::BTreeMap::new();
        for w in &terrain.tiles {
            let i = w & terrain.mask;
            if i as usize >= terrain.tile_types.len() {
                *beyond.entry(i).or_default() += 1;
            }
        }
        // (MAO_TILE_AT=x,z: the tile word at that place, its index and its ground texture's instance, along a line of cells
        // to +z, to tell which tile a texture on the ground is)
        if let Some([x, z]) = std::env::var("MAO_TILE_AT").ok().and_then(|v| {
            let n: Vec<f32> = v.split(',').filter_map(|t| t.trim().parse().ok()).collect();
            <[f32; 2]>::try_from(n).ok()
        }) {
            let (cx, cz) = ((x / terrain.tile_size) as usize, (z / terrain.tile_size) as usize);
            for step in 0..12usize {
                let cz = cz + step * 2;
                if cx + 1 < terrain.width && cz + 1 < terrain.height {
                    let word = terrain.tiles[cz * (terrain.width - 1) + cx];
                    let index = word & terrain.mask;
                    eprintln!("tile at cell ({cx}, {cz}) (z {:.0}): word {word:#06x}, index {index}, ground texture {:?}", cz as f32 * terrain.tile_size, terrain.tile_types.get(index as usize).map(|t| format!("{t:#x}")));
                }
            }
        }
        if std::env::var_os("MAO_TILE_STATS").is_some() {
            // The tile indices of the steep cells (cliffs), to compare with the original's look.
            let mut steep: std::collections::BTreeMap<u16, usize> = std::collections::BTreeMap::new();
            let w = terrain.width;
            for cy in 0..terrain.height - 1 {
                for cx in 0..w - 1 {
                    let h = |x: usize, y: usize| terrain.heights[y * w + x] as f32 / 256.0 * terrain.height_scale;
                    let rise = (h(cx + 1, cy) - h(cx, cy)).abs().max((h(cx, cy + 1) - h(cx, cy)).abs());
                    if rise > 3.0 {
                        *steep.entry(terrain.tiles[cy * (w - 1) + cx] & terrain.mask).or_default() += 1;
                    }
                }
            }
            let mut v: Vec<_> = steep.into_iter().collect();
            v.sort_by_key(|e| std::cmp::Reverse(e.1));
            eprintln!("steep cell tiles: {:?}", &v[..v.len().min(12)]);
        }
        eprintln!("tile indices past the list ({}): mask {:#x}, {:?}", terrain.tile_types.len(), terrain.mask, beyond.iter().take(12).collect::<Vec<_>>());
    }
    Ok(model)
}

/// The rooms of an instanced interior (its playfield definition lists them), when it has any.
pub(crate) fn load_rooms(db: &ResourceDatabase, playfield: u32) -> Option<mao_formats::rooms::RoomPlayfield> {
    generated_rooms(db, playfield).map(|(rooms, _)| rooms).or_else(|| template_rooms(db, playfield))
}

/// The rooms of a playfield's definition as stored (a generated building's template).
pub(crate) fn template_rooms(db: &ResourceDatabase, playfield: u32) -> Option<mao_formats::rooms::RoomPlayfield> {
    let object = db.get(Id { kind: mao_formats::rooms::KIND, instance: playfield }).ok().flatten()?;
    mao_formats::rooms::parse(&object).ok().flatten()
}

/// The generated building the character is in (a mission dungeon: the playfield message's generator data), whose rooms stand in
/// for its template playfield's own while it lasts.
static GENERATED: std::sync::Mutex<Option<mao_net::n3::Generated>> = std::sync::Mutex::new(None);

/// The building of the playfield just entered (none for an ordinary one).
pub(crate) fn set_generated(building: Option<mao_net::n3::Generated>) {
    *GENERATED.lock().unwrap_or_else(|e| e.into_inner()) = building;
}

/// The generated building's rooms, with the template room each was copied from, when the character is in one made from
/// `playfield` (Gamecode's FUN_100c9a60 / FUN_100ca6f8: the template's tile-map's scale, the height in blocks of 10).
pub(crate) fn generated_rooms(db: &ResourceDatabase, playfield: u32) -> Option<(mao_formats::rooms::RoomPlayfield, Vec<usize>)> {
    let building = GENERATED.lock().unwrap_or_else(|e| e.into_inner()).clone().filter(|g| g.template == playfield)?;
    let template = template_rooms(db, playfield)?;
    let object = db.get(Id { kind: 0xf4249, instance: template.tilemap }).ok().flatten()?;
    let grid = mao_formats::rooms::Grid::new(&mao_formats::tilemap::parse_new(&object).ok()?)?;
    let records: Vec<mao_formats::rooms::BuildingRoom> = building.rooms.iter().map(|r| mao_formats::rooms::BuildingRoom { room: r.room, floor: r.floor, x: r.x, y: r.y, turn: r.turn }).collect();
    let (mut rooms, sources) = mao_formats::rooms::generate(&template, grid.scale, building.width as u32 * 10, building.height as u32 * 10, building.floor_step as f32, &records)?;
    // (the copies' doors are linked by where they stand, as the generator's FUN_100c92b3 does)
    rooms.connect_doors(&grid);
    Some((rooms, sources))
}

/// The doors, terminals and other machines a playfield has built in (its dynel table), with the mesh of each one's item template:
/// `(key, (mesh, position, rotation), door number)`. The vending machines are in too: the server announces some of them again (with
/// their own identity), and those take the table's place (`State`'s vendor announcement drops the table's one standing there).
pub(crate) fn static_props(db: &ResourceDatabase, playfield: u32) -> Vec<(u32, (u32, [f32; 3], [f32; 4]), Option<u8>)> {
    let Some(object) = db.get(Id { kind: mao_formats::dynels::KIND, instance: playfield }).ok().flatten() else { return Vec::new() };
    let mut meshes: std::collections::HashMap<u32, Option<u32>> = std::collections::HashMap::new();
    mao_formats::dynels::parse(&object)
        .into_iter()
        .enumerate()
        .filter_map(|(i, d)| {
            // The record's own mesh first: the doors of a city each have their own. A door without one has its template's: a
            // shop's seven have the template "Door" (0x49604), whose `door_icc_standard1` fills the doorway's frame to the
            // pixel, and Jobe's teleporters are doors with the template "Teleporting Ring", whose mesh is the ring that hangs
            // under each sign. (Until 2026-11-15 an outdoor door without a mesh of its own got none, a rule of this client's
            // made when a shuttle's door, the plain "Door" template's small white leaf in the hatch, looked out of place: the
            // user missed the ring to the Jobe platform.)
            let mesh = match d.stat(mao_formats::item::stat::MESH).filter(|&m| m > 0) {
                Some(m) => m,
                None => (*meshes.entry(d.template).or_insert_with(|| {
                    let data = db.get(Id { kind: mao_formats::item::TEMPLATE, instance: d.template }).ok().flatten()?;
                    mao_formats::item::Item::parse(&data)?.stat(mao_formats::item::stat::MESH).filter(|&m| m > 0)
                }))?,
            };
            // (a door's number is in its instance)
            let door = (d.kind == 0xc748).then_some((d.instance >> 16) as u8);
            // A door's leaves hang 3.8 m along the mesh's local +Z and the table's heading points the other way: turned half round the
            // leaves land in the entrance (Andromeda's armor shop: the point (3286.0, 791.1), yaw -31 deg, the entrance statel at
            // (3287.97, 787.88)). MAO_DOOR_TURN=0 leaves the heading as stored.
            let rotation = if door.is_some() && std::env::var("MAO_DOOR_TURN").is_ok_and(|v| v == "1") {
                let [x, y, z, w] = d.rotation;
                [z, w, -x, -y]
            } else {
                d.rotation
            };
            Some((0xfe00_0000 | i as u32, (mesh, d.position, rotation), door))
        })
        .collect()
}

/// The outer textures (`OverrideTexture`, stat 336) of the playfield's built-in props, by [`static_props`]' key: the
/// record's own (a Whom-Pah door's destination sign), else its item template's, as with the mesh (an ICC shop's vending
/// machine, "ICC Tech Supplies", has no stats of its own: its sign is its template's 336 on the shared machine mesh).
pub(crate) fn static_prop_textures(db: &ResourceDatabase, playfield: u32) -> Vec<(u32, u32)> {
    let Some(object) = db.get(Id { kind: mao_formats::dynels::KIND, instance: playfield }).ok().flatten() else { return Vec::new() };
    let mut templates: std::collections::HashMap<u32, Option<u32>> = std::collections::HashMap::new();
    mao_formats::dynels::parse(&object)
        .into_iter()
        .enumerate()
        .filter_map(|(i, d)| {
            let own = d.stat(336).filter(|&t| t > 0);
            let texture = own.or_else(|| {
                *templates.entry(d.template).or_insert_with(|| {
                    let data = db.get(Id { kind: mao_formats::item::TEMPLATE, instance: d.template }).ok().flatten()?;
                    mao_formats::item::Item::parse(&data)?.stat(336).filter(|&t| t > 0)
                })
            })?;
            Some((0xfe00_0000 | i as u32, texture))
        })
        .collect()
}

/// How each built-in prop's model is animated, by [`static_props`]' key: its `AnimPlay` (stat 501) and `AnimPos` (500),
/// the record's own, else its item template's (see `net::prop_anim_time`). Only those with either set are listed.
pub(crate) fn static_prop_anims(db: &ResourceDatabase, playfield: u32) -> Vec<(u32, (u32, u32))> {
    let Some(object) = db.get(Id { kind: mao_formats::dynels::KIND, instance: playfield }).ok().flatten() else { return Vec::new() };
    let mut templates: std::collections::HashMap<u32, (u32, u32)> = std::collections::HashMap::new();
    mao_formats::dynels::parse(&object)
        .into_iter()
        .enumerate()
        .filter_map(|(i, d)| {
            let template = *templates.entry(d.template).or_insert_with(|| {
                let item = db.get(Id { kind: mao_formats::item::TEMPLATE, instance: d.template }).ok().flatten().and_then(|data| mao_formats::item::Item::parse(&data));
                let stat = |k: u32| item.as_ref().and_then(|t| t.stat(k)).unwrap_or(0);
                (stat(501), stat(500))
            });
            let anim = (d.stat(501).unwrap_or(template.0), d.stat(500).unwrap_or(template.1));
            (anim != (0, 0)).then_some((0xfe00_0000 | i as u32, anim))
        })
        .collect()
}

/// The doors of the playfield that open as a character comes up to them: every door that is not locked. A door's touch
/// (`Door_t`'s FUN_1007fccc) opens it when it is shut and not locked (bit 0x40 of its flags, vtable +0xfc; the flags are
/// stat 0, the door's own or its template's), by FUN_10080477 → FUN_10080319: the sound, the flag and the mesh's
/// animation, nothing told to the server. (A locked door's touch asks FUN_1007fad8 whether this character may pass: a
/// key, an owned building, the team's mission; those stay shut here until the server says they are open.) Only the
/// Whom-Pahs' doors were opened so before: a shop's doorways have doors with no mesh to be seen or used, so its rooms
/// could not be entered and were never shown.
pub(crate) fn approach_doors(db: &ResourceDatabase, playfield: u32) -> std::collections::HashSet<u8> {
    let Some(object) = db.get(Id { kind: mao_formats::dynels::KIND, instance: playfield }).ok().flatten() else { return Default::default() };
    let mut flags: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
    mao_formats::dynels::parse(&object)
        .into_iter()
        .filter(|d| d.kind == 0xc748)
        .filter(|d| {
            let template = *flags.entry(d.template).or_insert_with(|| db.get(Id { kind: mao_formats::item::TEMPLATE, instance: d.template }).ok().flatten().and_then(|x| mao_formats::item::Item::parse(&x)).and_then(|i| i.stat(0)).unwrap_or(0));
            !door_locked(d.stat(0).unwrap_or(template))
        })
        .map(|d| (d.instance >> 16) as u8)
        .collect()
}

/// Whether a door's flags (stat 0) say it is locked: bit 0x40 (`Door_t`'s vtable +0xfc, 0x10085635). (Stat 259's bit 0x40
/// is another thing: 13 doors of the game have it, against 684 that are locked by this one until the server says not.)
pub(crate) fn door_locked(flags: u32) -> bool {
    flags & 0x40 != 0
}

/// What the locked door's question reads of a door (`Door_t`'s FUN_1007fad8): its flags (stat 259: 0x10 nobody
/// passes, 0x20 an item with the door's key lets through, 1 the door's own requirements are asked), its exit (stat
/// 189: a door that has one lets everybody through), its key (stat 195, which the server's word on the door sets
/// too) and its building (stat 188, which an access card may name).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct DoorStats {
    pub flags: u32,
    pub exit: u32,
    pub key: u32,
    pub building: u32,
}

/// The stats of the playfield's built-in doors by their numbers: each door's own, else its template's.
pub(crate) fn door_stats(db: &ResourceDatabase, playfield: u32) -> std::collections::HashMap<u8, DoorStats> {
    let Some(object) = db.get(Id { kind: mao_formats::dynels::KIND, instance: playfield }).ok().flatten() else { return Default::default() };
    let mut templates: std::collections::HashMap<u32, Option<mao_formats::item::Item>> = std::collections::HashMap::new();
    mao_formats::dynels::parse(&object)
        .into_iter()
        .filter(|d| d.kind == 0xc748)
        .map(|d| {
            let template = templates.entry(d.template).or_insert_with(|| db.get(Id { kind: mao_formats::item::TEMPLATE, instance: d.template }).ok().flatten().and_then(|x| mao_formats::item::Item::parse(&x)));
            let stat = |k: u32| d.stat(k).or_else(|| template.as_ref().and_then(|t| t.stat(k))).unwrap_or(0);
            ((d.instance >> 16) as u8, DoorStats { flags: stat(259), exit: stat(189), key: stat(195), building: stat(188) })
        })
        .collect()
}

/// The playfield's built-in terminals, booths and signs (its dynel table, the doors left out: the server announces
/// those), for the mouse to pick: `(kind, instance, position, template, name)`, the name its item template's.
pub(crate) fn table_dynels(db: &ResourceDatabase, playfield: u32) -> Vec<(u32, u32, [f32; 3], u32, String)> {
    let Some(object) = db.get(Id { kind: mao_formats::dynels::KIND, instance: playfield }).ok().flatten() else { return Vec::new() };
    let mut names: std::collections::HashMap<u32, String> = std::collections::HashMap::new();
    mao_formats::dynels::parse(&object)
        .into_iter()
        .filter(|d| d.kind != 0xc748)
        .map(|d| {
            let name = names
                .entry(d.template)
                .or_insert_with(|| {
                    db.get(Id { kind: mao_formats::item::TEMPLATE, instance: d.template })
                        .ok()
                        .flatten()
                        .and_then(|data| mao_formats::item::Item::parse(&data))
                        .map_or_else(String::new, |i| i.name)
                })
                .clone();
            (d.kind, d.instance, d.position, d.template, name)
        })
        .collect()
}

/// The meshes of the playfield's built-in objects for the mouse, by the object's kind and instance: the mesh and what
/// takes the world (Z up) into the mesh's own space (`picking::Shape::Mesh`; the original casts the mouse's line against
/// the dynel's mesh, `VisualMesh_t::IsLineIntersecting`), and the key it is drawn by among the props, by which a moving
/// one's pose is found. Each mesh is read once.
pub(crate) fn table_pick_meshes(db: &ResourceDatabase, playfield: u32) -> std::collections::HashMap<(u32, u32), (std::sync::Arc<picking::PickMesh>, mao_formats::model::Matrix, u32)> {
    let Some(object) = db.get(Id { kind: mao_formats::dynels::KIND, instance: playfield }).ok().flatten() else { return Default::default() };
    let records = mao_formats::dynels::parse(&object);
    let mut read: std::collections::HashMap<u32, Option<std::sync::Arc<picking::PickMesh>>> = std::collections::HashMap::new();
    static_props(db, playfield)
        .into_iter()
        .filter_map(|(key, (mesh, position, rotation), _)| {
            let d = records.get((key & 0x00ff_ffff) as usize)?;
            let shape = read.entry(mesh).or_insert_with(|| pick_mesh(db, mesh)).clone()?;
            Some(((d.kind, d.instance), (shape, pick_to_mesh(position, rotation), key)))
        })
        .collect()
}

/// A model (`0xf6951`) as the mouse meets it (`picking::PickMesh`).
pub(crate) fn pick_mesh(db: &ResourceDatabase, mesh: u32) -> Option<std::sync::Arc<picking::PickMesh>> {
    Some(std::sync::Arc::new(picking::PickMesh::of(&load_model_dynel(db, Id { kind: 0xf6951, instance: mesh }).ok()?)))
}

/// What takes the world (Z up) into the own space of a model standing at `position` (the game's axes, Y up) turned by
/// `rotation`, as the props are drawn.
pub(crate) fn pick_to_mesh(position: [f32; 3], rotation: [f32; 4]) -> mao_formats::model::Matrix {
    let swap = [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0];
    picking::invert(&mao_formats::model::multiply(&mao_formats::model::trs_matrix(position, rotation, [1.0; 3]), &swap))
}

/// The kind of mission each of a playfield's mission terminals gives (`QuestOriginator_e`, the terminal's stat 490: its
/// record's own or its template's), by the terminal's number in the dynel table. 1 and 2 are the neutral terminals'
/// (one's own missions and a team's), 3 and 4 Omni-Tek's, 5 and 6 the clans' (`terminals`, an example in
/// mao-formats, counts them over the game: Old Athens' are 5 and 6).
pub(crate) fn mission_terminals(db: &ResourceDatabase, playfield: u32) -> std::collections::HashMap<u32, u8> {
    let Some(object) = db.get(Id { kind: mao_formats::dynels::KIND, instance: playfield }).ok().flatten() else { return Default::default() };
    let mut templates: std::collections::HashMap<u32, Option<u32>> = std::collections::HashMap::new();
    mao_formats::dynels::parse(&object)
        .into_iter()
        .filter(|d| d.kind == 0xdac1)
        .filter_map(|d| {
            let kind = d.stat(mission::ORIGINATOR_STAT).or_else(|| {
                *templates.entry(d.template).or_insert_with(|| db.get(Id { kind: mao_formats::item::TEMPLATE, instance: d.template }).ok().flatten().and_then(|data| mao_formats::item::Item::parse(&data)).and_then(|i| i.stat(mission::ORIGINATOR_STAT)))
            })?;
            Some((d.instance, kind as u8))
        })
        .collect()
}

/// The client window an item template's use opens: its use event's (0) spell 0xcf7b ("open a client window", Gamecode
/// FUN_100a9cf4: spell stat 39 the window, stat 117 1 to open it) as GUI.dll FUN_1002e2fe takes it: 0 the market's web page,
/// 3 the signup terminal, 4 and 5 the laser and air strike targets, 7 the mech choice, 8 the mail window.
pub(crate) fn client_window(db: &ResourceDatabase, template: u32) -> Option<i32> {
    let data = db.get(Id { kind: mao_formats::item::TEMPLATE, instance: template }).ok().flatten()?;
    mao_formats::spell::lists(&data)
        .into_iter()
        .filter(|(event, _)| *event == 0)
        .flat_map(|(_, spells)| spells)
        .find(|s| s.kind == 0xcf7b && s.stat(117) == 1)
        .map(|s| s.stat(39))
}

/// The playfield's built-in doors, terminals and the like (its dynel table) as instances of their models, for the offline views
/// (the live client draws them with the other machines).
pub(crate) fn add_static_props(db: &ResourceDatabase, playfield: u32, model: &mut Model) {
    let swap = [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0];
    let mut meshes: std::collections::HashMap<u32, Option<std::ops::Range<usize>>> = std::collections::HashMap::new();
    // MAO_PROP_YAW=<degrees>: an extra turn about the up axis on every table prop (to find a door's facing).
    let extra: f32 = std::env::var("MAO_PROP_YAW").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0f32).to_radians();
    for (_, (mesh, position, rotation), _) in static_props(db, playfield) {
        let rotation = if extra == 0.0 {
            rotation
        } else {
            // q_extra (about Y) * q
            let (s, c) = ((extra * 0.5).sin(), (extra * 0.5).cos());
            let [x, y, z, w] = rotation;
            [c * x + s * z, c * y + s * w, c * z - s * x, c * w - s * y]
        };
        let range = meshes
            .entry(mesh)
            .or_insert_with(|| {
                let m = load_model_dynel(db, Id { kind: 0xf6951, instance: mesh }).ok()?;
                let start = model.parts.len();
                model.parts.extend(m.parts);
                Some(start..model.parts.len())
            })
            .clone();
        let Some(range) = range else { continue };
        // MAO_DYNEL_CONJ=1: the record's quaternion conjugated (to test the sense of a door's turn).
        let rotation = if std::env::var_os("MAO_DYNEL_CONJ").is_some() { [-rotation[0], -rotation[1], -rotation[2], rotation[3]] } else { rotation };
        let place = model::multiply(&model::trs_matrix(position, rotation, [1.0; 3]), &swap);
        model.instances.extend(range.map(|i| (i, place)));
    }
}

/// The floors of an interior's rooms for the vehicle (game coordinates, Y-up), when the playfield is made of rooms.
pub(crate) fn room_floors(db: &ResourceDatabase, playfield: u32) -> Option<(Vec<[[f32; 3]; 3]>, Vec<[f32; 4]>)> {
    let rooms = load_rooms(db, playfield)?;
    let object = db.get(Id { kind: 0xf4249, instance: rooms.tilemap }).ok().flatten()?;
    let map = mao_formats::tilemap::parse_new(&object).ok()?;
    let grid = mao_formats::rooms::Grid::new(&map)?;
    Some((mao_formats::rooms::floor_triangles(&grid, &rooms), mao_formats::rooms::floor_cells(&grid, &rooms)))
}

/// The shell of an interior: its rooms' floors and walls as a model (Z-up), when the playfield is made of rooms.
pub(crate) fn load_room_shell(db: &ResourceDatabase, playfield: u32) -> Option<Model> {
    load_room_shell_parts(db, playfield).map(|(model, _)| model)
}

/// [`load_room_shell`] with the rooms behind it: the playfield's rooms, their grid and each room's range of the model's parts.
pub(crate) fn load_room_shell_parts(db: &ResourceDatabase, playfield: u32) -> Option<(Model, interior::Interior)> {
    let rooms = load_rooms(db, playfield)?;
    let object = db.get(Id { kind: 0xf4249, instance: rooms.tilemap }).ok().flatten()?;
    let map = mao_formats::tilemap::parse_new(&object).ok()?;
    let grid = mao_formats::rooms::Grid::new(&map)?;
    // (the textures' alpha is not transparency on a room: `VisualRoom_t::Init` makes its one material and turns that off,
    // `RMaterial_t::UseAlpha(0)`. Several wall textures carry an alpha channel all the same, the dark panels with the
    // lamps behind a shop's terminals among them: cut out by it, as they were, those walls were holes into the next room.)
    let material = mao_formats::model::Material { name: "room".into(), diffuse: [0.55, 0.52, 0.48], ambient: [0.55, 0.52, 0.48], opacity: 1.0, ignore_alpha: true, ..Default::default() };
    // The pieces (type 0xf695d) the rooms' cells take: their walls, corners and doorways.
    let mut pieces = std::collections::HashMap::new();
    for id in grid.pieces_needed(&rooms) {
        let Ok(Some(object)) = db.get(Id { kind: mao_formats::dungeon::PIECE, instance: id as u32 }) else {
            eprintln!("room piece {id} is missing from the database");
            continue;
        };
        match mao_formats::dungeon::parse_piece(&object) {
            Some(piece) => {
                pieces.insert(id, piece);
            }
            None => eprintln!("room piece {id} could not be read"),
        }
    }
    let (mut model, ranges) = mao_formats::rooms::model_by_room(&grid, &rooms, &material, &pieces);
    // The rooms' own water surfaces.
    let surfaces = mao_formats::liquid::surfaces(rooms.rooms.iter().flat_map(mao_formats::rooms::water));
    if !surfaces.is_empty() {
        let level = surfaces.iter().flat_map(|s| s.points.iter().map(|p| p[2])).fold(f32::MIN, f32::max);
        eprintln!("water: {} surfaces from the rooms (highest {level:.1})", surfaces.len());
        model.water = Some(mao_formats::model::Water { level, min: [0.0; 2], max: [0.0; 2], surfaces });
    }
    (!model.parts.is_empty()).then_some((model, interior::Interior { rooms, grid, parts: ranges }))
}

/// The playfield's static objects (its `.pf` statel file), as parts placed on
/// the ground. The world is Y-up, the viewer Z-up, so a statel's (x, y, z)
/// goes to (x, z, y).
/// Returns, for each prop part added, the instance of the mesh it came from.
pub(crate) fn add_props(game: &str, db: &ResourceDatabase, playfield: u32, model: &mut Model) -> std::collections::HashMap<usize, u32> {
    add_props_with(game, db, playfield, model, None)
}

/// The statels' effects of the playfield an offline picture is made of (`map`), for `MAO_STATEL_EFFECTS`.
pub(crate) static STATEL_EFFECTS: std::sync::Mutex<Vec<(mao_formats::attractors::Effect, crate::effects::Stand)>> = std::sync::Mutex::new(Vec::new());
/// The lamps of the playfield an offline picture is made of (`map`), for the client's own lighting.
pub(crate) static PREVIEW_LAMPS: std::sync::Mutex<Vec<mao_render::PointLight>> = std::sync::Mutex::new(Vec::new());

/// The effects the playfield's statels carry on their meshes' connectors (`mao_formats::attractors`: a campfire's fire,
/// a lamp's halo, a chimney's smoke): each with its place in the viewer's world (Z up) and its connector's axes there,
/// the connector's frame through the statel's placement as the parts go.
pub(crate) fn statel_effects(game: &str, db: &ResourceDatabase, playfield: u32) -> Vec<(mao_formats::attractors::Effect, crate::effects::Stand)> {
    // (the statels where the playfield's props stand: an interior's by its rooms, a generated building's by the rooms
    // it was built of. The original's effects hang on the mesh's connectors — `VisualMesh_t::GetEffectData`, Gamecode
    // FUN_1010ca78 — so they go where the room's copy of the statel goes, FUN_100ca6f8's `SetPos` / `SetRot`. Until
    // 2026-11-18 a generated building had none, and a shop's stood at their places inside the room's own frame.)
    let Some(statels) = placed_statels(game, db, playfield) else { return Vec::new() };
    let swap = [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0];
    // (each mesh's effects once: the connectors that name one, with their frames)
    let mut meshes: std::collections::HashMap<u32, Vec<(mao_formats::attractors::Effect, mao_formats::model::Matrix)>> = std::collections::HashMap::new();
    let mut out = Vec::new();
    for s in &statels {
        let effects = meshes.entry(s.mesh).or_insert_with(|| {
            let Some(object) = db.get(Id { kind: 0xf6951, instance: s.mesh }).ok().flatten() else { return Vec::new() };
            // (the prefix's bytes first: few meshes have any)
            if !object.windows(4).any(|w| w == b"eff_") {
                return Vec::new();
            }
            let Some(connectors) = mesh::parse(&object).ok().and_then(|m| model::connectors_placed(&m).ok()) else { return Vec::new() };
            connectors.into_iter().filter_map(|(name, frame)| Some((mao_formats::attractors::effect_of(&name)?, frame))).collect()
        });
        if effects.is_empty() {
            continue;
        }
        let place = model::multiply(&s.matrix(), &swap);
        for (effect, frame) in effects.iter() {
            let m = model::multiply(frame, &place);
            // (the connector's frame there, for the effects made in it: a chimney's smoke leaves along its −z. The
            // vents' steam is kept upright as it was, `effects::KEPT_STEAM`.)
            let kept = effect.id == crate::effects::KEPT_STEAM && std::env::var_os("MAO_STEAM_ORIGINAL").is_none();
            let axes = (!kept).then_some([[m[0], m[1], m[2]], [m[4], m[5], m[6]], [m[8], m[9], m[10]]]);
            out.push((*effect, crate::effects::Stand { at: [m[12], m[13], m[14]], axes }));
        }
    }
    out
}

/// A statel's part that moves (its mesh's animation turns it, hides it or scrolls its texture: a Whom-Pah's glowing
/// tower): drawn each frame at the time, [`net`]'s overlay, at the statel's place.
pub(crate) struct AnimatedPart {
    pub(crate) part: std::sync::Arc<(mao_formats::model::Part, mao_formats::model::Animated)>,
    pub(crate) place: mao_formats::model::Matrix,
}

/// [`add_props`], the parts that move left out of the model and given to `animated` instead (when there is one).
pub(crate) fn add_props_with(game: &str, db: &ResourceDatabase, playfield: u32, model: &mut Model, mut animated: Option<&mut Vec<AnimatedPart>>) -> std::collections::HashMap<usize, u32> {
    let mut part_mesh = std::collections::HashMap::new();
    let Some(statels) = placed_statels(game, db, playfield) else { return part_mesh };
    add_statels(db, model, &statels, &mut animated, &mut part_mesh);
    part_mesh
}

/// How a playfield's statel zones are laid out: a room playfield's (its definition has rooms: `RDBPlayfield_t::ReadBlob`
/// 0x1001c115 marks it +0x68 = 2 when the tile-map is not the playfield's own) are its rooms', read as
/// `n3StatelController_t::EnableRoomStatels` (0x10025ae8) has them read, with the definition's version; the others' are
/// the tile map's squares.
pub(crate) fn statel_layout(db: &ResourceDatabase, playfield: u32) -> mao_formats::statels::Layout {
    match db.get(Id { kind: mao_formats::rooms::KIND, instance: playfield }).ok().flatten() {
        Some(object) if matches!(mao_formats::rooms::parse(&object), Ok(Some(_))) => mao_formats::statels::Layout::Rooms { version: mao_formats::rooms::version(&object).unwrap_or(0) },
        _ => mao_formats::statels::Layout::Tiles,
    }
}

/// A playfield's statels where they stand: the playfield's own, and each zone's by its room.
fn placed_statels(game: &str, db: &ResourceDatabase, playfield: u32) -> Option<Vec<mao_formats::statels::Statel>> {
    let path = Path::new(game).join(format!("cd_image/data/statels/{playfield}.pf"));
    let file = mao_formats::files::read(&path).ok()?;
    let (mut statels, zone_lists) = mao_formats::statels::parse_zoned(&file, statel_layout(db, playfield)).ok()?;
    let (zones, failed) = (zone_lists.len(), zone_lists.iter().filter(|z| z.is_none()).count());
    if failed > 0 {
        eprintln!("{failed} of {zones} statel zones could not be read (their props are missing)");
    }
    // An instanced interior: each zone is a room, and its statels sit relative to the room's centre. (A generated building: each
    // room takes its template room's zone; the playfield's own statels belong to the template's layout, which is not there.)
    let rooms = load_rooms(db, playfield);
    let zone_lists = match generated_rooms(db, playfield) {
        Some((generated, sources)) => {
            statels.clear();
            for (room, &source) in generated.rooms.iter().zip(&sources) {
                for s in zone_lists.get(source).cloned().flatten().unwrap_or_default() {
                    let mut s = s;
                    (s.position, s.rotation) = mao_formats::rooms::place_statel(room, s.position, s.rotation);
                    statels.push(s);
                }
            }
            Vec::new()
        }
        None => zone_lists,
    };
    for (k, zone) in zone_lists.into_iter().enumerate() {
        for mut s in zone.into_iter().flatten() {
            if let Some(rooms) = &rooms {
                // (a zone without a room has nowhere to stand)
                let Some(room) = rooms.rooms.get(k) else { continue };
                (s.position, s.rotation) = mao_formats::rooms::place_statel(room, s.position, s.rotation);
            }
            statels.push(s);
        }
    }
    // (the playfield's own statels all stand, as n3StatelController_t::ReadGlobalData makes every one of them; those of a
    // room playfield that stand away from its rooms are drawn there too)
    Some(statels)
}

/// A statel's own textures put on its mesh: each `(material, texture)` of its extras' first mask replaces the texture of
/// that part (the original's `NewTextureData_t` stage, which counts the loaded mesh's simple meshes in order:
/// DisplaySystem FUN_10071064, `asyncmesh.rs` `apply_textures`) with that texture of type 0xf6954. A stand-in from a file
/// keeps its own picture: no texture of the database fits its layout.
fn dress_with_overrides(parts: &mut [mao_formats::model::Part], overrides: &[(u32, u32)]) {
    for (material, texture) in overrides {
        if let Some(part) = parts.get_mut(*material as usize).filter(|p| !meshswap::is_stand_in(&p.material)) {
            part.material.textures = vec![(0xf6954, *texture)];
        }
    }
}

/// [`add_props_with`]'s work on the placed statels.
fn add_statels(db: &ResourceDatabase, model: &mut Model, statels: &[mao_formats::statels::Statel], animated: &mut Option<&mut Vec<AnimatedPart>>, part_mesh: &mut std::collections::HashMap<usize, u32>) {
    // Each mesh's parts go in once; a statel is an instance of each.
    // (A statel may carry texture overrides for some of its mesh's materials: those get their own copy of the parts.)
    let mut meshes: std::collections::HashMap<(u32, Vec<(u32, u32)>), Option<std::ops::Range<usize>>> = std::collections::HashMap::new();
    // (and each mesh's moving parts, when they are drawn apart)
    let mut moving: std::collections::HashMap<(u32, Vec<(u32, u32)>), Vec<std::sync::Arc<(mao_formats::model::Part, mao_formats::model::Animated)>>> = std::collections::HashMap::new();
    let split = animated.is_some();
    let swap = [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0];
    // The ground itself is one instance of each of its parts.
    let ground = model.parts.len();
    model.instances.extend((0..ground).map(|i| (i, model::IDENTITY)));
    let mut placed = 0;
    if std::env::var_os("MAO_STATEL_BOUNDS").is_some() {
        let far = statels.iter().filter(|s| s.position[0].abs() > 600.0 || s.position[2].abs() > 600.0).count();
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for s in statels {
            for k in 0..3 {
                lo[k] = lo[k].min(s.position[k]);
                hi[k] = hi[k].max(s.position[k]);
            }
        }
        eprintln!("{} statels, x/y/z from {lo:?} to {hi:?}, {far} beyond 600", statels.len());
    }
    // MAO_NEAR=x,y,z,radius: the statels within that distance (to see what stands where the server announces a machine).
    if let Ok(v) = std::env::var("MAO_NEAR") {
        let n: Vec<f32> = v.split(',').filter_map(|t| t.trim().parse().ok()).collect();
        if let [x, y, z, r] = n[..] {
            let names: std::collections::HashMap<u32, String> = db
                .get(Id { kind: 0xf424a, instance: 1 })
                .ok()
                .flatten()
                .and_then(|o| mao_formats::instances::Instances::parse(&o).ok())
                .map(|index| index.iter().filter(|&(kind, _, _)| kind == 0xf6951).map(|(_, name, instance)| (instance, name.to_string())).collect())
                .unwrap_or_default();
            for s in statels {
                let d = ((s.position[0] - x).powi(2) + (s.position[1] - y).powi(2) + (s.position[2] - z).powi(2)).sqrt();
                if d < r {
                    eprintln!("near {d:.1}: mesh {} {:?} at {:?} rot {:?}", s.mesh, names.get(&s.mesh), s.position, s.rotation);
                }
            }
        }
    }
    // The plants are found by their mesh's file name.
    let plant_meshes: std::collections::HashSet<u32> = db
        .get(Id { kind: 0xf424a, instance: 1 })
        .ok()
        .flatten()
        .and_then(|o| mao_formats::instances::Instances::parse(&o).ok())
        .map(|index| index.iter().filter(|&(kind, name, _)| kind == 0xf6951 && model::is_foliage_name(name)).map(|(_, _, instance)| instance).collect())
        .unwrap_or_default();
    // Marker volumes (`primitive_*`: zone and trigger boxes, left in the data with a placeholder texture) are not drawn.
    let hidden: std::collections::HashSet<u32> = db
        .get(Id { kind: 0xf424a, instance: 1 })
        .ok()
        .flatten()
        .and_then(|o| mao_formats::instances::Instances::parse(&o).ok())
        .map(|index| index.iter().filter(|&(kind, name, _)| kind == 0xf6951 && name.to_lowercase().starts_with("primitive_")).map(|(_, _, instance)| instance).collect())
        .unwrap_or_default();
    let mut plants = 0usize;
    for s in statels {
        if hidden.contains(&s.mesh) && std::env::var_os("MAO_HIDE_PRIMITIVES").is_some() {
            continue;
        }
        // The extras of the first mask are the materials' textures (bit = the material's number).
        let overrides: Vec<(u32, u32)> = s.extras.iter().filter(|e| e.0 == 0).map(|e| (e.1, e.2)).collect();
        let range = meshes
            .entry((s.mesh, overrides.clone()))
            .or_insert_with(|| {
                let (mut m, anims) = if split { load_model_animated(db, Id { kind: 0xf6951, instance: s.mesh }).ok()? } else { (load_model(db, Id { kind: 0xf6951, instance: s.mesh }).ok()?, Vec::new()) };
                dress_with_overrides(&mut m.parts, &overrides);
                // (a plant's texture is cut out, see `Material::foliage`; it moves only by its mesh's own animation, as any mesh)
                if plant_meshes.contains(&s.mesh) {
                    plants += 1;
                    for part in &mut m.parts {
                        part.material.foliage = true;
                    }
                }
                // (the parts that move go apart, drawn each frame)
                if anims.iter().flatten().any(|a| a.moves()) {
                    let mut kept = Vec::new();
                    let mut apart = Vec::new();
                    for (part, anim) in m.parts.into_iter().zip(anims) {
                        match anim.filter(|a| a.moves()) {
                            Some(a) => apart.push(std::sync::Arc::new((part, a))),
                            None => kept.push(part),
                        }
                    }
                    m.parts = kept;
                    // MAO_ANIMATED=1: the statel meshes with moving parts (their animations' lengths and loop flags)
                    if std::env::var_os("MAO_ANIMATED").is_some() {
                        let info: Vec<String> = apart.iter().map(|a| format!("{}:{:.2}s{}", a.0.name, a.1.length(), if a.1.looped() { " loop" } else { "" })).collect();
                        eprintln!("animated mesh {} at {:?}: {}", s.mesh, s.position, info.join(", "));
                    }
                    moving.insert((s.mesh, overrides.clone()), apart);
                }
                let start = model.parts.len();
                model.parts.extend(m.parts);
                part_mesh.extend((start..model.parts.len()).map(|i| (i, s.mesh)));
                let full = start..model.parts.len();
                // The mesh's low-detail twin (type 0xf696a, the same instance), swapped in beyond a distance: its parts go in
                // uninstanced, drawn only in the full ones' place. The original's statel shows either mesh with the statel's
                // own textures (N3.dll FUN_100241ab: `SetMesh` of 0xf6951 or 0xf696a with the same list), so the twin wears
                // them too, by its own parts' numbers. Until 2026-12-06 it wore the file's: Inferno's cliffs and fences turned
                // into grey Nascense stone some eighty metres off, flat grey slabs over the dark rock (the user's "statics in
                // Inferno are incomplete").
                let low = load_model(db, Id { kind: 0xf696a, instance: s.mesh }).ok().filter(|m| !m.parts.is_empty()).map(|mut m| {
                    dress_with_overrides(&mut m.parts, &overrides);
                    if plant_meshes.contains(&s.mesh) {
                        for part in &mut m.parts {
                            part.material.foliage = true;
                        }
                    }
                    let low_start = model.parts.len();
                    model.parts.extend(m.parts);
                    low_start..model.parts.len()
                });
                model.lod_groups.push((full.clone(), low));
                Some(full)
            })
            .clone();
        let Some(range) = range else { continue };
        let place = model::multiply(&s.matrix(), &swap);
        model.instances.extend(range.map(|i| (i, place)));
        if let (Some(list), Some(parts)) = (animated.as_deref_mut(), moving.get(&(s.mesh, overrides))) {
            list.extend(parts.iter().map(|p| AnimatedPart { part: p.clone(), place }));
        }
        placed += 1;
    }
    eprintln!("{placed} of {} statels placed ({} meshes, {plants} of them plants)", statels.len(), meshes.keys().map(|k| k.0).collect::<std::collections::HashSet<_>>().len());
}

/// Where the whompah booths stand in a playfield (x, height, z as the statels
/// give them): the statels of the booth mesh `whompa_entrance_default`.
pub(crate) fn whompah_booths(game: &str, db: &ResourceDatabase, playfield: u32) -> Vec<[f32; 3]> {
    let booth_meshes: std::collections::HashSet<u32> = db
        .get(Id { kind: 0xf424a, instance: 1 })
        .ok()
        .flatten()
        .and_then(|o| mao_formats::instances::Instances::parse(&o).ok())
        .map(|index| index.iter().filter(|&(kind, name, _)| kind == 0xf6951 && name == "whompa_entrance_default.abiff").map(|(_, _, instance)| instance).collect())
        .unwrap_or_default();
    let path = Path::new(game).join(format!("cd_image/data/statels/{playfield}.pf"));
    let Ok(file) = mao_formats::files::read(&path) else { return Vec::new() };
    let Ok(statels) = mao_formats::statels::parse_as(&file, statel_layout(db, playfield)) else { return Vec::new() };
    statels.iter().filter(|s| booth_meshes.contains(&s.mesh)).map(|s| s.position).collect()
}

/// The door blockers of an interior (the statels that stand in its doorway), x, height, z.
pub(crate) fn door_markers(game: &str, db: &ResourceDatabase, playfield: u32) -> Vec<[f32; 3]> {
    let meshes: std::collections::HashSet<u32> = db
        .get(Id { kind: 0xf424a, instance: 1 })
        .ok()
        .flatten()
        .and_then(|o| mao_formats::instances::Instances::parse(&o).ok())
        .map(|index| index.iter().filter(|&(kind, name, _)| kind == 0xf6951 && name == "door_blocker.abiff").map(|(_, _, instance)| instance).collect())
        .unwrap_or_default();
    let Ok(file) = mao_formats::files::read(Path::new(game).join(format!("cd_image/data/statels/{playfield}.pf"))) else { return Vec::new() };
    let Ok(statels) = mao_formats::statels::parse_as(&file, statel_layout(db, playfield)) else { return Vec::new() };
    statels.iter().filter(|s| meshes.contains(&s.mesh)).map(|s| s.position).collect()
}

/// A playfield by number (decimal, or hex with `0x`) or by part of its name.
fn find_playfield(db: &ResourceDatabase, text: &str) -> Result<u32, String> {
    if let Some(n) = playfield_number(text) {
        return Ok(n);
    }
    let wanted = text.to_lowercase();
    let matches: Vec<_> = mao_formats::playfield::all(db).into_iter().filter(|p| p.name.to_lowercase().contains(&wanted)).collect();
    if let Some(exact) = matches.iter().find(|p| p.name.trim().to_lowercase() == wanted) {
        return Ok(exact.number);
    }
    match matches.as_slice() {
        [one] => Ok(one.number),
        [] => Err(format!("no playfield matches {text:?} (try `list`)")),
        many => Err(format!("{text:?} matches {}: {}", many.len(), many.iter().take(8).map(|p| format!("{} {}", p.number, p.name)).collect::<Vec<_>>().join(", "))),
    }
}

fn list(db: &ResourceDatabase, filter: Option<&str>) {
    let wanted = filter.map(str::to_lowercase);
    for p in mao_formats::playfield::all(db) {
        if wanted.as_ref().is_some_and(|w| !p.name.to_lowercase().contains(w)) {
            continue;
        }
        let kind = match db.get(Id { kind: 0xf4249, instance: p.number }).ok().flatten() {
            _ if load_rooms(db, p.number).is_some() => "rooms (an interior or dungeon)",
            Some(o) if o.get(12..16) == Some(b"CHGA") => "ground",
            Some(_) => "other ground layout (not drawn yet)",
            None => "no ground",
        };
        println!("{:>6} {} [{kind}]", p.number, p.name);
    }
}

fn run(args: &[String]) -> Result<(), String> {
    // No arguments, or `launch` alone: the launcher with the game folder its settings keep (or one of the usual places).
    if args.is_empty() || matches!(args, [word] if word == "launch") {
        return launchwindow::run(None);
    }
    // `install <folder>`, `patch <folder>`: the game's files from Funcom's servers (installcmd.rs).
    if let Some(result) = installcmd::run(args) {
        return result;
    }
    // `prefs-import [folder]`: the original client's preferences brought over (prefsimport.rs).
    if let [word, rest @ ..] = args {
        if word == "prefs-import" {
            return prefsimport::run(rest);
        }
        // `settings-folder [folder | --home]`, `backup [file]`, `restore <file>`: the settings moved to a folder of
        // the player's choosing, and their backups (settingsfolder.rs).
        if ["settings-folder", "backup", "restore"].contains(&word.as_str()) {
            return settingsfolder::run(word, rest);
        }
    }
    // `controller [seconds]`: what the client reads of a controller, said as it changes (gamepad.rs).
    if let [word, rest @ ..] = args {
        if word == "controller" {
            return gamepad::watch(rest.first().and_then(|s| s.parse().ok()).unwrap_or(20.0));
        }
    }
    if let [word, rest @ ..] = args {
        if word == "net" {
            return net::run(rest);
        }
    }
    // `ldb-text <game> <category> <name or number>...`: the game's texts by the names (or the keys) the original asks
    // for them with.
    if let [word, game, category, names @ ..] = args {
        if word == "ldb-text" {
            let category: i32 = category.parse().map_err(|_| format!("not a category: {category}"))?;
            let data = mao_formats::files::read(Path::new(game).join("cd_image/text/text.mdb")).map_err(|e| e.to_string())?;
            let texts = mao_formats::ldb::Texts::parse(&data).ok_or("text.mdb is not read")?;
            for name in names {
                let text = name.parse::<i32>().ok().and_then(|key| texts.get(category, key)).or_else(|| texts.named(category, name));
                println!("{name}: {text:?}");
            }
            return Ok(());
        }
    }
    // `rooms-verify <game>`: of the machines, terminals and doors built into the room playfields, how many stand over a floor cell of
    // a room as placed, and how many would if the turn went the other way (per number of quarter turns).
    if let [game, word] = args {
        if word == "rooms-verify" {
            let db = ResourceDatabase::open_game(Path::new(game)).map_err(|e| e.to_string())?;
            let mut tally = [[(0u32, 0u32, 0u32); 4]; 1];
            for p in mao_formats::playfield::all(&db) {
                let Some(rooms) = load_rooms(&db, p.number) else { continue };
                let Some(map) = db.get(Id { kind: 0xf4249, instance: rooms.tilemap }).ok().flatten().and_then(|o| mao_formats::tilemap::parse_new(&o).ok()) else { continue };
                let Some(grid) = mao_formats::rooms::Grid::new(&map) else { continue };
                let Some(table) = db.get(Id { kind: mao_formats::dynels::KIND, instance: p.number }).ok().flatten() else { continue };
                for d in mao_formats::dynels::parse(&table).into_iter().filter(|d| d.kind != 0xc748) {
                    // the room it belongs to: the one whose centre is nearest
                    let Some(room) = rooms.rooms.iter().min_by(|a, b| {
                        let da = (a.position[0] - d.position[0]).powi(2) + (a.position[2] - d.position[2]).powi(2);
                        let db_ = (b.position[0] - d.position[0]).powi(2) + (b.position[2] - d.position[2]).powi(2);
                        da.total_cmp(&db_)
                    }) else { continue };
                    let t = &mut tally[0][room.turn() as usize];
                    t.0 += 1;
                    t.1 += mao_formats::rooms::covers(&grid, room, d.position[0], d.position[2], false) as u32;
                    t.2 += mao_formats::rooms::covers(&grid, room, d.position[0], d.position[2], true) as u32;
                }
            }
            for (turn, (n, a, b)) in tally[0].iter().enumerate() {
                println!("{turn} quarter turns: {n} things, {a} on floor as placed, {b} on floor turned the other way");
            }
            return Ok(());
        }
    }
    // `<game> web store|market|rewards|service`: the in-game web page alone in a window (`browser::test_window`).
    #[cfg(any(windows, target_os = "macos"))]
    if let [_, word, which] = args {
        if word == "web" {
            return browser::test_window(match which.as_str() {
                "market" => browser::Mode::Market,
                "rewards" => browser::Mode::DailyRewards,
                "service" => browser::Mode::Petition,
                _ => browser::Mode::ItemStore,
            });
        }
    }
    // `statel-effects <game> <playfield>`: the effects the playfield's statels carry on their connectors, by template: how
    // many places, whether the effects' file has the template and of what kind, and the first place (viewer's world).
    if let [game, word, playfield] = args {
        if word == "statel-effects" {
            let db = ResourceDatabase::open_game(Path::new(game)).map_err(|e| e.to_string())?;
            let number = find_playfield(&db, playfield)?;
            let gfx = mao_formats::files::read(Path::new(game).join("Setupf").join("gfxtweak.bin")).ok().and_then(|d| mao_formats::gfx::Gfx::parse(&d).ok());
            let mut by_id: std::collections::BTreeMap<i32, Vec<[f32; 3]>> = std::collections::BTreeMap::new();
            // (MAO_GENERATED=<a playfield message's data in hex>: the generated building it describes, as `map` takes it)
            if let Ok(hex) = std::env::var("MAO_GENERATED") {
                let data: Vec<u8> = (0..hex.len() / 2).filter_map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok()).collect();
                set_generated(mao_net::n3::Message { kind: mao_net::n3::PLAYFIELD, identity: (0x9c50, 0), data }.generated());
            }
            let effects = statel_effects(game, &db, number);
            for (e, at) in &effects {
                by_id.entry(e.id).or_default().push(at.at);
            }
            for (id, places) in &by_id {
                let kind = gfx.as_ref().and_then(|g| g.visual(*id)).map(|v| format!("{v:?}").chars().take_while(|c| c.is_alphanumeric()).collect::<String>());
                let own = effects.iter().filter(|(e, _)| e.id == *id && (e.colour.is_some() || e.radius.is_some())).count();
                println!("effect {id} ({id:#x}): {} places ({own} with a colour or size of their own), template {:?}, first at {:.1?}", places.len(), kind, places[0]);
            }
            println!("{} effects, {} with a colour or a radius of their own", effects.len(), effects.iter().filter(|(e, _)| e.colour.is_some() || e.radius.is_some()).count());
            // (MAO_EFFECT_PLACES=1: every place, with the colour and radius its connector's name gives)
            if std::env::var("MAO_EFFECT_PLACES").is_ok() {
                for (e, at) in &effects {
                    println!("  {} at {:.1?} colour {:.3?} radius {:?}", e.id, at, e.colour, e.radius);
                }
            }
            return Ok(());
        }
    }
    // `dynels <game> <playfield> <kind hex>`: the built-in things of one identity type in a playfield.
    if let [game, word, playfield, kind] = args {
        if word == "dynels" {
            let db = ResourceDatabase::open_game(Path::new(game)).map_err(|e| e.to_string())?;
            let number: u32 = playfield.parse().map_err(|_| "bad playfield")?;
            let kind = u32::from_str_radix(kind.trim_start_matches("0x"), 16).map_err(|e| e.to_string())?;
            let table = db.get(Id { kind: mao_formats::dynels::KIND, instance: number }).ok().flatten().ok_or("no dynel table")?;
            for d in mao_formats::dynels::parse(&table).into_iter().filter(|d| d.kind == kind) {
                println!("{:#x}:{:#x} at ({:.1}, {:.1}, {:.1}) rot xyzw {:.3?} template {:#x} mesh {:x?} tail {:x?}", d.kind, d.instance, d.position[0], d.position[1], d.position[2], d.rotation, d.template, d.stat(12), d.tail);
            }
            return Ok(());
        }
    }
    // `attractors <game> <breed> <sex>`: the attachment points of a character's body (where heads, helmets and weapons go).
    if let [game, word, breed, sex] = args {
        if word == "attractors" {
            let db = ResourceDatabase::open_game(Path::new(game)).map_err(|e| e.to_string())?;
            let index = mao_formats::instances::Instances::parse(&db.get(Id { kind: 0xf424a, instance: 1 }).map_err(|e| e.to_string())?.ok_or("no index")?).map_err(|e| e.to_string())?;
            let (body_name, _) = mao_formats::appearance::player_meshes(breed.parse().map_err(|_| "breed")?, sex.parse().map_err(|_| "sex")?).ok_or("no such body")?;
            let instance = index.find(0xf6952, body_name).ok_or("body not found")?;
            let body = mao_formats::catmesh::parse(&db.get(Id { kind: 0xf6952, instance }).map_err(|e| e.to_string())?.ok_or("empty")?).map_err(|e| e.to_string())?;
            for g in &body.groups {
                for a in &g.attractors {
                    println!("{:<28} bone {:>3}  pos {:.2?}  quat {:.2?} scale {:.2}", a.name, a.extra, &a.values[0..3], &a.values[3..7], a.values[7]);
                }
            }
            // (and the bones, which the nano effects attach to by name: `Bip01 Head_ac` and the like)
            for (i, b) in body.bones.iter().enumerate() {
                println!("bone {i:>3} {:<28} children {:?}", b.name, b.children);
            }
            return Ok(());
        }
    }
    // `spell-scan <game> <spell type hex> [count]`: the nano programs with a spell of that type, with the words that follow it.
    if let [game, word, spell, rest @ ..] = args {
        if word == "spell-scan" {
            let db = ResourceDatabase::open_game(Path::new(game)).map_err(|e| e.to_string())?;
            let wanted = u32::from_str_radix(spell.trim_start_matches("0x"), 16).map_err(|_| "bad spell type")?;
            let limit: usize = rest.first().and_then(|n| n.parse().ok()).unwrap_or(20);
            let mut found = 0;
            for id in db.ids().map_err(|e| e.to_string())?.filter_map(Result::ok).filter(|i| i.kind == 0xfde85 || i.kind == mao_formats::item::TEMPLATE) {
                let Some(data) = db.get(id).ok().flatten() else { continue };
                let word = |at: usize| u32::from_le_bytes(data[at..at + 4].try_into().unwrap());
                let mut at = 0;
                while at + 64 <= data.len() {
                    if word(at) == wanted && word(at + 4) == 0 && word(at + 8) == 4 && word(at + 12) < 8 {
                        let name = mao_formats::item::Item::parse(&data).map_or_else(String::new, |t| t.name);
                        if std::env::var("NAME").is_ok_and(|n| !name.to_lowercase().contains(&n.to_lowercase())) {
                            at += 1;
                            continue;
                        }
                        let words: Vec<u32> = (0..14).map(|k| word(at + 4 * k)).collect();
                        println!("{:#x} {name}: {words:x?}", id.instance);
                        found += 1;
                        break;
                    }
                    at += 1;
                }
                if found >= limit {
                    break;
                }
            }
            return Ok(());
        }
    }
    // `template <game> <hex id>...`: an item template's name and every stat it stores (doors, terminals, items).
    if let [game, word, ids @ ..] = args {
        if word == "template" && !ids.is_empty() {
            let db = ResourceDatabase::open_game(Path::new(game)).map_err(|e| e.to_string())?;
            for id in ids {
                let n = u32::from_str_radix(id.trim_start_matches("0x"), 16).map_err(|e| e.to_string())?;
                match db.get(Id { kind: mao_formats::item::TEMPLATE, instance: n }).ok().flatten().and_then(|d| mao_formats::item::Item::parse(&d)) {
                    Some(t) => println!("{n:#x} {:?}: {}", t.name, t.stats.iter().map(|(s, v)| format!("{s}={v:#x}")).collect::<Vec<_>>().join(" ")),
                    None => println!("{n:#x}: no template"),
                }
            }
            return Ok(());
        }
    }
    // `nano-line <game> <stat> <value> [count]`: the nano programs whose stat has that value, with the spell types in their templates.
    if let [game, word, stat, value, rest @ ..] = args {
        if word == "nano-line" {
            let db = ResourceDatabase::open_game(Path::new(game)).map_err(|e| e.to_string())?;
            let (stat, value): (u32, u32) = (stat.parse().map_err(|_| "bad stat")?, value.parse().map_err(|_| "bad value")?);
            let limit: usize = rest.first().and_then(|n| n.parse().ok()).unwrap_or(10);
            let mut found = 0;
            for id in db.ids().map_err(|e| e.to_string())?.filter_map(Result::ok).filter(|i| i.kind == 0xfde85) {
                let Some(data) = db.get(id).ok().flatten() else { continue };
                let Some(t) = mao_formats::item::Item::parse(&data) else { continue };
                if value != u32::MAX && t.stat(stat) != Some(value) {
                    continue;
                }
                if value == u32::MAX && t.stat(stat).is_none() {
                    continue;
                }
                let word = |at: usize| u32::from_le_bytes(data[at..at + 4].try_into().unwrap());
                let mut spells = Vec::new();
                for at in 0..data.len().saturating_sub(40) {
                    if (0xcf00..0xd100).contains(&word(at)) && word(at + 4) == 0 && word(at + 8) == 4 && word(at + 12) < 4 {
                        let n = word(at + 12) as usize;
                        let tail = at + 16 + 12 * n;
                        if tail + 28 <= data.len() && word(tail) == 1 && word(tail + 12) == 9 {
                            spells.push(format!("{:x}({:x?})", word(at), (0..4).map(|k| word(tail + 16 + 4 * k)).collect::<Vec<_>>()));
                        }
                    }
                }
                if std::env::var_os("STATS").is_some() {
                    let wanted = [428u32, 366, 361, 414, 413, 419, 460, 461, 462, 378, 377, 376, 270, 269, 272, 271, 183, 291];
                    let all = std::env::var_os("ALL").is_some();
                    println!("{:#x} {} {:?}", id.instance, t.name, t.stats.iter().filter(|s| all || wanted.contains(&s.0)).collect::<Vec<_>>());
                    found += 1;
                    if found >= limit {
                        break;
                    }
                    continue;
                }
                println!("{:#x} {}: {}", id.instance, t.name, spells.join(" "));
                found += 1;
                if found >= limit {
                    break;
                }
            }
            return Ok(());
        }
    }
    // `creature <game> <npc template hex> <out.png>`: a creature the way the world draws it.
    if let [game, word, template, out] = args {
        if word == "creature" {
            let db = Arc::new(ResourceDatabase::open_game(Path::new(game)).map_err(|e| e.to_string())?);
            return net::creature_preview(db, number(template).ok_or("bad template")?, out);
        }
    }
    // `ride <game> <breed> <sex> <nano program> <out.png>`: a character of that breed and sex on the vehicle the program (decimal,
    // such as 270431) puts it on; with `MAO_AURA=<the program's running effect, stat 413> MAO_GFX=<gfxtweak.bin>` its effect meshes
    // at the body's attractors too (`MAO_ACTION=walk|run|left|right` for another animation, `MAO_AURA_TIME` for the moment).
    if let [game, word, breed, sex, nano, out] = args {
        if word == "ride" {
            let db = Arc::new(ResourceDatabase::open_game(Path::new(game)).map_err(|e| e.to_string())?);
            return net::ride_preview(db, breed.parse().map_err(|_| "bad breed")?, sex.parse().map_err(|_| "bad sex")?, nano.parse().map_err(|_| "bad program")?, out);
        }
    }
    // `instance-name <game> <instance hex>...`: the names the instance index gives to those instances, with their types.
    if let [game, word, wanted @ ..] = args {
        if word == "instance-name" {
            let db = ResourceDatabase::open_game(Path::new(game)).map_err(|e| e.to_string())?;
            let index = mao_formats::instances::Instances::parse(&db.get(Id { kind: 0xf424a, instance: 1 }).map_err(|e| e.to_string())?.ok_or("no index")?).map_err(|e| e.to_string())?;
            let wanted: Vec<u32> = wanted.iter().filter_map(|w| number(w)).collect();
            let text = std::env::var("NAME").ok().map(|n| n.to_lowercase());
            for (kind, name, instance) in index.iter() {
                if wanted.contains(&instance) || text.as_ref().is_some_and(|t| name.to_lowercase().contains(t) && std::env::var("KIND").map_or(true, |k| k.eq_ignore_ascii_case(&format!("{kind:#x}")))) {
                    println!("{instance:#x} {kind:#x} {name}");
                }
            }
            return Ok(());
        }
    }
    // `morph-check <game>`: the animations of the creature each polymorph program turns its target into.
    if let [game, word] = args {
        if word == "morph-check" {
            let db = ResourceDatabase::open_game(Path::new(game)).map_err(|e| e.to_string())?;
            for id in db.ids().map_err(|e| e.to_string())?.filter_map(Result::ok).filter(|i| i.kind == 0xfde85) {
                let Some(data) = db.get(id).ok().flatten() else { continue };
                let Some(t) = mao_formats::item::Item::parse(&data).filter(|t| t.stat(75) == Some(mao_formats::item::POLYMORPH_STRAIN)) else { continue };
                let Some(creature) = mao_formats::item::polymorph_template(&data) else { continue };
                let template = db.get(Id { kind: mao_formats::npc::TEMPLATE, instance: creature }).ok().flatten().and_then(|d| mao_formats::npc::Template::parse(&d));
                println!("{:#x} {:<34} creature {creature:#x}: {}", id.instance, t.name, template.map_or("no template".to_string(), |t| format!("mesh {:?} animations {:?}", t.mesh, t.animations.iter().filter(|a| [100, 101, 120, 127].contains(&a.0)).collect::<Vec<_>>())));
            }
            return Ok(());
        }
    }
    // `npc-words <game> <npc template hex>`: the words of a creature's template record, to read its stats.
    if let [game, word, template] = args {
        if word == "npc-words" {
            let db = ResourceDatabase::open_game(Path::new(game)).map_err(|e| e.to_string())?;
            let data = db.get(Id { kind: mao_formats::npc::TEMPLATE, instance: number(template).ok_or("bad template")? }).map_err(|e| e.to_string())?.ok_or("no such template")?;
            let words: Vec<u32> = data.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
            println!("{words:?}");
            return Ok(());
        }
    }
    // `gfx <game> <effect id>...`: an effect template and everything it refers to (the nano effects of `Setupf/gfxtweak.bin`).
    if let [game, word, ids @ ..] = args {
        if word == "gfx" && !ids.is_empty() {
            let data = std::fs::read(Path::new(game).join("Setupf").join("gfxtweak.bin")).map_err(|e| e.to_string())?;
            let gfx = mao_formats::gfx::Gfx::parse(&data).map_err(|e| e.to_string())?;
            for id in ids {
                let id: i32 = id.parse().map_err(|_| "bad effect id")?;
                for r in gfx.tree(id) {
                    let cells: Vec<String> = r
                        .payload
                        .iter()
                        .map(|&w| if w >= 100 && gfx.get(w).is_some() && w != r.id { format!(">{w}") } else if w.unsigned_abs() > 1 << 20 && f32::from_bits(w as u32).abs() > 1e-5 && f32::from_bits(w as u32).abs() < 1e6 { format!("{:.3}", f32::from_bits(w as u32)) } else { w.to_string() })
                        .collect();
                    println!("{} kind {} [{}]", r.id, r.kind, cells.join(" "));
                }
                println!();
            }
            return Ok(());
        }
    }
    // `char-anim-sets <game>`: every character animation set (type 0xfde97): its instance, its name and its (action, animations).
    if let [game, word] = args {
        if word == "char-anim-sets" {
            let db = ResourceDatabase::open_game(Path::new(game)).map_err(|e| e.to_string())?;
            for id in db.ids().map_err(|e| e.to_string())?.filter_map(Result::ok).filter(|i| i.kind == 0xfde97) {
                let Some(data) = db.get(id).ok().flatten() else { continue };
                let words: Vec<u32> = data.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
                let name = data.rsplit(|&b| b == 0).nth(1).map(|n| String::from_utf8_lossy(n).into_owned()).unwrap_or_default();
                println!("{} {:?} {}", id.instance, name, words.iter().map(|w| format!("{w:x}")).collect::<Vec<_>>().join(" "));
            }
            return Ok(());
        }
    }
    // `anim-sets <game>`: every item template's animation sets (chunk 20), with its name and its AnimSet stat (353).
    if let [game, word] = args {
        if word == "anim-sets" {
            let db = ResourceDatabase::open_game(Path::new(game)).map_err(|e| e.to_string())?;
            for id in db.ids().map_err(|e| e.to_string())?.filter_map(Result::ok).filter(|i| i.kind == mao_formats::item::TEMPLATE) {
                let Some(data) = db.get(id).ok().flatten() else { continue };
                let sets = mao_formats::item::anim_sets(&data);
                if sets.is_empty() {
                    continue;
                }
                let item = mao_formats::item::Item::parse(&data);
                let name = item.as_ref().map(|i| i.name.clone()).unwrap_or_default();
                let set = item.as_ref().and_then(|i| i.stat(353));
                let cells: Vec<String> = sets.iter().map(|(class, values)| format!("{class}:{}", values.iter().map(|v| format!("{v:08x}")).collect::<Vec<_>>().join(","))).collect();
                println!("{} {:?} animset={:?} {}", id.instance, name, set, cells.join(" "));
            }
            return Ok(());
        }
    }
    // `record <game> <type> <instance> <out>`: one resource's bytes as stored, to a file (the type in hex, the instance in decimal or
    // `0x` hex).
    if let [game, word, kind, instance, out] = args {
        if word == "record" {
            let db = ResourceDatabase::open_game(Path::new(game)).map_err(|e| e.to_string())?;
            let id = Id { kind: number(kind).ok_or("bad type")?, instance: playfield_number(instance).ok_or("bad instance")? };
            let data = db.get(id).map_err(|e| e.to_string())?.ok_or("no such resource")?;
            std::fs::write(out, &data).map_err(|e| e.to_string())?;
            println!("{} bytes", data.len());
            return Ok(());
        }
    }
    // `gunshot <game> <breed> <sex> <weapon template hex> <mesh> <out.png>`: a character firing that weapon, its mesh in the
    // hand, at the attack's fire note, with the round of `MAO_GUNSHOT=<stat 420 kind>[,miss|crit]` (`MAO_GUNSHOT_TO=x,y,z` for
    // the target's feet, Z up; `MAO_AURA_TIME` for the round's age; `MAO_GUNSHOT_HAND=left`; `MAO_GUNSHOT_NANO=<stat 436>`
    // for a nano deck's cast in that damage type's colour; `MAO_GUNSHOT_WARM=<seconds>` stands the body in its fighting
    // stance that long first, as one who attacks has; `MAO_STACK_TRACE` prints the body's bones and, each frame, the hands'
    // places and the animations playing with the layers each plays).
    if let [game, word, breed, sex, weapon, mesh, out] = args {
        if word == "gunshot" {
            let db = Arc::new(ResourceDatabase::open_game(Path::new(game)).map_err(|e| e.to_string())?);
            return net::gunshot_preview(db, breed.parse().map_err(|_| "bad breed")?, sex.parse().map_err(|_| "bad sex")?, number(weapon).ok_or("bad weapon")?, mesh.parse().map_err(|_| "bad mesh")?, out);
        }
    }
    // `guns <game> [text]`: the weapons that fire rounds (`gunfire`) by their ammunition kind (stat 420), and how many of
    // the meshes the name index calls weapons carry a fire point (`net::fire_point`); with a text, the guns whose names hold it.
    if let [game, word, rest @ ..] = args {
        if word == "guns" && rest.len() <= 1 {
            let db = ResourceDatabase::open_game(Path::new(game)).map_err(|e| e.to_string())?;
            let wanted = rest.first().map(|t| t.to_lowercase());
            let mut kinds: std::collections::BTreeMap<i64, usize> = Default::default();
            for id in db.ids().map_err(|e| e.to_string())?.filter_map(Result::ok).filter(|i| i.kind == mao_formats::item::TEMPLATE) {
                let Some(item) = db.get(id).ok().flatten().and_then(|d| mao_formats::item::Item::parse(&d)) else { continue };
                let Some(kind) = item.stat(420).map(|k| k as i32 as i64).filter(|&k| item.stat(76) == Some(1) && gunfire::Ammo::of(k).is_some()) else { continue };
                *kinds.entry(kind).or_default() += 1;
                if wanted.as_ref().is_some_and(|w| item.name.to_lowercase().contains(w)) {
                    // (`MAO_GUNS_SKILLS`: with the skills it attacks with, list 12, and its damage type)
                    if std::env::var_os("MAO_GUNS_SKILLS").is_some() {
                        let skills: Vec<_> = db.get(id).ok().flatten().map(|d| mao_formats::item::skill_lists(&d)).unwrap_or_default().into_iter().filter(|l| l.0 == 12).flat_map(|l| l.1).collect();
                        println!("{:#x} kind {kind} {} skills {skills:?} damage {:?} set {:?}", id.instance, item.name, item.stat(436), item.stat(353));
                        continue;
                    }
                    println!("{:#x} kind {kind} {}", id.instance, item.name);
                }
            }
            for (kind, n) in kinds {
                println!("{kind:>2} {:?}: {n} weapons", gunfire::Ammo::of(kind));
            }
            // (`MAO_GUNS_CAPTURES=<folder of captures>`: the natural weapons the captured creatures were announced with, by
            // the look their damage type gives a round, with a few creatures of each; and the same count over every
            // natural weapon of the game, the templates named `..._001` and the like without an ammunition kind)
            if let Some(dir) = std::env::var_os("MAO_GUNS_CAPTURES") {
                let look = |template: u32| {
                    let item = db.get(Id { kind: mao_formats::item::TEMPLATE, instance: template }).ok().flatten().and_then(|d| mao_formats::item::Item::parse(&d))?;
                    Some((gunfire::Ammo::of_damage(item.stat(436)? as i32 as i64), item.name))
                };
                let mut seen: std::collections::BTreeMap<String, (usize, Vec<String>)> = Default::default();
                let mut creatures: std::collections::BTreeSet<String> = Default::default();
                for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                    let Ok(text) = std::fs::read_to_string(entry.path().join("dump.txt")) else { continue };
                    for line in text.lines().filter(|l| l.contains(" kind 271b3a6b ") && l.contains("bytes: ")) {
                        let h = line.rsplit("bytes: ").next().unwrap_or("").trim();
                        let data: Vec<u8> = (0..h.len() / 2).filter_map(|i| u8::from_str_radix(h.get(2 * i..2 * i + 2)?, 16).ok()).collect();
                        let Some(info) = (mao_net::n3::Message { kind: mao_net::n3::ENTITY_INFO, identity: (mao_net::n3::CHARACTER, 1), data }).entity_info() else { continue };
                        if info.natural_weapons.is_empty() || !creatures.insert(info.name.clone()) {
                            continue;
                        }
                        for &(low, ..) in &info.natural_weapons {
                            let Some((ammo, weapon)) = look(low) else { continue };
                            let e = seen.entry(format!("{ammo:?}")).or_default();
                            e.0 += 1;
                            if e.1.len() < 10 {
                                e.1.push(format!("{} ({weapon})", info.name));
                            }
                        }
                    }
                }
                println!("{} kinds of creature with natural weapons in the captures", creatures.len());
                for (ammo, (n, names)) in seen {
                    println!("captured {ammo}: {n}: {}", names.join("; "));
                }
                let mut all: std::collections::BTreeMap<String, usize> = Default::default();
                for id in db.ids().map_err(|e| e.to_string())?.filter_map(Result::ok).filter(|i| i.kind == mao_formats::item::TEMPLATE) {
                    let Some(item) = db.get(id).ok().flatten().and_then(|d| mao_formats::item::Item::parse(&d)) else { continue };
                    if item.stat(76) == Some(1) && item.stat(23) == Some(17153) && item.stat(420).is_none() {
                        *all.entry(format!("{:?}", item.stat(436).and_then(|d| gunfire::Ammo::of_damage(d as i32 as i64)))).or_default() += 1;
                    }
                }
                println!("every weapon of the natural weapons' kind (stat 23 = 17153): {all:?}");
            }
            // (`MAO_GUNS_NOTES`: of the creatures' attack animations (actions 0xb and 0x40a), how many have an attack note)
            if std::env::var_os("MAO_GUNS_NOTES").is_some() {
                let mut seen: std::collections::HashMap<u32, Option<Vec<i32>>> = Default::default();
                let mut tally: std::collections::BTreeMap<(u32, &str), usize> = Default::default();
                let mut events: std::collections::BTreeMap<i32, usize> = Default::default();
                for id in db.ids().map_err(|e| e.to_string())?.filter_map(Result::ok).filter(|i| i.kind == mao_formats::npc::TEMPLATE) {
                    let Some(t) = db.get(id).ok().flatten().and_then(|d| mao_formats::npc::Template::parse(&d)) else { continue };
                    for &(action, anim) in t.animations.iter().filter(|a| matches!(a.0, 0xb | 0x40a)) {
                        let notes = seen.entry(anim).or_insert_with(|| {
                            let a = mao_formats::catanim::parse(&db.get(Id { kind: 0xf6953, instance: anim }).ok()??).ok()?;
                            Some(a.notes.iter().map(|n| n.event()).collect())
                        });
                        let what = match notes {
                            None => "no animation",
                            Some(n) if n.iter().any(|e| matches!(e, 0xb | 0x8e..=0x91)) => "an attack note",
                            Some(n) if n.is_empty() => "no notes",
                            Some(n) => {
                                for e in n.iter() {
                                    *events.entry(*e).or_default() += 1;
                                }
                                "other notes only"
                            }
                        };
                        *tally.entry((action, what)).or_default() += 1;
                    }
                }
                for ((action, what), n) in tally {
                    println!("action {action:#x}: {n} with {what}");
                }
                println!("the other notes' events: {events:?}");
            }
            // (`MAO_GUNS_BODIES`: the attractors of every body mesh, by name, with how many bodies have each)
            if std::env::var_os("MAO_GUNS_BODIES").is_some() {
                let mut names: std::collections::BTreeMap<String, usize> = Default::default();
                let (mut bodies, mut headed) = (0, 0);
                for id in db.ids().map_err(|e| e.to_string())?.filter_map(Result::ok).filter(|i| i.kind == 0xf6952) {
                    let Some(mesh) = db.get(id).ok().flatten().and_then(|d| mao_formats::catmesh::parse(&d).ok()) else { continue };
                    bodies += 1;
                    let own: std::collections::BTreeSet<String> = mesh.groups.iter().flat_map(|g| &g.attractors).map(|a| a.name.trim().to_lowercase()).collect();
                    headed += own.contains("attractor01_head") as usize;
                    for n in own {
                        *names.entry(n).or_default() += 1;
                    }
                }
                println!("{bodies} bodies, {headed} with a head attractor");
                // (the creatures drawn with a body that has its own attack point: template and mesh)
                for id in db.ids().map_err(|e| e.to_string())?.filter_map(Result::ok).filter(|i| i.kind == mao_formats::npc::TEMPLATE) {
                    let Some(t) = db.get(id).ok().flatten().and_then(|d| mao_formats::npc::Template::parse(&d)) else { continue };
                    let Some(mesh) = t.mesh.and_then(|m| db.get(Id { kind: 0xf6952, instance: m }).ok().flatten()).and_then(|d| mao_formats::catmesh::parse(&d).ok()) else { continue };
                    let points: Vec<&str> = mesh.groups.iter().flat_map(|g| &g.attractors).map(|a| a.name.trim()).filter(|n| ["_attack", "weaponfire", "shoot-beam"].iter().any(|w| n.to_lowercase().contains(w))).collect();
                    if !points.is_empty() {
                        println!("template {} mesh {:?}: {points:?}", id.instance, t.mesh);
                    }
                    let has = |w: &str| mesh.groups.iter().flat_map(|g| &g.attractors).any(|a| a.name.to_lowercase().contains(w));
                    if has("attractor01_head") && !has("hand") && id.instance % 37 == 0 {
                        println!("headed {} mesh {:?}", id.instance, t.mesh);
                    }
                    if !has("attractor01_head") && !has("hand") && points.is_empty() {
                        println!("bare {} mesh {:?}", id.instance, t.mesh);
                    }
                }
                let mut names: Vec<_> = names.into_iter().collect();
                names.sort_by_key(|n| std::cmp::Reverse(n.1));
                for (name, n) in names.iter().take(60) {
                    println!("{n:>5} {name}");
                }
            }
            // (`MAO_GUNS_RANGED`: the weapons without an ammunition kind, by their attack range, stat 287, with a few names of each)
            if std::env::var_os("MAO_GUNS_RANGED").is_some() {
                let mut ranges: std::collections::BTreeMap<u32, (usize, Vec<String>)> = Default::default();
                for id in db.ids().map_err(|e| e.to_string())?.filter_map(Result::ok).filter(|i| i.kind == mao_formats::item::TEMPLATE) {
                    let Some(item) = db.get(id).ok().flatten().and_then(|d| mao_formats::item::Item::parse(&d)) else { continue };
                    if item.stat(76) != Some(1) || item.stat(420).is_some_and(|k| gunfire::Ammo::of(k as i32 as i64).is_some()) {
                        continue;
                    }
                    let e = ranges.entry(item.stat(287).unwrap_or(0)).or_default();
                    e.0 += 1;
                    if e.1.len() < 12 && !e.1.iter().any(|n| n[..n.len().min(14)] == item.name[..item.name.len().min(14)]) {
                        e.1.push(format!("{} ({:#x}, 420={:?}, 436={:?}, 23={:?})", item.name, id.instance, item.stat(420).map(|k| k as i32), item.stat(436), item.stat(23)));
                    }
                }
                for (range, (n, names)) in ranges {
                    println!("range {range}: {n}: {}", names.join("; "));
                }
            }
            // (`MAO_GUNS_SWINGS`: every attack action of the weapon sets, stat 353, in each hand, with the animation file each
            // body plays for it and the events of that file's notes: a swing with no file plays nothing, and one with no
            // attack note sounds and fires nothing)
            if std::env::var_os("MAO_GUNS_SWINGS").is_some() {
                let names = db.get(Id { kind: 0xf424a, instance: 1 }).map_err(|e| e.to_string())?.ok_or("no instance names")?;
                let index = mao_formats::instances::Instances::parse(&names).map_err(|e| e.to_string())?;
                let mut sets: std::collections::BTreeMap<u32, (usize, Vec<u8>, String)> = Default::default();
                for id in db.ids().map_err(|e| e.to_string())?.filter_map(Result::ok).filter(|i| i.kind == mao_formats::item::TEMPLATE) {
                    let Some(data) = db.get(id).ok().flatten() else { continue };
                    let Some(item) = mao_formats::item::Item::parse(&data) else { continue };
                    if item.stat(76) != Some(1) {
                        continue;
                    }
                    let e = sets.entry(item.stat(353).unwrap_or(u32::MAX)).or_insert_with(|| (0, data.to_vec(), item.name.clone()));
                    e.0 += 1;
                }
                for (set, (count, data, name)) in sets {
                    for slot in [6u32, 8] {
                        let actions = mao_formats::item::weapon_actions_as(&data, slot, 0xb, false);
                        println!("set {} ({count} weapons, e.g. {name}) place {slot}: actions {actions:x?}", set as i32);
                        let mut seen = std::collections::BTreeSet::new();
                        for &first in actions.iter().filter(|a| seen.insert(**a)) {
                            for (breed, sex, who) in [(1u8, 2u8, "male"), (1, 3, "female"), (4, 1, "atrox")] {
                                let (mut action, mut found) = (first, None);
                                for _ in 0..8 {
                                    if let Some((files, _)) = mao_formats::appearance::action_animation_names(breed, sex, action) {
                                        found = files.into_iter().find_map(|f| index.find(0xf6953, &f).map(|i| (f, i, action)));
                                    }
                                    action = mao_formats::appearance::action_fallback(action);
                                    if found.is_some() || action == 0 {
                                        break;
                                    }
                                }
                                match found {
                                    None => println!("  {first:#x} {who}: NO FILE ({:?})", mao_formats::appearance::action_animation_names(breed, sex, first).map(|n| n.0)),
                                    Some((file, instance, played)) => {
                                        let anim = db.get(Id { kind: 0xf6953, instance }).ok().flatten().and_then(|d| mao_formats::catanim::parse(&d).ok());
                                        let notes: Option<Vec<(i32, f32)>> = anim.map(|a| a.notes.iter().map(|n| (n.event(), n.time)).collect());
                                        let fires = notes.as_ref().is_some_and(|n| n.iter().any(|e| matches!(e.0, 0xb | 0x8e..=0x91)));
                                        println!("  {first:#x} {who}: {file} (action {played:#x}){} notes {notes:x?}", if fires { "" } else { " NO ATTACK NOTE" });
                                    }
                                }
                            }
                        }
                    }
                }
            }
            // (`MAO_GUNS_MELEE_ENERGY`: the weapons that attack with Melee Energy, skill 104 at 51 percent or more as
            // `weapon_flags` counts it, by their animation set, stat 353, with how many have a swing of their own and a
            // few names; and by their damage type, stat 436)
            if std::env::var_os("MAO_GUNS_MELEE_ENERGY").is_some() {
                let mut sets: std::collections::BTreeMap<Option<u32>, (usize, usize, Vec<String>)> = Default::default();
                let mut types: std::collections::BTreeMap<Option<u32>, usize> = Default::default();
                for id in db.ids().map_err(|e| e.to_string())?.filter_map(Result::ok).filter(|i| i.kind == mao_formats::item::TEMPLATE) {
                    let Some(data) = db.get(id).ok().flatten() else { continue };
                    let Some(item) = mao_formats::item::Item::parse(&data) else { continue };
                    let energy = mao_formats::item::skill_lists(&data).iter().any(|(list, skills)| *list == 12 && skills.iter().any(|&(skill, share)| skill == 0x68 && share >= 0x33));
                    if item.stat(76) != Some(1) || !energy {
                        continue;
                    }
                    *types.entry(item.stat(436)).or_default() += 1;
                    let e = sets.entry(item.stat(353)).or_default();
                    e.0 += 1;
                    e.1 += usize::from(!mao_formats::item::attack_actions(&data, 6).is_empty());
                    if e.2.len() < 14 && !e.2.iter().any(|n| n[..n.len().min(12)] == item.name[..item.name.len().min(12)]) {
                        e.2.push(format!("{} ({:#x}, 420={:?}, 436={:?}, 287={:?})", item.name, id.instance, item.stat(420).map(|k| k as i32), item.stat(436), item.stat(287)));
                    }
                }
                for (set, (n, swings, names)) in sets {
                    println!("melee energy, animation set {set:?}: {n} weapons, {swings} with a swing: {}", names.join("; "));
                }
                println!("melee energy by damage type (436): {types:?}");
            }
            // (`MAO_GUNS_BLADES`: the meshes the melee energy weapons are held as, stat 209, each with how many weapons
            // hold it, its box in the hand's frame and its connectors; and every mesh of the name index with a light
            // sabre connector, `eff_lightsabre...` or `eff_universal90000`)
            if std::env::var_os("MAO_GUNS_BLADES").is_some() {
                let index = mao_formats::instances::Instances::parse(&db.get(Id { kind: 0xf424a, instance: 1 }).map_err(|e| e.to_string())?.ok_or("no index")?).map_err(|e| e.to_string())?;
                let names: std::collections::HashMap<u32, String> = index.iter().filter(|(kind, ..)| *kind == 0xf6951).map(|(_, name, instance)| (instance, name.to_string())).collect();
                let mut held: std::collections::BTreeMap<u32, (usize, String, std::collections::BTreeSet<u32>)> = Default::default();
                let mut none = 0;
                for id in db.ids().map_err(|e| e.to_string())?.filter_map(Result::ok).filter(|i| i.kind == mao_formats::item::TEMPLATE) {
                    let Some(data) = db.get(id).ok().flatten() else { continue };
                    let Some(item) = mao_formats::item::Item::parse(&data) else { continue };
                    let energy = mao_formats::item::skill_lists(&data).iter().any(|(list, skills)| *list == 12 && skills.iter().any(|&(skill, share)| skill == 0x68 && share >= 0x33));
                    if item.stat(76) != Some(1) || !energy {
                        continue;
                    }
                    match item.stat(209).filter(|&m| m as i32 > 0) {
                        Some(mesh) => {
                            let e = held.entry(mesh).or_default();
                            e.0 += 1;
                            e.2.extend(item.stat(436));
                            if e.1.is_empty() {
                                e.1 = format!("{} ({:#x})", item.name, id.instance);
                            }
                        }
                        None => none += 1,
                    }
                }
                println!("melee energy weapons without a held mesh: {none}; held meshes: {}", held.len());
                let describe = |mesh: u32| -> Option<String> {
                    let object = db.get(Id { kind: 0xf6951, instance: mesh }).ok().flatten()?;
                    let parsed = mesh::parse(&object).ok()?;
                    let built = model::build(&parsed).ok()?;
                    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
                    for p in &built.parts {
                        for v in p.vertices.iter() {
                            let q = v.position;
                            for k in 0..3 {
                                let c = q[0] * p.world[k] + q[1] * p.world[4 + k] + q[2] * p.world[8 + k] + p.world[12 + k];
                                (lo[k], hi[k]) = (lo[k].min(c), hi[k].max(c));
                            }
                        }
                    }
                    let connectors: Vec<String> = model::connectors(&parsed).ok()?.iter().map(|(n, m)| format!("{} at {:.2} {:.2} {:.2} z {:.2} {:.2} {:.2}", n.trim(), m[12], m[13], m[14], m[8], m[9], m[10])).collect();
                    let parts: Vec<&str> = built.parts.iter().map(|p| p.name.as_str()).collect();
                    Some(format!("box {:.2} {:.2} {:.2} to {:.2} {:.2} {:.2}; parts {}; {}", lo[0], lo[1], lo[2], hi[0], hi[1], hi[2], parts.join(","), connectors.join("; ")))
                };
                for (mesh, (n, example, types)) in &held {
                    println!("held {mesh} {}: {n} weapons, damage {types:?}, e.g. {example}: {}", names.get(mesh).map_or("?", |s| s.as_str()), describe(*mesh).unwrap_or_else(|| "unreadable".into()));
                }
                for (kind, name, instance) in index.iter() {
                    if kind != 0xf6951 {
                        continue;
                    }
                    let Some(object) = db.get(Id { kind, instance }).ok().flatten() else { continue };
                    if object.windows(14).any(|w| w == b"eff_lightsabre") || object.windows(18).any(|w| w == b"eff_universal90000") {
                        println!("sabre {instance} {name}: {}", describe(instance).unwrap_or_else(|| "unreadable".into()));
                    }
                }
            }
            let index = mao_formats::instances::Instances::parse(&db.get(Id { kind: 0xf424a, instance: 1 }).map_err(|e| e.to_string())?.ok_or("no index")?).map_err(|e| e.to_string())?;
            let (mut with, mut without) = (0, 0);
            for (kind, name, instance) in index.iter() {
                if kind != 0xf6951 || !name.to_lowercase().contains("weapon") {
                    continue;
                }
                let Some(object) = db.get(Id { kind, instance }).ok().flatten() else { continue };
                let point = net::fire_point(&object);
                if wanted.as_ref().is_some_and(|w| name.to_lowercase().contains(w)) {
                    println!("mesh {instance} {name}: fire point {:?}", point.map(|m| [m[12], m[13], m[14]]));
                }
                if point.is_some() { with += 1 } else { without += 1 }
            }
            println!("weapon meshes: {with} with a fire point, {without} without");
            return Ok(());
        }
    }
    // `names <game> <text>`: the resources of the name index whose names hold the text (any case), with their type and instance.
    if let [game, word, text] = args {
        if word == "names" {
            let db = ResourceDatabase::open_game(Path::new(game)).map_err(|e| e.to_string())?;
            let data = db.get(Id { kind: 0xf424a, instance: 1 }).map_err(|e| e.to_string())?.ok_or("no name index")?;
            let index = mao_formats::instances::Instances::parse(&data).map_err(|_| "a bad name index")?;
            let wanted = text.to_lowercase();
            for (kind, name, instance) in index.iter().filter(|(_, n, _)| n.to_lowercase().contains(&wanted)) {
                println!("  {kind:#x} {instance} {name}");
            }
            return Ok(());
        }
    }
    // `gfx-usage <game> <kind> <template>`: the programs naming one template anywhere in their effects' trees, with the stat.
    if let [game, word, _kind, template] = args {
        if word == "gfx-usage" {
            let template: i32 = template.parse().map_err(|_| format!("not a template: {template}"))?;
            let db = ResourceDatabase::open_game(Path::new(game)).map_err(|e| e.to_string())?;
            let data = std::fs::read(Path::new(game).join("Setupf").join("gfxtweak.bin")).map_err(|e| e.to_string())?;
            let gfx = mao_formats::gfx::Gfx::parse(&data).map_err(|e| e.to_string())?;
            for id in db.ids().map_err(|e| e.to_string())?.filter_map(Result::ok).filter(|i| i.kind == mao_formats::item::NANO_TEMPLATE) {
                let Some(data) = db.get(id).ok().flatten() else { continue };
                let Some(item) = mao_formats::item::Item::parse(&data) else { continue };
                for stat in [428u32, 361, 413, 419, 366, 414] {
                    let Some(effect) = item.stat(stat).filter(|&e| e > 0) else { continue };
                    if gfx.tree(effect as i32).iter().any(|r| r.id == template) {
                        println!("  program {} ({}): stat {stat}, effect {effect}", id.instance, item.name);
                    }
                }
            }
            return Ok(());
        }
    }
    // `gfx-usage <game> <kind>`: for one effect kind, how many nano programs name each of its templates anywhere in their effects'
    // trees (to see which templates of a class the players actually see).
    if let [game, word, kind] = args {
        if word == "gfx-usage" {
            let kind: i32 = kind.parse().map_err(|_| format!("not a kind: {kind}"))?;
            let db = ResourceDatabase::open_game(Path::new(game)).map_err(|e| e.to_string())?;
            let data = std::fs::read(Path::new(game).join("Setupf").join("gfxtweak.bin")).map_err(|e| e.to_string())?;
            let gfx = mao_formats::gfx::Gfx::parse(&data).map_err(|e| e.to_string())?;
            let mut by_template: std::collections::BTreeMap<i32, usize> = std::collections::BTreeMap::new();
            for id in db.ids().map_err(|e| e.to_string())?.filter_map(Result::ok).filter(|i| i.kind == mao_formats::item::NANO_TEMPLATE) {
                let Some(data) = db.get(id).ok().flatten() else { continue };
                let Some(item) = mao_formats::item::Item::parse(&data) else { continue };
                let mut named: Vec<i32> = [428u32, 361, 413, 419, 366, 414]
                    .iter()
                    .filter_map(|&stat| item.stat(stat).filter(|&e| e > 0))
                    .flat_map(|effect| gfx.tree(effect as i32).into_iter().filter(|r| r.kind == kind).map(|r| r.id).collect::<Vec<_>>())
                    .collect();
                named.sort_unstable();
                named.dedup();
                for t in named {
                    *by_template.entry(t).or_default() += 1;
                }
            }
            for (t, n) in &by_template {
                println!("  template {t}: {n} programs");
            }
            return Ok(());
        }
    }
    // `gfx-usage <game>`: which effect kinds the nano programs name (cast, hit, running and tracer effects), with how many
    // programs name each, to see what the players see most.
    if let [game, word] = args {
        if word == "gfx-usage" {
            let db = ResourceDatabase::open_game(Path::new(game)).map_err(|e| e.to_string())?;
            let data = std::fs::read(Path::new(game).join("Setupf").join("gfxtweak.bin")).map_err(|e| e.to_string())?;
            let gfx = mao_formats::gfx::Gfx::parse(&data).map_err(|e| e.to_string())?;
            let mut tally: std::collections::BTreeMap<(u32, i32), usize> = std::collections::BTreeMap::new();
            let mut roots: std::collections::BTreeMap<(u32, i32), usize> = std::collections::BTreeMap::new();
            let mut nanos = 0;
            for id in db.ids().map_err(|e| e.to_string())?.filter_map(Result::ok).filter(|i| i.kind == mao_formats::item::NANO_TEMPLATE) {
                let Some(data) = db.get(id).ok().flatten() else { continue };
                let Some(item) = mao_formats::item::Item::parse(&data) else { continue };
                nanos += 1;
                for stat in [428u32, 361, 413, 419, 366, 414] {
                    let Some(effect) = item.stat(stat).filter(|&e| e > 0) else { continue };
                    let Some(root) = gfx.get(effect as i32) else { continue };
                    *roots.entry((stat, root.kind)).or_default() += 1;
                    let mut kinds: Vec<i32> = gfx.tree(effect as i32).iter().map(|r| r.kind).collect();
                    kinds.sort_unstable();
                    kinds.dedup();
                    for k in kinds {
                        *tally.entry((stat, k)).or_default() += 1;
                    }
                }
            }
            println!("{nanos} nano programs");
            println!("root kinds by stat (428 cast, 361 hit, 413 running, 419 tracer, 366 gather, 414 impact):");
            for ((stat, kind), n) in &roots {
                println!("  stat {stat} kind {kind}: {n}");
            }
            println!("kinds anywhere in the tree, by stat:");
            for ((stat, kind), n) in &tally {
                println!("  stat {stat} kind {kind}: {n}");
            }
            return Ok(());
        }
    }
    // `dynel-kinds <game>`: how many built-in things of each identity type the playfields have.
    if let [game, word] = args {
        if word == "dynel-kinds" {
            let db = ResourceDatabase::open_game(Path::new(game)).map_err(|e| e.to_string())?;
            let mut tally: std::collections::BTreeMap<u32, (usize, usize)> = std::collections::BTreeMap::new();
            for p in mao_formats::playfield::all(&db) {
                let Some(table) = db.get(Id { kind: mao_formats::dynels::KIND, instance: p.number }).ok().flatten() else { continue };
                let mut seen = std::collections::BTreeSet::new();
                for d in mao_formats::dynels::parse(&table) {
                    let entry = tally.entry(d.kind).or_default();
                    entry.0 += 1;
                    if seen.insert(d.kind) {
                        entry.1 += 1;
                    }
                }
            }
            for (kind, (things, playfields)) in tally {
                println!("{kind:#x}: {things} things in {playfields} playfields");
            }
            return Ok(());
        }
    }
    // `play <game>`: the launcher (login form and character list), which starts the live client for the character picked.
    if let [game, word] = args {
        if word == "play" {
            return launcher::run(game);
        }
    }
    // `launch <game>`: the launcher window (the page, the dimensions, the settings, PLAY), which starts `play`.
    if let [game, word] = args {
        if word == "launch" {
            return launchwindow::run(Some(game));
        }
    }
    // `rooms-check <game>`: how many playfields are made of rooms, and whether every one reads and builds.
    if let [game, word] = args {
        if word == "rooms-check" {
            let db = ResourceDatabase::open_game(Path::new(game)).map_err(|e| e.to_string())?;
            let (mut rooms, mut outdoor, mut broken) = (0, 0, 0);
            for p in mao_formats::playfield::all(&db) {
                let Some(object) = db.get(Id { kind: mao_formats::rooms::KIND, instance: p.number }).ok().flatten() else { continue };
                match mao_formats::rooms::parse(&object) {
                    Ok(Some(r)) => {
                        rooms += 1;
                        let shell = load_room_shell(&db, p.number);
                        println!("{} {:?}: {} rooms, tile-map {:#x}, shell {}", p.number, p.name, r.rooms.len(), r.tilemap, shell.map_or("none".to_string(), |m| format!("{} parts", m.parts.len())));
                    }
                    Ok(None) => outdoor += 1,
                    Err(e) => {
                        broken += 1;
                        println!("{} {:?}: {e}", p.number, p.name);
                    }
                }
            }
            println!("{rooms} of rooms, {outdoor} outdoor, {broken} unreadable");
            return Ok(());
        }
    }
    // `sound <game> <name> [material] [seconds]`: a source played as `GetSoundID(name)` then `PlayGameSound` (at the listener,
    // the material picking a variant), the frames run for some seconds (2 by default) and what it played printed.
    if let [word, game, name, rest @ ..] = args {
        if word == "sound" && rest.len() <= 2 {
            let material: i32 = rest.first().and_then(|m| m.parse().ok()).unwrap_or(0);
            let seconds: f32 = rest.get(1).and_then(|s| s.parse().ok()).unwrap_or(2.0);
            audio::start(Path::new(game));
            audio::with(|m| m.activate_game_zone());
            let id = mao_formats::sound::sound_id(name);
            audio::with(|m| m.play_game_sound(id, [0.0; 3], 0.0, 1.0, material, 0.0, 100, 1, 0, [0.0; 3]));
            let start = std::time::Instant::now();
            let mut last = start;
            let mut heard = std::collections::BTreeSet::new();
            let mut playing_until = 0.0f32;
            while start.elapsed().as_secs_f32() < seconds {
                std::thread::sleep(std::time::Duration::from_millis(16));
                let dt = last.elapsed().as_secs_f32();
                last = std::time::Instant::now();
                audio::with(|m| {
                    m.frame_process(dt);
                    if let Some(s) = &m.sandy {
                        for src in s.sources.iter().filter(|x| s.engine.is_playing(x.sound)) {
                            heard.insert(src.file.clone());
                            playing_until = start.elapsed().as_secs_f32();
                        }
                    }
                });
            }
            println!("{name} ({id:#010x}): {} (playing for {playing_until:.2} s)", if heard.is_empty() { "nothing played".to_string() } else { heard.into_iter().collect::<Vec<_>>().join(", ") });
            return Ok(());
        }
    }
    // `music <game> <layer> [seconds]`: the startup music, then the layer (`plains\day`, `battle\Neutral` ...) asked for as
    // `SetupENVSounds` asks, the player run for some seconds (20 by default) and the samples it played printed.
    if let [word, game, layer, rest @ ..] = args {
        if word == "music" && rest.len() <= 1 {
            let seconds: f32 = rest.first().and_then(|s| s.parse().ok()).unwrap_or(20.0);
            audio::start(Path::new(game));
            audio::with(|m| m.play_startup_music());
            let id = audio::with(|m| m.find_layer(layer)).unwrap_or(-2);
            println!("layer {layer}: {id}");
            audio::with(|m| m.activate_env_zone(0, id));
            let start = std::time::Instant::now();
            let mut last = None;
            while start.elapsed().as_secs_f32() < seconds {
                std::thread::sleep(std::time::Duration::from_millis(50));
                audio::with(|m| {
                    m.frame_process(0.05);
                    let now = m.sandy.as_ref().and_then(|s| s.player.as_ref()).and_then(|p| p.with(|p| p.playing_sample().map(|s| (s, p.project().samples[s].name.clone(), p.project().samples[s].layer))));
                    if now != last {
                        println!("{:6.2} s: {now:?}", start.elapsed().as_secs_f32());
                        last = now;
                    }
                });
            }
            return Ok(());
        }
    }
    // `n3 <capture.log> <type hex>`: the parsed messages of one type in a capture.
    if let [word, log, kind] = args {
        if word == "n3" {
            let kind = u32::from_str_radix(kind.trim_start_matches("0x"), 16).map_err(|e| e.to_string())?;
            for m in net::capture_n3(log, kind)? {
                println!("{m}");
            }
            return Ok(());
        }
    }
    // `stats-check <game> <capture.log> <instance hex> <extras.txt> <compare.txt> [level]`: the computed shown stats of a character
    // (its captured items plus the extras file's `perks`, `nanos` and `items` lines) against the original's own values
    // (compare.txt lines: `stat stored shown`), per stat.
    if let [game, word, log, instance, extras, compare, rest @ ..] = args {
        if word == "stats-check" {
            let db = ResourceDatabase::open_game(Path::new(game)).map_err(|e| e.to_string())?;
            let instance = u32::from_str_radix(instance.trim_start_matches("0x"), 16).map_err(|e| e.to_string())?;
            let mut entries = net::capture_entries_of(log, instance)?;
            let level: i64 = rest.first().and_then(|l| l.parse().ok()).unwrap_or(220);
            let (mut perks, mut nanos, mut org) = (Vec::new(), Vec::new(), Vec::new());
            for line in std::fs::read_to_string(extras).map_err(|e| e.to_string())?.lines() {
                let (key, list) = line.split_once(' ').unwrap_or((line, ""));
                let ids: Vec<u32> = list.split(',').filter_map(|v| v.trim().parse().ok()).collect();
                match key {
                    "perks" => perks = ids,
                    "nanos" => nanos = ids,
                    "org" => {
                        // `org quality,low,high;...`: the organization benefits (the OrgServer type 6 messages)
                        org = list.split(';').filter_map(|e| {
                            let v: Vec<u32> = e.split(',').filter_map(|n| n.trim().parse().ok()).collect();
                            let [quality, low_id, high_id] = v[..] else { return None };
                            Some(mao_net::inventory::Entry { slot: 33, flags: 1, count: 1, container: (0, 0), low_id, high_id, quality, extra: 0 })
                        }).collect();
                    }
                    "worn" => {
                        // `worn slot,low,high,quality;...` replaces the captured items (a live read of the inventory).
                        entries = list.split(';').filter_map(|e| {
                            let v: Vec<u32> = e.split(',').filter_map(|n| n.trim().parse().ok()).collect();
                            let [slot, low_id, high_id, quality] = v[..] else { return None };
                            Some(mao_net::inventory::Entry { slot, flags: 1, count: 1, container: (0, 0), low_id, high_id, quality, extra: 0 })
                        }).collect();
                    }
                    "items" => entries.extend(ids.iter().map(|&id| mao_net::inventory::Entry { slot: 33, flags: 1, count: 1, container: (0, 0), low_id: id, high_id: id, quality: 1, extra: 0 })),
                    _ => {}
                }
            }
            let mods = derived::modifiers(&db, &entries, &perks, &nanos, &org, level);
            let rows: Vec<(i64, i64, i64)> = std::fs::read_to_string(compare)
                .map_err(|e| e.to_string())?
                .lines()
                .filter_map(|line| {
                    let f: Vec<i64> = line.split_whitespace().take(3).filter_map(|v| v.parse().ok()).collect();
                    <[i64; 3]>::try_from(f).ok().map(|[a, b, c]| (a, b, c))
                })
                .collect();
            let stored: std::collections::BTreeMap<u32, i64> = rows.iter().map(|&(s, d0, _)| (s as u32, d0)).collect();
            let computed = derived::shown(&stored, &mods);
            let (mut same, mut different) = (0, 0);
            for &(stat, stored, shown) in &rows {
                let value = computed.get(&(stat as u32)).copied().unwrap_or(stored);
                if value == shown {
                    same += 1;
                } else {
                    different += 1;
                    println!("stat {stat:#x} ({stat}): stored {stored}, original shows {shown}, computed {value} (off by {})", value - shown);
                }
            }
            // The worn items' requirements against the computed stats: a character wears what it can wear, so none should be unmet.
            let (mut judged, mut unmet) = (0, 0);
            for e in entries.iter().filter(|e| !e.is_bag() && e.slot < 46) {
                for action in derived::actions(&db, e).iter().filter(|a| matches!(a.kind, 6 | 8)) {
                    for (text, met) in gear::requirement_lines(&action.criteria, &computed) {
                        if met.is_some() { judged += 1; }
                        if met == Some(false) { unmet += 1; println!("unmet: slot {} item {} needs {text}", e.slot, e.low_id); }
                    }
                }
            }
            println!("worn items' requirements: {judged} conditions judged, {unmet} unmet");
            println!("{same} stats equal, {different} different; {} modifiers computed", mods.len());
            return Ok(());
        }
    }
    // `doors <game>`: the locked doors of every playfield's table, with what the locked door's question reads of them.
    if let [game, word] = args
        && word == "doors"
    {
        let db = ResourceDatabase::open_game(Path::new(game)).map_err(|e| e.to_string())?;
        let (mut doors, mut locked) = (0, 0);
        for p in mao_formats::playfield::all(&db) {
            let mut stats: Vec<(u8, DoorStats)> = door_stats(&db, p.number).into_iter().collect();
            stats.sort_by_key(|s| s.0);
            doors += stats.len();
            for (n, s) in stats.into_iter().filter(|(_, s)| door_locked(s.flags) || s.key != 0 || s.building != 0 || s.flags & 0x31 != 0) {
                locked += usize::from(door_locked(s.flags));
                println!("{:>5} {:<28} door {n:>3}: flags {:#x} exit {} key {:#x} building {}", p.number, p.name.trim(), s.flags, s.exit, s.key, s.building);
            }
        }
        println!("{doors} doors, {locked} locked");
        return Ok(());
    }
    if let [game, word, rest @ ..] = args {
        if word == "list" {
            let db = ResourceDatabase::open_game(Path::new(game)).map_err(|e| e.to_string())?;
            list(&db, rest.first().map(String::as_str));
            return Ok(());
        }
    }
    if let [game, word, playfield, rest @ ..] = args {
        if word == "map" {
            let db = Arc::new(ResourceDatabase::open_game(Path::new(game)).map_err(|e| e.to_string())?);
            let number = find_playfield(&db, playfield)?;
            // MAO_GENERATED=<a playfield message's data in hex>: the generated building it describes, drawn from its template.
            if let Ok(hex) = std::env::var("MAO_GENERATED") {
                let data: Vec<u8> = (0..hex.len() / 2).filter_map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok()).collect();
                set_generated(mao_net::n3::Message { kind: mao_net::n3::PLAYFIELD, identity: (0x9c50, 0), data }.generated());
            }
            let mut model = load_terrain(&db, number).unwrap_or_default();
            if std::env::var_os("MAO_NO_PROPS").is_none() {
                add_props(game, &db, number, &mut model);
                *STATEL_EFFECTS.lock().unwrap_or_else(|e| e.into_inner()) = statel_effects(game, &db, number);
                *PREVIEW_LAMPS.lock().unwrap_or_else(|e| e.into_inner()) = lamps::lights(game, &db, number);
                breath::note_playfield(game, &db, number);
                footprints::note_preview(&db, number);
                footprints::note_playfield(game, &db, number);
            }
            if std::env::var_os("MAO_NO_PROPS").is_none() {
                if model.instances.is_empty() {
                    let ground = model.parts.len();
                    model.instances.extend((0..ground).map(|i| (i, model::IDENTITY)));
                }
                add_static_props(&db, number, &mut model);
                // (`MAO_HOUSES=<hex>`: a city's houses)
                if let Some(list) = houses::from_env() {
                    houses::add(&db, &list, &mut model, &mut mao_formats::collision::Collision::default(), None);
                }
            }
            // An interior or dungeon: the shell of its rooms, seen against the dark as the live view shows it.
            if let Some(shell) = load_room_shell(&db, number) {
                viewer::PREVIEW_INTERIOR.store(true, std::sync::atomic::Ordering::Relaxed);
                let base = mao_formats::playfield::load_anarchy(&db, number).and_then(|a| a.environment);
                *viewer::PREVIEW_AMBIENT.lock().unwrap_or_else(|e| e.into_inner()) = Some(environment::compute(&mao_formats::areas::load(&db, number), base.as_ref(), [0.0; 3], 1, 0.0, 1.0).ambient);
                if model.instances.is_empty() {
                    let ground = model.parts.len();
                    model.instances.extend((0..ground).map(|i| (i, model::IDENTITY)));
                }
                let base = model.parts.len();
                model.instances.extend((0..shell.parts.len()).map(|i| (base + i, model::IDENTITY)));
                model.parts.extend(shell.parts);
            }
            let textures = Textures::new(db.clone());
            {
                let icons = textures.clone_handle();
                gui::pictures::set_icons(move |id| icons.get(mao_formats::item::ICON_TYPE, id).map(|t| (t.width as usize, t.height as usize, t.rgba)));
            }
            // MAO_UI_PREVIEW=1 (or `options`) paints the interface over the image.
            let preview = std::env::var("MAO_UI_PREVIEW").ok();
            // (`MAO_LOCKS=<skill stat>:<seconds>,...` and `MAO_NANO_LOCK=<seconds>`: what the game has locked, for a
            // picture of how the inventory, the hotbars and the nano programs show it: 123 is First Aid)
            if preview.is_some() {
                net::set_item_db(db.clone());
                for (stat, seconds) in std::env::var("MAO_LOCKS").unwrap_or_default().split(',').filter_map(|l| l.split_once(':')).filter_map(|(s, t)| Some((s.trim().parse::<u32>().ok()?, t.trim().parse::<f32>().ok()?))) {
                    actions::set_lock(stat, seconds);
                }
                if let Some(seconds) = std::env::var("MAO_NANO_LOCK").ok().and_then(|s| s.parse::<f32>().ok()) {
                    actions::set_nano_lock(seconds);
                }
            }
            theme::set_game_dir(game);
            return match rest {
                [flag, out] if flag == "--image" && preview.is_some() => {
                    let names: std::collections::HashMap<u32, String> = mao_formats::playfield::all(&db).into_iter().map(|p| (p.number, p.name.trim().to_string())).collect();
                    let destinations = whompah::Destinations::load();
                    let mut hud = ui::Hud { location: names.get(&number).cloned().unwrap_or_default(), position: Some([449.0, 8.0, 313.0]), ..Default::default() };
                    // MAO_TIMER_BARS=<kind:fill,...>: the game's timer bars in their places (e.g. `1:1,1:0.3,3:0.6,5:0.8`).
                    if let Ok(list) = std::env::var("MAO_TIMER_BARS") {
                        let bars = list.split(',').filter_map(|kv| kv.split_once(':')).enumerate().filter_map(|(place, (k, f))| Some((place, k.trim().parse().ok()?, f.trim().parse().ok()?))).collect();
                        *ui::TIMERS.lock().unwrap_or_else(|e| e.into_inner()) = bars;
                    }
                    // MAO_NOTIFY=<line|line|...>: lines in the notification window.
                    if let Ok(lines) = std::env::var("MAO_NOTIFY") {
                        for line in lines.split('|') {
                            notifications::add(line);
                        }
                    }
                    // MAO_PLATES=1: sample names floating over the ground near the point the preview looks at.
                    if std::env::var_os("MAO_PLATES").is_some() {
                        // (the selected one, the one fought, a plain one with its organization; their health and consider)
                        for (brackets, dx, dz, name, org, health, consider) in [
                            (Some(false), -3.0, -3.0, "Tsunamisbot", None, Some((1890, 2400)), 0.3),
                            (Some(true), 2.0, -7.0, "Rollerrat", None, Some((600, 2400)), 0.8),
                            (None, -6.0, 4.0, "Mothra", Some(("Rubi-Ka Defenders".to_string(), 1u8)), None, 0.0),
                        ] {
                            hud.nameplates.push(nametag::Tag { at: [449.0 + dx, 313.0 + dz, 10.3], name: name.to_string(), colour: 0xff_ffff, org, brackets, health, consider, own: false, hidden: false });
                        }
                    }
                    hud.labels = net::booth_labels(number, &whompah_booths(game, &db, number), &whompah::signs(game, &db, number), &destinations, &names).into_iter().map(|(p, text)| ui::Label { world: mao_render::glam::Vec3::from(p), text }).collect();
                    hud.target = Some("Rollerrat  (12 m)".into());
                    hud.target_bars = vec![
                        ui::TargetBar { hostile: true, selected: false, title: "Fighting Target".into(), name_colour: 0xff4444, fill: nametag::consider_colour(0.8), target_of: Some("Tsunamisbot".into()), target_of_select: Some(2), name: "Rollerrat".into(), level: Some(14), hp: Some((1890, 2400)), distance: 12.0, kind: automap::DotKind::Hostile },
                        ui::TargetBar { hostile: false, selected: true, title: "Nano Target".into(), name_colour: 0xffffff, fill: nametag::consider_colour(0.3), target_of: None, target_of_select: None, name: "Tsunamisbot".into(), level: Some(9), hp: Some((800, 800)), distance: 4.0, kind: automap::DotKind::Player },
                    ];
                    // MAO_UI_PREVIEW=gear + MAO_CAPTURE=<capture.log>: the inventory window from a captured session.
                    if preview.as_deref() == Some("stats") {
                        use stats::stat::*;
                        hud.character_name = "Conjecture".into();
                        hud.stats = [(LEVEL, 220), (HEALTH, 35196), (MAX_HEALTH, 35196), (CURRENT_NANO, 11380), (MAX_NANO, 11380), (ADD_ALL_OFF, 2865), (XP, 14935041 + 1500000), (LAST_XP, 14935041), (NEXT_XP, 18002049), (ALIEN_XP, 306522), (ALIEN_NEXT_XP, 400000), (ALIEN_LEVEL, 30), (MELEE_AC, 14516), (PROJECTILE_AC, 15106), (ENERGY_AC, 14446), (POISON_AC, 14376), (CHEMICAL_AC, 14266), (RADIATION_AC, 14266), (COLD_AC, 14751), (FIRE_AC, 14646), (61, 12_345_678), (180, 312), (181, 1201), (51, 40)].into_iter().collect();
                        // MAO_CAPTURE=<capture.log> as well: the worn items of that session build the shown values (stored level 8).
                        if let Some(entries) = std::env::var_os("MAO_CAPTURE").and_then(|log| net::capture_entries(&log.to_string_lossy()).ok()) {
                            let level: i64 = std::env::var("MAO_LEVEL").ok().and_then(|l| l.parse().ok()).unwrap_or(8);
                            let perks: Vec<u32> = std::env::var_os("MAO_CAPTURE").and_then(|log| net::capture_message(&log.to_string_lossy(), mao_net::inventory::WORLD_ENTRY)).map(|v| match v.get("Perks") {
                                Some(mao_net::schema::Value::List(items)) => items.iter().filter(|i| i.get("Unknown3").and_then(mao_net::schema::Value::as_int).unwrap_or(0) == 0).filter_map(|i| i.get("SkillId").and_then(mao_net::schema::Value::as_int)).map(|x| x as u32).collect(),
                                _ => Vec::new(),
                            }).unwrap_or_default();
                            eprintln!("perks: {perks:?}");
                            let modifiers = derived::modifiers(&db, &entries, &perks, &[], &[], level);
                            eprintln!("worn modifiers: {modifiers:?}");
                            let stored: std::collections::BTreeMap<u32, i64> = [(LEVEL, level)].into();
                            hud.stat_parts = derived::breakdown(&stored, &derived::worn_modifiers(&db, &entries, level), &derived::perk_modifiers(&db, &perks, level), &Default::default(), &Default::default());
                            hud.stats = derived::totals(&hud.stat_parts);
                        }
                        let mut window = stats::StatsWindow::default();
                        window.open = true;
                        *hud.stats_preview.lock().unwrap_or_else(|e| e.into_inner()) = Some(window);
                    }
                    // MAO_UI_PREVIEW=skills (MAO_COMPARE=<`stat stored shown` file> for real numbers): the Skills window.
                    if preview.as_deref() == Some("skills") {
                        hud.character_name = "Conjecture".into();
                        let shown: std::collections::BTreeMap<u32, i64> = std::env::var_os("MAO_COMPARE")
                            .and_then(|f| std::fs::read_to_string(f).ok())
                            .map(|t| {
                                t.lines()
                                    .filter_map(|l| {
                                        let v: Vec<i64> = l.split_whitespace().take(3).filter_map(|x| x.parse().ok()).collect();
                                        (v.len() == 3).then(|| (v[0] as u32, v[2]))
                                    })
                                    .collect()
                            })
                            .unwrap_or_default();
                        // the stored value from the file's second column, the rest shown as one bonus
                        let stored: std::collections::BTreeMap<u32, i64> = std::env::var_os("MAO_COMPARE")
                            .and_then(|f| std::fs::read_to_string(f).ok())
                            .map(|t| t.lines().filter_map(|l| { let v: Vec<i64> = l.split_whitespace().take(3).filter_map(|x| x.parse().ok()).collect(); (v.len() == 3).then(|| (v[0] as u32, v[1])) }).collect())
                            .unwrap_or_default();
                        hud.stat_parts = shown.iter().map(|(&s, &total)| { let base = stored.get(&s).copied().unwrap_or(0); (s, derived::Breakdown { stored: base, worn: total - base, ..Default::default() }) }).collect();
                        hud.stats = shown;
                        let mut window = skills::SkillsWindow::default();
                        window.open = true;
                        *hud.skills_preview.lock().unwrap_or_else(|e| e.into_inner()) = Some(window);
                    }
                    // MAO_UI_PREVIEW=pets MAO_NANOS=<id:ms,id:ms,...>: those programs run on the sample's first pet.
                    if preview.as_deref() == Some("pets") {
                        let running: Vec<(u32, u32)> = std::env::var("MAO_NANOS").unwrap_or_default().split(',').filter_map(|e| { let (id, ms) = e.split_once(':')?; Some((id.trim().parse().ok()?, ms.trim().parse().ok()?)) }).collect();
                        // (the sample's three pets, counted as the character counts its own: the Pets menu is shown by it)
                        hud.stats.insert(458, 3);
                        pets::set_nanos(vec![(0x7b1e6d64, std::sync::Arc::new(ncu::describe(&db, &textures, &running, std::time::Instant::now())))]);
                    }
                    // MAO_UI_PREVIEW=ncu MAO_NANOS=<id:ms,id:ms,...> (MAO_COMPARE=<stat file> for the NCU memory): the NCU window.
                    if preview.as_deref() == Some("ncu") {
                        let running: Vec<(u32, u32)> = std::env::var("MAO_NANOS")
                            .unwrap_or_default()
                            .split(',')
                            .filter_map(|e| { let (id, ms) = e.split_once(':')?; Some((id.trim().parse().ok()?, ms.trim().parse().ok()?)) })
                            .collect();
                        hud.nanos = ncu::describe(&db, &textures, &running, std::time::Instant::now());
                        if let Some(t) = std::env::var_os("MAO_COMPARE").and_then(|f| std::fs::read_to_string(f).ok()) {
                            hud.stats = t.lines().filter_map(|l| { let v: Vec<i64> = l.split_whitespace().take(3).filter_map(|x| x.parse().ok()).collect(); (v.len() == 3).then(|| (v[0] as u32, v[2])) }).collect();
                        }
                        let mut window = ncu::NcuWindow::default();
                        window.open = true;
                        // (MAO_NCU_LIST=1: in list mode)
                        window.list = std::env::var_os("MAO_NCU_LIST").map(|_| true);
                        // (MAO_NCU_TARGET=1: the two target windows too, the nano target's as icons and with every nano)
                        if std::env::var_os("MAO_NCU_TARGET").is_some() {
                            let mut windows = [ncu::TargetNcu::new(false), ncu::TargetNcu::new(true)];
                            windows[0].list = Some(false);
                            windows[0].hostile_only = Some(false);
                            windows[1].hostile_only = Some(false);
                            window.target_preview = Some(windows);
                        }
                        if window.list.is_some() {
                            // (out of the column at the right edge, wide enough for the columns)
                            rollup::undock("NCU");
                            window.start = (egui::pos2(100.0, 170.0), egui::vec2(780.0, 190.0));
                        }
                        *hud.ncu_preview.lock().unwrap_or_else(|e| e.into_inner()) = Some(window);
                    }
                    // MAO_UI_PREVIEW=chat (MAO_CHAT_INPUT=/te): the chat window with sample lines and, with an input, the command list.
                    // MAO_UI_PREVIEW=friends MAO_FRIENDS=<name:1,name:0,...> (1 = online): the friends list.
                    // MAO_UI_PREVIEW=nanos MAO_PROGRAMS=<id,id,...>: the nano programs window.
                    // MAO_UI_PREVIEW=perks MAO_PERKS=<id,id,...> (owned perk ids) MAO_PERK_STATS=<stat:value,...> (over a level-150
                    // solitus soldier with every expansion and alien level 12; MAO_PERK_TAB=<0..2>): the perk window.
                    // MAO_UI_PREVIEW=loot MAO_CAPTURE=<log> MAO_LOOT=<n>: the n-th container a capture opened.
                    if preview.as_deref() == Some("loot") {
                        let log = std::env::var("MAO_CAPTURE").unwrap_or_default();
                        let nth = std::env::var("MAO_LOOT").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
                        if let Ok((kind, handle, mut entries)) = net::capture_loot(&log, nth) {
                            // (MAO_LOOT_FILL=<n>: its items over again up to n of them, in the places 0 to n-1: a bag
                            // filled as a carried one is, three to a row)
                            if let Some(n) = std::env::var("MAO_LOOT_FILL").ok().and_then(|v| v.parse::<usize>().ok()).filter(|_| !entries.is_empty()) {
                                entries = (0..n).map(|k| mao_net::inventory::Entry { slot: k as u32, ..entries[k % entries.len()] }).collect();
                            }
                            // (MAO_LOOT_BANK=1: shown as the bank)
                            let kind = if std::env::var_os("MAO_LOOT_BANK").is_some() { loot::BANK } else { kind };
                            // (MAO_LOOT_OWN=1: shown as one's own backpack)
                            hud.loot = vec![loot::LootView { opened: 0, own: std::env::var_os("MAO_LOOT_OWN").is_some(), title: loot::title(kind).to_string(), handle, identity: (kind, 0), items: gear::from_entries(&db, &textures, &entries, 220) }];
                            let mut window = loot::LootWindow::default();
                            window.open = true;
                            *hud.loot_preview.lock().unwrap_or_else(|e| e.into_inner()) = Some(window);
                        }
                    }
                    // MAO_UI_PREVIEW=damage: the damage meter with sample fights (MAO_DAMAGE_ROW=<n>: that row's detail; `DamageWindow::preview` has the rest).
                    if preview.as_deref() == Some("damage") {
                        damage::with(|m| *m = damage::sample());
                        damage::set_own(1);
                        let mut tools = extras::Extras::default();
                        tools.damage.open = true;
                        tools.damage.preview();
                        *hud.extras_preview.lock().unwrap_or_else(|e| e.into_inner()) = Some(tools);
                    }
                    // MAO_UI_PREVIEW=healer (MAO_HEALER_ALONE=1: no team): the healer window over a raid of two teams
                    // with a doctor's own heals from the game (Superior Healing, Complete Healing, Team Healing ...);
                    // one member not here, one too far, one dead.
                    if preview.as_deref() == Some("healer") {
                        hud.programs = nanoprograms::describe(&db, &textures, &[28676, 28650, 43887, 42401, 42405, 42398, 28665]);
                        hud.character_name = "Docmedic".into();
                        hud.stats.extend([(27, 2300), (1, 3100), (214, 1800), (221, 2400)]);
                        if std::env::var_os("MAO_HEALER_ALONE").is_none() {
                            team::with(|t| {
                                t.own = 1;
                                for (id, place, name, hp, np) in [(1, 0, "Docmedic", 0.74, 0.75), (2, 0, "Sadlee", 0.31, 0.6), (3, 0, "Humility", 1.0, 0.9), (4, 0, "Nihiltech", 0.55, 0.2), (5, 0, "Ironclad", 0.0, 0.5), (6, 1, "Bronson", 0.92, 1.0), (7, 1, "Kitsune", 0.18, 0.4), (8, 1, "Vexaria", 0.66, 0.8)] {
                                    t.joined(id, if id == 1 { -1 } else { place }, name, 200, 10);
                                    if id == 1 {
                                        t.set_place(Some(0));
                                    }
                                    let m = t.known(id).unwrap();
                                    (m.health, m.nano) = (((4000.0 * hp) as i64, 4000), ((2000.0 * np) as i64, 2000));
                                }
                                t.leader = Some(1);
                            });
                            team::set_present(vec![1, 2, 3, 4, 5, 6, 7]);
                            healer::set_distances(vec![(2, 8.0), (3, 12.0), (4, 5.0), (5, 3.0), (6, 18.0), (7, 41.0)]);
                        }
                        let mut tools = extras::Extras::default();
                        tools.healer.open = true;
                        *hud.extras_preview.lock().unwrap_or_else(|e| e.into_inner()) = Some(tools);
                    }
                    // MAO_UI_PREVIEW=buffs (MAO_BUFFS_ALONE=1: no team): the buff watch with five watched programs from the
                    // game: one running, one under the warning's time, one covered by a stronger one of its line, one
                    // of the character's own not running and one that is someone else's; a team of four, one member
                    // out of sight.
                    if preview.as_deref() == Some("buffs") {
                        hud.programs = nanoprograms::describe(&db, &textures, &[95708, 29652, 42400, 95709]);
                        hud.character_name = "Ironclad".into();
                        hud.nanos = ncu::describe(&db, &textures, &[(95708, 2_400_000), (29652, 45_000)], std::time::Instant::now());
                        let watch = |nano: u32, name: &str| buffwatch::Watch { nano, name: name.into() };
                        buffwatch::set_preview(buffwatch::Choices {
                            watched: vec![watch(95708, "Essence of Behemoth"), watch(29652, "Prodigious Strength"), watch(42400, "Iron Circle"), watch(95709, "Superior Omni-Med Enhancement"), watch(223372, "Composite Attribute Boost")],
                            ..Default::default()
                        });
                        if std::env::var_os("MAO_BUFFS_ALONE").is_none() {
                            team::with(|t| {
                                t.own = 1;
                                for (id, name) in [(1, "Ironclad"), (2, "Sadlee"), (3, "Humility"), (4, "Nihiltech")] {
                                    t.joined(id, if id == 1 { -1 } else { 0 }, name, 200, 10);
                                }
                                t.leader = Some(1);
                            });
                            team::set_present(vec![1, 2, 3]);
                            healer::set_distances(vec![(2, 8.0), (3, 45.0)]);
                            buffwatch::set_team(vec![(2, vec![29652, 95709]), (3, vec![42400])]);
                        }
                        let mut tools = extras::Extras::default();
                        tools.buffs.open = true;
                        *hud.extras_preview.lock().unwrap_or_else(|e| e.into_inner()) = Some(tools);
                    }
                    // MAO_UI_PREVIEW=bagrules: the bag rules with three rules, one of them for a bag no longer carried.
                    if preview.as_deref() == Some("bagrules") {
                        let mut tools = extras::Extras::default();
                        tools.bag_rules.open = true;
                        tools.bag_rules.preview = Some(bagrules::sample());
                        *hud.extras_preview.lock().unwrap_or_else(|e| e.into_inner()) = Some(tools);
                    }
                    // MAO_UI_PREVIEW=bankrules: the same window at its bank page, two rules, the bank open.
                    if preview.as_deref() == Some("bankrules") {
                        let mut tools = extras::Extras::default();
                        tools.bag_rules.open = true;
                        tools.bag_rules.page = bagrules::Page::Bank;
                        tools.bag_rules.preview = Some(bagrules::sample());
                        tools.bag_rules.preview_bank = Some(bankrules::sample());
                        *hud.extras_preview.lock().unwrap_or_else(|e| e.into_inner()) = Some(tools);
                    }
                    // MAO_UI_PREVIEW=allbags (MAO_BAGS=<file>, MAO_BAGS_FIND=<text>, MAO_BAGS_KIND=<n>): the view over
                    // all bags, of a character read from the file's lines (`allbags::preview_from`).
                    if preview.as_deref() == Some("allbags") {
                        let mut tools = extras::Extras::default();
                        let text = std::env::var("MAO_BAGS").ok().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
                        let name = |id: u32| db.get(mao_formats::resource::Id { kind: mao_formats::item::TEMPLATE, instance: id }).ok().flatten().and_then(|d| mao_formats::item::Item::parse(&d)).map_or_else(|| format!("Item {id}"), |t| t.name);
                        tools.allbags.preview = Some(allbags::preview_from(&text, &name));
                        tools.allbags.text = std::env::var("MAO_BAGS_FIND").unwrap_or_default();
                        tools.allbags.kind = std::env::var("MAO_BAGS_KIND").ok().and_then(|k| k.parse().ok());
                        tools.allbags.open = true;
                        *hud.extras_preview.lock().unwrap_or_else(|e| e.into_inner()) = Some(tools);
                    }
                    // MAO_UI_PREVIEW=find (MAO_FIND=<text>): the item finder over two sample characters.
                    if preview.as_deref() == Some("find") {
                        let mut tools = extras::Extras::default();
                        tools.finder.preview = Some(itemindex::sample_at(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) - 600));
                        tools.finder.look_for(&std::env::var("MAO_FIND").unwrap_or_else(|_| "pistol".to_string()));
                        *hud.extras_preview.lock().unwrap_or_else(|e| e.into_inner()) = Some(tools);
                    }
                    // MAO_UI_PREVIEW=implants (MAO_IMPLANT_TAB=<n>): the implant designer on a set that climbs, made of
                    // the game's own clusters for Treatment and the abilities, held against made-up stats.
                    if preview.as_deref() == Some("implants") {
                        if let Ok(db) = mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(game)) {
                            let data = std::sync::Arc::new(implants::Data::read(std::sync::Arc::new(db)));
                            let (design, stats) = implants::sample(&data);
                            let mut tools = extras::Extras::default();
                            tools.implants.set_preview(data, stats, design, std::env::var("MAO_IMPLANT_TAB").ok().and_then(|t| t.parse().ok()).unwrap_or(0));
                            *hud.extras_preview.lock().unwrap_or_else(|e| e.into_inner()) = Some(tools);
                        }
                    }
                    // MAO_PAD=wheel[:<slice>] | pointer | r2 | l2 (with any preview): what the controller shows over the game.
                    if let Ok(pad) = std::env::var("MAO_PAD") {
                        hud.pad = match pad.split_once(':').map_or((pad.as_str(), None), |(a, b)| (a, b.parse().ok())) {
                            ("wheel", slice) => gamepad::Shown { wheel: Some(slice), ..Default::default() },
                            ("pointer", _) => gamepad::Shown { mode: gamepad::Mode::Pointer, ..Default::default() },
                            ("r2", _) => gamepad::Shown { trigger: Some(true), ..Default::default() },
                            ("l2", _) => gamepad::Shown { trigger: Some(false), ..Default::default() },
                            _ => Default::default(),
                        };
                    }
                    // MAO_UI_PREVIEW=search (MAO_SEARCH=<text>, MAO_SEARCH_ROW=<n>): the search bar over made-up things.
                    if preview.as_deref() == Some("search") {
                        let mut tools = extras::Extras::default();
                        tools.search.look_for(&std::env::var("MAO_SEARCH").unwrap_or_default());
                        tools.search.set_entries(search::sample());
                        tools.search.preview(std::env::var("MAO_SEARCH_ROW").ok().and_then(|n| n.parse().ok()).unwrap_or(0));
                        *hud.extras_preview.lock().unwrap_or_else(|e| e.into_inner()) = Some(tools);
                    }
                    // MAO_UI_PREVIEW=crafting (MAO_CRAFT=<text to find>, MAO_CRAFT_PAGE=<a name>): the tradeskill guide
                    // read from the game's items; MAO_CRAFT_SAMPLE=1: over a made-up guide, things owned and tried.
                    if preview.as_deref() == Some("crafting") {
                        let mut tools = extras::Extras::default();
                        let sample = craftguide::sample();
                        tools.crafting.preview = Some(if std::env::var_os("MAO_CRAFT_SAMPLE").is_some() { sample } else { (std::sync::Arc::new(mao_formats::crafting::Guide::of_database(&db)), sample.1, Default::default()) });
                        tools.crafting.look_for(&std::env::var("MAO_CRAFT").unwrap_or_default());
                        tools.crafting.page = std::env::var("MAO_CRAFT_PAGE").ok();
                        *hud.extras_preview.lock().unwrap_or_else(|e| e.into_inner()) = Some(tools);
                    }
                    // MAO_ALERT=<text> (with any preview): an error box with the text (`chrome::alert`).
                    if let Ok(text) = std::env::var("MAO_ALERT") {
                        chrome::alert(text);
                    }
                    // MAO_UI_PREVIEW=loading: the loading screen (fully shown).
                    if preview.as_deref() == Some("loading") {
                        loading::begin(std::time::Duration::ZERO, loading::FADE_OUT);
                    }
                    if preview.as_deref() == Some("perks") {
                        let ids: Vec<u32> = std::env::var("MAO_PERKS").unwrap_or_default().split(',').filter_map(|t| t.trim().parse().ok()).collect();
                        hud.perk_state = perks::PerkState { catalog: perks::catalog(&db), owned: ids, server_offset: 0 };
                        for (stat, value) in [(54, 150), (60, 1), (4, 1), (389, 0x1e), (169, 12)] {
                            hud.stats.entry(stat).or_insert(value);
                        }
                        for (stat, value) in std::env::var("MAO_PERK_STATS").unwrap_or_default().split(',').filter_map(|t| t.split_once(':')).filter_map(|(s, v)| Some((s.trim().parse::<u32>().ok()?, v.trim().parse::<i64>().ok()?))) {
                            hud.stats.insert(stat, value);
                        }
                        let mut window = perks::PerksWindow::default();
                        window.open = true;
                        window.select_tab(std::env::var("MAO_PERK_TAB").ok().and_then(|t| t.parse().ok()).unwrap_or(0));
                        *hud.perks_preview.lock().unwrap_or_else(|e| e.into_inner()) = Some(window);
                    }
                    // (MAO_UI_PREVIEW=vehicles: the vehicles window on the research preview's data, every captured global
                    // goal finished)
                    if preview.as_deref() == Some("research") || preview.as_deref() == Some("vehicles") {
                        let (stats, perks, global) = research::preview_data();
                        hud.perk_state = perks::PerkState { catalog: perks::catalog(&db), owned: Vec::new(), server_offset: 0 };
                        hud.stats.extend(stats);
                        research::entered(perks);
                        research::set_global(global);
                    }
                    if preview.as_deref() == Some("nanos") {
                        let ids: Vec<u32> = std::env::var("MAO_PROGRAMS").unwrap_or_default().split(',').filter_map(|t| t.trim().parse().ok()).collect();
                        hud.programs = nanoprograms::describe(&db, &textures, &ids);
                        let mut window = nanoprograms::ProgramsWindow::default();
                        window.open = true;
                        // (MAO_PROGRAMS_SCHOOL=<0..6>: the school's list shown, 6 the hidden ones; MAO_PROGRAMS_HIDDEN=<id,...>)
                        if let Some(school) = std::env::var("MAO_PROGRAMS_SCHOOL").ok().and_then(|s| s.parse().ok()) {
                            window.select(school);
                        }
                        if let Ok(ids) = std::env::var("MAO_PROGRAMS_HIDDEN") {
                            window.hidden = Some(ids.split(',').filter_map(|t| t.trim().parse().ok()).collect());
                        }
                        // (MAO_PROGRAMS_LIST=1: in list mode, out of the column at the right edge)
                        if std::env::var_os("MAO_PROGRAMS_LIST").is_some() {
                            window.list = Some(true);
                            rollup::undock("Nano programs");
                            window.start = Some((egui::pos2(40.0, 150.0), egui::vec2(880.0, 230.0)));
                        }
                        *hud.programs_preview.lock().unwrap_or_else(|e| e.into_inner()) = Some(window);
                    }
                    if preview.as_deref() == Some("friends") {
                        hud.friends = std::env::var("MAO_FRIENDS")
                            .unwrap_or_default()
                            .split(',')
                            .enumerate()
                            .filter_map(|(i, e)| {
                                // (`name:1` online, `name:0` offline, `name:r` one of the recent messages; marks after it
                                // are the preview's, `ui.rs`)
                                let (name, online) = e.split_once(':')?;
                                let online = online.trim();
                                Some(friends::Friend { id: i as u32 + 1, name: name.trim().to_string(), online: online.starts_with('1'), recent: online.starts_with('r') })
                            })
                            .collect();
                        let mut window = friends::FriendsWindow::default();
                        window.open = true;
                        window.demo = std::env::var_os("MAO_FRIENDS_MENU").is_some();
                        *hud.friends_preview.lock().unwrap_or_else(|e| e.into_inner()) = Some(window);
                    }
                    if preview.as_deref() == Some("chat") {
                        use chatwindow::{Kind, Line};
                        let mut window = chatwindow::ChatWindow::default();
                        window.push(Line::new(Kind::System, "Welcome to AnarchyOnline"));
                        window.push(Line::new(Kind::Channel, "[Clan OOC] Mothra: anyone want to team?").with_markup(&format!("[{}] {}: ", chatwindow::group_link("Clan OOC"), chatwindow::name_link("Mothra")), "anyone want to team?").in_group("Clan OOC"));
                        // (MAO_CHAT_AFK=<text>: away with that message, or with the box when it is empty)
                        if let Ok(text) = std::env::var("MAO_CHAT_AFK") {
                            window.names.own = "Tester".into();
                            let _ = window.run(&format!("/afk {text}"));
                        }
                        window.push(Line { kind: Kind::Tell, text: "[Scurlock]: hey, got a minute?".into(), from: Some("Scurlock".into()), markup: None, group: String::new(), at: None }.with_markup(&format!("[{}]: ", chatwindow::name_link("Scurlock")), "hey, got a minute?"));
                        // (MAO_CHAT_TELL=<name>: that character's tell window open)
                        if let Ok(name) = std::env::var("MAO_CHAT_TELL") {
                            window.open_tell(&name);
                        }
                        let _ = window.run("/tell Scurlock sure, what's up");
                        window.push(Line::new(Kind::Channel, "[Tour Announcements] The shuttle to Newland leaves in five minutes").in_group("Tour Announcements"));
                        // (fight lines, each of its group)
                        for line in [feedback::attack(feedback::Who::Named("Rollerrat", false), feedback::Who::You, -49, 92, 3), feedback::attack(feedback::Who::You, feedback::Who::Named("Rollerrat", false), -7, 92, 3), feedback::miss(feedback::Who::Named("Rollerrat", false), feedback::Who::You, None), Some(feedback::executing("Lifeblood"))].into_iter().flatten() {
                            window.push(Line::new(Kind::Combat, line));
                        }
                        // (MAO_CHAT_TAB=<n>: the tab shown; MAO_CHAT_MENU=main|talk|public|combat: a menu open)
                        window.demo = Some((std::env::var("MAO_CHAT_TAB").ok().and_then(|t| t.parse().ok()).unwrap_or(0), std::env::var("MAO_CHAT_MENU").unwrap_or_default()));
                        // (a line with markup: a coloured word and an item link, as the server sends them)
                        let raw = "selling <a href=\"itemref://200653/200653/1\">Training Pistol</a>, <font color=#ffcc00>cheap</font>";
                        window.push(Line::new(Kind::Channel, format!("[Trade] Mothra: {}", mao_net::chat::plain(raw))).with_markup("[Trade] Mothra: ", raw).in_group("Trade"));
                        // (MAO_CHAT_LINE=<text>: a line of the server's as it comes, markup and all; `\n` in it is a
                        // line's end)
                        if let Ok(raw) = std::env::var("MAO_CHAT_LINE") {
                            let raw = raw.replace("\\n", "\n");
                            window.push(Line::new(Kind::System, mao_net::chat::plain(&raw)).with_markup("", &raw));
                        }
                        if let Ok(text) = std::env::var("MAO_CHAT_INPUT") {
                            window.type_text(&text);
                        }
                        *hud.chat_preview.lock().unwrap_or_else(|e| e.into_inner()) = Some(window);
                    }
                    if preview.as_deref() == Some("map") {
                        // MAO_UI_PREVIEW=map: walk a path through the playfield, revealing the map as the game would.
                        // MAO_TOWERS=<capture dump.txt>: the playfield's captured tower list (`PlayfieldAllTowers`), the
                        // character at its first tower; MAO_LAND_CONTROL as well: the land-control view on (the map's bitmap,
                        // the circles, the district).
                        if let Some(dump) = std::env::var_os("MAO_TOWERS") {
                            let text = std::fs::read_to_string(dump).unwrap_or_default();
                            let identity = format!("identity (9c50,{number:x}) ");
                            let hex = |h: &str| (0..h.len() / 2).filter_map(|i| u8::from_str_radix(h.get(2 * i..2 * i + 2)?, 16).ok()).collect::<Vec<u8>>();
                            if let Some(towers) = text.lines().filter(|l| l.contains(" kind 55220726 ") && l.contains(&identity)).find_map(|l| mao_net::landcontrol::all_towers(&hex(l.split("bytes: ").nth(1)?)))
                                && let Some(first) = towers.first()
                            {
                                hud.position = Some(first.position);
                                hud.towers = towers;
                            }
                        }
                        // (the playfield's land-control map and the district at the character, as the network thread finds them)
                        let object = db.get(mao_formats::resource::Id { kind: mao_formats::landcontrolmap::KIND, instance: number }).ok().flatten();
                        hud.land_map = object.and_then(|o| mao_formats::landcontrolmap::parse(&o)).map(std::sync::Arc::new);
                        hud.lc_district = sounds::DistrictMap::load(&db, number).and_then(|d| d.land_control_info(hud.position.unwrap_or_default(), None));
                        let area = net::load_area(game, &db, number)?;
                        let (cx, cz) = (hud.position.map_or(449.0, |p| p[0]), hud.position.map_or(313.0, |p| p[2]));
                        let mut builder = automap::MapBuilder::new(area.terrain.as_deref(), [cx, 8.0, cz], number);
                        let mut map = automap::AutoMap::default();
                        let offset = area.terrain.as_deref().map_or(0.0, |t| 8.0 - t.height_at(cx, cz, t.height_scale));
                        for step in 0..30 {
                            let (x, z) = (cx - 90.0 + step as f32 * 6.0, cz - 60.0 + (step as f32 * 0.4).sin() * 40.0);
                            if let Some(patch) = builder.reveal([x, 8.0, z], area.terrain.as_deref(), offset, &area.collision) {
                                map.apply(patch);
                            }
                        }
                        if let Some(patch) = builder.reveal([cx, 8.0, cz], area.terrain.as_deref(), offset, &area.collision) {
                            map.apply(patch);
                        }
                        map.overlay = std::env::var_os("MAO_MAP_OVERLAY").is_some();
                        map.land_control = std::env::var_os("MAO_LAND_CONTROL").is_some();
                        hud.heading = 0.6;
                        hud.camera_yaw = 4.0;
                        hud.map_dots = vec![([cx + 20.0, cz + 10.0], automap::DotKind::Player), ([cx - 15.0, cz + 25.0], automap::DotKind::Hostile), ([cx + 5.0, cz - 30.0], automap::DotKind::Friendly)];
                        *hud.map_preview.lock().unwrap_or_else(|e| e.into_inner()) = Some(map);
                    }
                    // (the shortcut bar's preview takes the action icons from here)
                    if preview.as_deref() == Some("shortcutbar") {
                        let mut window = actions::ActionsWindow::default();
                        window.load_icons(&textures.clone_handle());
                        *hud.actions_preview.lock().unwrap_or_else(|e| e.into_inner()) = Some(window);
                    }
                    if preview.as_deref() == Some("actions") {
                        let mut window = actions::ActionsWindow::default();
                        window.open = true;
                        // (`MAO_ACTION_TOGGLES=1`: fighting, sitting, walking, sneaking and camping, so every pair shows its other half)
                        if std::env::var_os("MAO_ACTION_TOGGLES").is_some() {
                            actions::set_toggles(actions::Toggles { fighting: true, sitting: true, walking: true, sneaking: true, camping: true, crawling: true });
                        }
                        window.load_icons(&textures.clone_handle());
                        *hud.actions_preview.lock().unwrap_or_else(|e| e.into_inner()) = Some(window);
                    }
                    if preview.as_deref() == Some("npcchat") {
                        // A conversation as the server's messages would give it.
                        use npcchat::Event;
                        let mut window = npcchat::NpcChatWindow::default();
                        window.own_name = "Sadlee".into();
                        let npc = (0xc350, 0x1234);
                        window.apply(Event::Open(npc, "Miir Specialist".into()));
                        window.apply(Event::Text(npc, 0, "Welcome, friend. The Omni-Tek tailors have the finest coats on Rubi-Ka.\nWhat can I do for you?".into()));
                        window.apply(Event::Text(npc, 2, "Tell me about the coats.".into()));
                        window.apply(Event::Text(npc, 0, "Every one is cut for the climate of Omni-1.".into()));
                        window.apply(Event::Text(npc, 4, "smiles proudly.".into()));
                        window.apply(Event::Answers(npc, vec!["What does a trenchcoat cost?".into(), "Do you have anything for a Fixer?".into(), "Goodbye.".into()]));
                        // (MAO_NPC_TRADE=1: the NPC's trade bar open, three slots)
                        if std::env::var_os("MAO_NPC_TRADE").is_some() {
                            window.apply(Event::StartTrade(npc, 3, "Bring me three Old Bones and I will reward you.".into()));
                        }
                        *hud.npc_chat_preview.lock().unwrap_or_else(|e| e.into_inner()) = Some(window);
                    }
                    // (MAO_UI_PREVIEW=trade: a trade with a player, the partner's credits in and accepted)
                    if preview.as_deref() == Some("trade") {
                        let mut window = shop::ShopWindow::default();
                        window.apply(shop::Change::PlayerOpen { partner: 0x57d8, name: "Humility".into() });
                        window.apply(shop::Change::PartnerCredits(250_000));
                        window.apply(shop::Change::Confirmed { ours: false });
                        *hud.shop_preview.lock().unwrap_or_else(|e| e.into_inner()) = Some(window);
                    }
                    if preview.as_deref() == Some("shop") {
                        // The captured stock (MAO_CAPTURE=<capture.log>) in the window.
                        if let Some(log) = std::env::var_os("MAO_CAPTURE") {
                            if let Some(value) = net::capture_message(&log.to_string_lossy(), 0x58362220) {
                                let tex = textures.clone_handle();
                                let int = |v: &mao_net::schema::Value, f: &str| v.get(f).and_then(mao_net::schema::Value::as_int).unwrap_or(0) as u32;
                                let mut window = shop::ShopWindow::default();
                                if let Some(mao_net::schema::Value::List(list)) = value.get("VendingMachineSlots") {
                                    // (Old Athens' booth template 0x184f1's rates, Computer Literacy 400)
                                    let rates = db.get(mao_formats::resource::Id { kind: mao_formats::item::TEMPLATE, instance: 0x184f1 }).ok().flatten().and_then(|d| mao_formats::item::Item::parse(&d)).map_or(shop::Rates { buy: 0, sell: 0, kind: 0 }, |t| shop::Rates::of(&t));
                                    let icon = |id: u32| tex.get(mao_formats::item::ICON_TYPE, id).map(|x| std::sync::Arc::new(gear::Icon { id, width: x.width as usize, height: x.height as usize, rgba: x.rgba }));
                                    let mut stock: Vec<shop::Slot> = list.iter().map(|s| shop::slot(&db, &icon, (int(s, "ItemLowId"), int(s, "ItemHighId"), int(s, "Quality")), rates, 400)).collect();
                                    // (`MAO_SHOP_EXTRA=<hex ids>`: more items in the stock, for a picture of rows of other rarities)
                                    stock.extend(std::env::var("MAO_SHOP_EXTRA").unwrap_or_default().split(',').filter_map(|v| u32::from_str_radix(v.trim(), 16).ok()).map(|id| shop::slot(&db, &icon, (id, id, 1), rates, 400)));
                                    let row = |i: usize| stock.get(i).map(|s| shop::Row { item: [0xc75b, 0xc000021c, 0x6f, i as u32], name: s.name.clone(), icon: s.icon.clone(), count: 1, quality: s.quality, price: s.price, rarity: s.rarity });
                                    let bought: Vec<shop::Row> = [0, 2].into_iter().filter_map(row).collect();
                                    window.set(shop::ShopState { shop: (0xc75b, 0xc000021c), name: "Clan Basic Startup Equipment".into(), stock, buy_only: std::env::var_os("MAO_SHOP_BUY_ONLY").is_some() });
                                    for r in bought {
                                        window.apply(shop::Change::Bought(r));
                                    }
                                }
                                *hud.shop_preview.lock().unwrap_or_else(|e| e.into_inner()) = Some(window);
                                // (MAO_SHOP_GEAR=1: the capture's inventory open beside it, to drag from)
                                if std::env::var_os("MAO_SHOP_GEAR").is_some() {
                                    hud.gear = net::capture_entries(&log.to_string_lossy()).map(|e| gear::from_entries(&db, &textures, &e, 220)).unwrap_or_default();
                                    hud.gear_open = true;
                                }
                            }
                        }
                    }
                    // MAO_UI_PREVIEW=inspect + MAO_CAPTURE=<capture.log>: the inspect window on that session's worn items.
                    if preview.as_deref() == Some("inspect")
                        && let Some(log) = std::env::var_os("MAO_CAPTURE")
                    {
                        let worn: Vec<mao_net::inventory::Entry> = net::capture_entries(&log.to_string_lossy()).map(|e| e.into_iter().filter(|e| e.worn()).collect()).unwrap_or_default();
                        hud.inspected = (1, "Sadlee".into(), gear::from_entries(&db, &textures, &worn, 220));
                    }
                    if preview.as_deref() == Some("team") {
                        team::with(|t| {
                            for (k, (name, hp, np)) in [("Nihiltech", 0.9, 0.5), ("Sadlee", 0.4, 0.8), ("Humility", 1.0, 1.0)].into_iter().enumerate() {
                                let m = t.member(k as u32 + 1);
                                m.name = name.into();
                                m.level = 12;
                                m.health = ((1000.0 * hp) as i64, 1000);
                                m.nano = ((1000.0 * np) as i64, 1000);
                            }
                        });
                    }
                    if preview.as_deref() == Some("tip") {
                        // Two tips (the second shown, with Previous Tip).
                        tips::trigger("OnStartingAttack", "");
                        tips::trigger("OnInvitedToTeam", "");
                    }
                    if preview.as_deref() == Some("mail") {
                        // The recipient's inbox and the opened mail from the capture (the bytes are in mao_net::mail's tests).
                        let hex = |s: &str| -> Vec<u8> { (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect() };
                        let mut window = mailbox::MailWindow::sample();
                        window.message.open = false;
                        if let (Some(entries), Some(mail)) = (
                            mao_net::mail::parse_list(&hex("000000000007e200000000015600060004bc80000a436f6e6a656374757265000b68656c6c6f2074686572656adadeb66aed53b60000002801")),
                            mao_net::mail::parse_mail(&hex("00000200000000015600060004bc80000a436f6e6a656374757265000b68656c6c6f2074686572656adadeb66aed53b6000000280000009c4000035501000355010000006400000000000000010000")),
                        ) {
                            window.set_entries(entries);
                            window.selected = Some(mail.id);
                            // (the mail opened in the message window; MAO_MAIL_COMPOSE=1: a new one instead)
                            if std::env::var_os("MAO_MAIL_COMPOSE").is_some() {
                                window.message.compose("muggles", "hi");
                            } else {
                                window.message.read(mail.id);
                            }
                            let tex = textures.clone_handle();
                            let item = db.get(mao_formats::resource::Id { kind: mao_formats::item::TEMPLATE, instance: 0x35501 }).ok().flatten().and_then(|d| mao_formats::item::Item::parse(&d)).map(|t| {
                                let icon = t.icon().and_then(|id| tex.get(mao_formats::item::ICON_TYPE, id).map(|x| std::sync::Arc::new(gear::Icon { id, width: x.width as usize, height: x.height as usize, rgba: x.rgba })));
                                (t.name, icon)
                            });
                            window.opened = Some(mailbox::Opened { mail, item });
                        }
                        *hud.mail_preview.lock().unwrap_or_else(|e| e.into_inner()) = Some(window);
                    }
                    if preview.as_deref() == Some("missionlog") {
                        // The captured mission log (MAO_CAPTURE=<capture.log>, its first `QuestFullUpdate`) in the journal.
                        if let Some(log) = std::env::var_os("MAO_CAPTURE")
                            && let Some(value) = net::capture_message(&log.to_string_lossy(), 0x465a4061)
                        {
                            let textures2 = textures.clone_handle();
                            let icon = |id: u32| textures2.get(mao_formats::item::ICON_TYPE, id).map(|x| std::sync::Arc::new(gear::Icon { id, width: x.width as usize, height: x.height as usize, rgba: x.rgba }));
                            let mut window = missionlog::MissionLog::default();
                            window.open = true;
                            window.set(missionlog::missions_from(&value, &icon));
                            *hud.mission_log_preview.lock().unwrap_or_else(|e| e.into_inner()) = Some(window);
                        }
                    }
                    if preview.as_deref() == Some("tracker") {
                        // The mission tracker on the missions of captures (MAO_CAPTURE=<capture.log>[;<another>], every
                        // `QuestFullUpdate` of theirs, each mission once as it was last told); MAO_TRACKER_PICK=<n> picks
                        // the n-th, MAO_TRACKER_ONLY=<part of a title> keeps the missions whose title has it.
                        let textures2 = textures.clone_handle();
                        let icon = |id: u32| textures2.get(mao_formats::item::ICON_TYPE, id).map(|x| std::sync::Arc::new(gear::Icon { id, width: x.width as usize, height: x.height as usize, rgba: x.rgba }));
                        let mut missions: Vec<missionlog::Mission> = Vec::new();
                        for log in std::env::var("MAO_CAPTURE").unwrap_or_default().split(';').filter(|l| !l.is_empty()) {
                            for value in net::capture_messages(log, 0x465a4061, usize::MAX) {
                                for m in missionlog::missions_from(&value, &icon) {
                                    missions.retain(|had| had.id != m.id);
                                    missions.push(m);
                                }
                            }
                        }
                        if let Ok(only) = std::env::var("MAO_TRACKER_ONLY") {
                            missions.retain(|m| only.split(';').any(|part| m.description.contains(part) || m.title.contains(part)));
                        }
                        let names: std::collections::HashMap<u32, String> = mao_formats::playfield::all(&db).into_iter().map(|p| (p.number, p.name.trim().to_string())).collect();
                        let terminal = |playfield: u32, instance: u32| table_dynels(&db, playfield).into_iter().find(|d| d.0 == missionlog::TERMINAL_TYPE && d.1 == instance).map(|d| d.2);
                        let reward = |low: u32| {
                            let template = db.get(mao_formats::resource::Id { kind: mao_formats::item::TEMPLATE, instance: low }).ok().flatten().and_then(|d| mao_formats::item::Item::parse(&d))?;
                            Some((template.name.clone(), template.icon().and_then(icon)))
                        };
                        missionlog::fill(&mut missions, &names, &terminal, &reward);
                        let mut window = missionlog::MissionLog::default();
                        window.tracker_open = true;
                        window.set(missions);
                        window.pick(std::env::var("MAO_TRACKER_PICK").ok().and_then(|v| v.parse().ok()).unwrap_or(0));
                        *hud.mission_log_preview.lock().unwrap_or_else(|e| e.into_inner()) = Some(window);
                    }
                    if preview.as_deref() == Some("planetmap") {
                        // The planet map over the playfield shown (MAO_WAYPOINT=pf,x,z for a waypoint).
                        let mut window = planetwindow::PlanetWindow::default();
                        window.toggle();
                        hud.playfield = number;
                        hud.waypoint = std::env::var("MAO_WAYPOINT").ok().and_then(|v| {
                            let p: Vec<f32> = v.split(',').filter_map(|n| n.trim().parse().ok()).collect();
                            (p.len() == 3).then(|| (p[0] as u32, [p[1], 0.0, p[2]]))
                        });
                        *hud.planet_preview.lock().unwrap_or_else(|e| e.into_inner()) = Some(window);
                    }
                    if preview.as_deref() == Some("mission") {
                        // The captured offers (MAO_CAPTURE=<capture.log>) in the window.
                        if let Some(log) = std::env::var_os("MAO_CAPTURE") {
                            let textures2 = textures.clone_handle();
                            let item = |low: i64| {
                                let t = db.get(mao_formats::resource::Id { kind: mao_formats::item::TEMPLATE, instance: low as u32 }).ok().flatten().and_then(|d| mao_formats::item::Item::parse(&d))?;
                                let icon = t.icon().and_then(|id| textures2.get(mao_formats::item::ICON_TYPE, id).map(|x| std::sync::Arc::new(gear::Icon { id, width: x.width as usize, height: x.height as usize, rgba: x.rgba })));
                                Some((t.name, icon))
                            };
                            let icon = |id: u32| textures2.get(mao_formats::item::ICON_TYPE, id).map(|x| std::sync::Arc::new(gear::Icon { id, width: x.width as usize, height: x.height as usize, rgba: x.rgba }));
                            if let Some(value) = net::capture_quest_alternative(&log.to_string_lossy()) {
                                let mut window = mission::MissionWindow::default();
                                window.open = true;
                                // (MAO_MISSION_ITEMS / MAO_MISSION_PLACES: the helper's lists, `;` between the lines)
                                window.set_helper(&std::env::var("MAO_MISSION_ITEMS").unwrap_or_default().replace(';', "
"), &std::env::var("MAO_MISSION_PLACES").unwrap_or_default().replace(';', "
"), false, mission::DEFAULT_LIMIT);
                                let places: std::collections::HashMap<u32, String> = mao_formats::playfield::all(&db).into_iter().map(|p| (p.number, p.name.trim().to_string())).collect();
                                let mut offers = mission::offers_from(&value, &item, &icon);
                                for offer in &mut offers {
                                    offer.playfield = places.get(&offer.destination.0).cloned().unwrap_or_default();
                                }
                                window.set_offers(offers);
                                window.selected = Some(3);
                                *hud.mission_preview.lock().unwrap_or_else(|e| e.into_inner()) = Some(window);
                            }
                        }
                    }
                    if preview.as_deref() == Some("whompah") {
                        hud.whompah_open = true;
                        hud.destinations = mao_net::destinations::parse(&{
                            let hex = "000000c79c00000227000023790000001b000a53747978204d61676d61010100000015000e436861727265642047726f6f7665010100000019000f4e6f727468206f6620597574746f7301010000001f001157657374206f6620506572646974696f6e0101";
                            (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>()
                        });
                    }
                    // MAO_UI_PREVIEW=macro: a hotbar with two text macros (`/macro`): a macro's picture is its name.
                    if preview.as_deref() == Some("macro") {
                        let mut bars = hotbar::Hotbars::default();
                        bars.add(0, 0, hotbar::Action::Attack, 2.0);
                        bars.add(0, 1, hotbar::Action::Macro { id: 1, name: "Assist".into() }, 0.0);
                        bars.add(0, 2, hotbar::Action::Macro { id: 2, name: "Heal pet".into() }, 0.0);
                        hud.preview_hotbars = bars;
                    }
                    if preview.as_deref() == Some("hotbar") {
                        // A sample: stims then an attack in slot 1 (the stim cooling down, so the attack shows), a recharger in slot 2.
                        if let Some(log) = std::env::var_os("MAO_CAPTURE") {
                            hud.gear = net::capture_entries(&log.to_string_lossy()).map(|e| gear::from_entries(&db, &textures, &e, 220)).unwrap_or_default();
                            let pick = |name: &str| hud.gear.iter().find(|i| i.name.starts_with(name)).map(|i| hotbar::Action::Item { id: i.item_id, name: i.name.clone(), icon: i.icon.as_ref().map(|c| c.id) });
                            let mut bars = hotbar::Hotbars::default();
                            if let Some(stim) = pick("Health and Nano Stim") {
                                bars.add(0, 0, stim, 6.0);
                            }
                            bars.add(0, 0, hotbar::Action::Attack, 2.0);
                            if let Some(recharger) = pick("Health and Nano Recharger") {
                                bars.add(0, 1, recharger.clone(), 10.0);
                                bars.add(0, 1, recharger, 10.0);
                            }
                            bars.slot_mut(0, 0).entries[0].ready_at = 4.0;
                            bars.slot_mut(0, 1).entries[0].ready_at = 3.5;
                            bars.slot_mut(0, 1).entries[1].ready_at = 5.0;
                            hud.preview_hotbars = bars;
                        }
                    }
                    if preview.as_deref() == Some("gear") || preview.as_deref() == Some("towerbuild") {
                        if let Some(log) = std::env::var_os("MAO_CAPTURE") {
                            hud.gear = net::capture_entries(&log.to_string_lossy()).map(|e| gear::from_entries(&db, &textures, &e, 220)).unwrap_or_default();
                            hud.gear_open = true;
                        }
                        // MAO_ENTRIES=<file of `slot low high quality` lines> (what MAO_STATS prints as `worn`): a live character's items.
                        if let Some(file) = std::env::var_os("MAO_ENTRIES") {
                            let entries: Vec<mao_net::inventory::Entry> = std::fs::read_to_string(file)
                                .unwrap_or_default()
                                .lines()
                                .filter_map(|l| {
                                    let v: Vec<u32> = l.split_whitespace().filter_map(|x| x.parse().ok()).collect();
                                    // (a fifth number is how many: a stack)
                                    let (slot, low_id, high_id, quality, count) = match v[..] {
                                        [slot, low_id, high_id, quality] => (slot, low_id, high_id, quality, 1),
                                        [slot, low_id, high_id, quality, count] => (slot, low_id, high_id, quality, count as u16),
                                        _ => return None,
                                    };
                                    Some(mao_net::inventory::Entry { slot, flags: 1, count, container: (0, 0), low_id, high_id, quality, extra: 0 })
                                })
                                .collect();
                            hud.gear = gear::from_entries(&db, &textures, &entries, std::env::var("MAO_LEVEL").ok().and_then(|l| l.parse().ok()).unwrap_or(220));
                            // MAO_COMPARE=<`stat stored shown` file>: the character's shown stats, to colour the requirements.
                            if let Some(t) = std::env::var_os("MAO_COMPARE").and_then(|f| std::fs::read_to_string(f).ok()) {
                                hud.stats = t.lines().filter_map(|l| { let v: Vec<i64> = l.split_whitespace().take(3).filter_map(|x| x.parse().ok()).collect(); (v.len() == 3).then(|| (v[0] as u32, v[2])) }).collect();
                            }
                            hud.gear_open = true;
                        }
                    }
                    viewer::headless_with(&model, &textures, out, Some((&hud, preview.as_deref() == Some("options"))))
                }
                [flag, out] if flag == "--image" => viewer::headless(&model, &textures, out),
                [] => viewer::window(model, textures, None),
                _ => Err("unknown arguments".into()),
            };
        }
    }
    // A player: <game> player <breed> <sex> <animation> [--image out.png [ms]]
    if let [game, word, breed, sex, animation, rest @ ..] = args {
        if word == "player" {
            let db = Arc::new(ResourceDatabase::open_game(Path::new(game)).map_err(|e| e.to_string())?);
            let image = match rest {
                [flag, out] if flag == "--image" => Some((out.as_str(), 0.0)),
                [flag, out, ms] if flag == "--image" => Some((out.as_str(), ms.parse().map_err(|_| "bad time")?)),
                _ => None,
            };
            // (an animation by number, or by file name such as male_idle-stand_01_01.ani)
            let animation = match number(animation) {
                Some(n) => n,
                None => {
                    let index = mao_formats::instances::Instances::parse(&db.get(Id { kind: 0xf424a, instance: 1 }).map_err(|e| e.to_string())?.ok_or("no index")?).map_err(|e| e.to_string())?;
                    index.find(0xf6953, animation).ok_or("bad animation")?
                }
            };
            return anim::player(db, breed.parse().map_err(|_| "bad breed")?, sex.parse().map_err(|_| "bad sex")?, animation, image);
        }
    }
    // A character mesh with an animation: <game> <mesh type> <mesh> <animation> [--image out.png [ms]]
    if let [game, kind, mesh, animation, rest @ ..] = args {
        if let (Some(k), Some(m), Some(a)) = (number(kind), number(mesh), number(animation)) {
            if matches!(k, 0xf6952 | 0xf696b) {
                let db = Arc::new(ResourceDatabase::open_game(Path::new(game)).map_err(|e| e.to_string())?);
                let image = match rest {
                    [flag, out] if flag == "--image" => Some((out.as_str(), 0.0)),
                    [flag, out, ms] if flag == "--image" => Some((out.as_str(), ms.parse().map_err(|_| "bad time")?)),
                    _ => None,
                };
                return anim::run(db, k, m, a, image);
            }
        }
    }
    let (game, kind, instance, rest) = match args {
        [game, kind, instance, rest @ ..] => (game, kind, instance, rest),
        _ => return Err("usage: mao-client <game dir> <mesh type> <instance> [--image out.png]".into()),
    };
    let db = Arc::new(ResourceDatabase::open_game(Path::new(game)).map_err(|e| e.to_string())?);
    let id = Id { kind: number(kind).ok_or("bad type")?, instance: number(instance).ok_or("bad instance")? };
    let model = if matches!(id.kind, 0xf6952 | 0xf696b) { load_cat(&db, id)? } else { load_model(&db, id)? };
    let textures = Textures::new(db);
    match rest {
        [flag, out] if flag == "--image" => viewer::headless(&model, &textures, out),
        [] => viewer::window(model, textures, None),
        _ => Err("unknown arguments".into()),
    }
}

fn main() -> ExitCode {
    // The display flags are read by the settings (settings.rs); the commands never see them.
    let mut args: Vec<String> = Vec::new();
    let mut raw = std::env::args().skip(1);
    while let Some(arg) = raw.next() {
        if matches!(arg.as_str(), "--window-mode" | "--width" | "--height") {
            raw.next();
        } else {
            args.push(arg);
        }
    }
    // (the two runs a player makes, the launcher and the game it starts, leave a crash log: `crash.rs`)
    // (the launcher's own window too, `launch`: it left nothing behind when it went, and it is what a player starts)
    let part = if args.is_empty() || args.last().map(String::as_str) == Some("launch") && args.len() <= 2 {
        Some("launch-window")
    } else if args.get(1).map(String::as_str) == Some("play") {
        Some("launcher")
    } else if args.first().map(String::as_str) == Some("net") && args.get(2).map(String::as_str) == Some("enter") {
        Some("game")
    } else {
        None
    };
    if let Some(part) = part {
        crash::start(part, &args);
    }
    match run(&args) {
        Ok(()) => {
            if let Some(part) = part {
                crash::end(part, None);
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("mao-client: {e}");
            if let Some(part) = part {
                crash::end(part, Some(&e));
                // (the launcher and the login have no other way to say why they went: the game's window has its own)
                if part != "game" {
                    crash::tell(&e);
                }
            }
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod table_tests {
    /// `MAO_GAME`: Old Athens' (540) dynel table gives its vending machines a model (their template's mesh) and lists
    /// its mission booths and mail terminals by name for the mouse.
    #[test]
    fn old_athens_has_terminals_for_one_and_for_a_team() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap();
        let kinds = super::mission_terminals(&db, 540);
        // (a clan city: the clans' terminals, 5 for one's own missions and 6 for a team's, as many of each)
        let (own, team) = (kinds.values().filter(|&&k| k == 5).count(), kinds.values().filter(|&&k| k == 6).count());
        assert!(own > 0 && own == team, "{kinds:?}");
        assert!(kinds.values().all(|&k| k == 5 || k == 6), "{kinds:?}");
        // (each is one of the table's mission terminals)
        let table = super::table_dynels(&db, 540);
        assert!(kinds.keys().all(|n| table.iter().any(|d| d.0 == 0xdac1 && d.1 == *n)));
    }

    #[test]
    fn old_athens_machines_come_from_the_table() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap();
        let props = super::static_props(&db, 540);
        // (the vending machine at (418, 8, 458), template 0x184f1)
        assert!(props.iter().any(|(_, p, _)| (p.1[0] - 418.0).abs() < 0.1 && (p.1[2] - 458.0).abs() < 0.1), "no vending machine model");
        let table = super::table_dynels(&db, 540);
        assert!(table.iter().any(|d| d.0 == 0xdac1));
        assert!(table.iter().any(|d| d.0 == 0xc773 && d.4 == "Mail Terminal"));
        let data = db.get(mao_formats::resource::Id { kind: mao_formats::item::TEMPLATE, instance: 0x184f1 }).unwrap().unwrap();
        let it = mao_formats::item::Item::parse(&data).unwrap();
        // (the booths' prices: 105 % to buy, 4 % to sell, no type of their own)
        assert_eq!(crate::shop::Rates::of(&it), crate::shop::Rates { buy: 105, sell: 4, kind: 0x3d });
    }
}

#[cfg(test)]
mod market_tests {
    /// `MAO_GAME`: the market terminal (0x3eea9) opens window 0, the market; the mail terminal has no such spell.
    #[test]
    fn the_market_terminal_opens_the_market() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap();
        assert_eq!(super::client_window(&db, 0x3eea9), Some(0));
        assert_eq!(super::client_window(&db, 0x913c), None);
    }
}



#[cfg(test)]
mod animation_tests {
    /// `MAO_GAME`: Old Athens' Whom-Pah (540): its doors (`whompa_entrance_default_door0`, 297462) open on approach and
    /// swing open over their animation from the shut pose they are drawn in; the booth's tower glows (its `whompa_fx`
    /// cylinders scroll their texture), so it is drawn apart; the doors carry their destination signs.
    #[test]
    fn the_whompah_doors_swing_and_its_tower_glows() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap();
        let (m, anims) = super::load_model_dynel_animated(&db, mao_formats::resource::Id { kind: 0xf6951, instance: 297462 }).unwrap();
        let a = anims[0].as_ref().unwrap();
        assert!(a.moves());
        let gap = |t: f32| a.world_at(t).0.iter().zip(&m.parts[0].world).map(|(x, y)| (x - y).abs()).fold(0.0f32, f32::max);
        assert!(gap(0.0) < 1e-4 && gap(a.length()) > 0.5);
        let doors = super::approach_doors(&db, 540);
        assert!(!doors.is_empty());
        let textures = super::static_prop_textures(&db, 540);
        assert!(textures.iter().any(|&(_, t)| t == 300598));
        // (an ICC shop's machine, "ICC Tech Supplies" in 1186, wears its template's sign)
        assert!(super::static_prop_textures(&db, 1186).iter().any(|&(_, t)| t == 297314));
        let mut moving = Vec::new();
        let mut scene = mao_formats::model::Model::default();
        super::add_props_with(&game.to_string_lossy(), &db, 540, &mut scene, Some(&mut moving));
        assert!(moving.iter().any(|p| p.part.1.texture_at(1.0).is_some()));
    }

    /// `MAO_GAME`: Arete Landing's shuttle door is told to play its animation round and round by its template (`AnimPlay`
    /// 2), so its ring runs.
    #[test]
    fn the_shuttle_door_plays_its_animation_round_and_round() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap();
        let anims = super::static_prop_anims(&db, 6553);
        eprintln!("{anims:x?}");
        let props = super::static_props(&db, 6553);
        let door = props.iter().find(|p| p.1.0 == 258035).expect("the ring's prop").0;
        assert!(anims.contains(&(door, (2, 0))), "{anims:x?}");
    }

    /// `MAO_GAME`: the ring that marks Arete Landing's shuttle door (the "Shuttle Door" template's mesh, 258035, a single
    /// frame): its root's animation lays it on the ground (about 4 m across and nearly no height, where without the
    /// animation it stood on its edge) and scrolls its texture once round in its length.
    #[test]
    fn the_shuttle_doors_ring_lies_on_the_ground_and_turns() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap();
        let (m, anims) = super::load_model_dynel_animated(&db, mao_formats::resource::Id { kind: 0xf6951, instance: 258035 }).unwrap();
        let a = anims[0].as_ref().unwrap();
        assert!(a.moves() && a.looped());
        // (the part's extent along each axis through a world matrix: row vectors)
        let extent = |w: &mao_formats::model::Matrix| {
            let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
            for v in &m.parts[0].vertices {
                for k in 0..3 {
                    let c = v.position[0] * w[k] + v.position[1] * w[4 + k] + v.position[2] * w[8 + k] + w[12 + k];
                    lo[k] = lo[k].min(c);
                    hi[k] = hi[k].max(c);
                }
            }
            [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]]
        };
        for w in [m.parts[0].world, a.world_at(1.0).0] {
            let e = extent(&w);
            assert!(e[0] > 3.0 && e[2] > 3.0 && e[1] < 0.5, "{e:?}");
        }
        let (start, half) = (a.texture_at(0.0).unwrap(), a.texture_at(a.length() / 2.0).unwrap());
        assert!((start[2] - half[2]).abs() > 0.4, "{start:?} {half:?}");
        // (its material turns alpha blending on, render state 27, and nothing else about the blend: by the pixel's alpha,
        // writing depth, with no alpha test)
        let material = &m.parts[0].material;
        assert_eq!((material.blend, material.no_z_write, material.alpha_ref), (mao_formats::model::Blend::Alpha, false, None));
    }

    /// `MAO_GAME`: a tree of Old Athens (`mcclean_tree02`, 42066): its leaves' material blends (states 27 and 22), its
    /// trunk's does not; the jungle tree 214912 has a leaf material that blends with an alpha test at a half (15, 24).
    #[test]
    fn materials_carry_their_blend_states() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap();
        use mao_formats::model::Blend;
        let tree = super::load_model(&db, mao_formats::resource::Id { kind: 0xf6951, instance: 42066 }).unwrap();
        let blends: Vec<(&str, Blend)> = tree.parts.iter().map(|p| (p.name.as_str(), p.material.blend)).collect();
        assert!(blends.contains(&("leaves", Blend::Alpha)) && blends.iter().any(|b| b.1 == Blend::None), "{blends:?}");
        let jungle = super::load_model(&db, mao_formats::resource::Id { kind: 0xf6951, instance: 214912 }).unwrap();
        assert!(jungle.parts.iter().any(|p| p.material.blend == Blend::Alpha && p.material.alpha_ref.is_some_and(|r| (r - 128.0 / 255.0).abs() < 1e-4)));
    }
}

#[cfg(test)]
mod generated_tests {
    /// `MAO_GAME`: the Whom-Pah pillar (`whompa_pillar_default.abiff`, mesh 297463) carries the connector
    /// `eff_universal_96003` at the top of its mast, 65.8 up: Old Athen's stands at (449, 8, 313), so the effect is at
    /// (449, 313, 73.8) in the viewer's world. The template is a vein (kind 3014) of six strands, 51 tall, added: the
    /// beam of light that shows a Whom-Pah from afar. Borealis has one too. So has Andromeda (ICC), where no beam is
    /// seen from the ground: its pillar stands inside the transport tower (`icc_tower3.abiff`, mesh 296252), whose roof
    /// is above the beam's top. (Past 100 units from the eye the strands grow by ln(d / 36.79), and from some 270 away
    /// the tip is over that roof, here as by the original's numbers; whether the original still shows the statel's
    /// effect from there was not read.)
    #[test]
    fn the_whom_pah_pillars_carry_their_beam() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let game = game.to_str().unwrap();
        let db = mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(game)).unwrap();
        let effects = super::statel_effects(game, &db, 540);
        let beams: Vec<_> = effects.iter().filter(|(e, _)| e.id == 96003).collect();
        assert_eq!(beams.len(), 1);
        let at = beams[0].1.at;
        assert!((at[0] - 449.0).abs() < 0.5 && (at[1] - 313.0).abs() < 0.5 && (at[2] - 73.8).abs() < 0.5, "{at:?}");
        assert_eq!(super::statel_effects(game, &db, 800).iter().filter(|(e, _)| e.id == 96003).count(), 1);
        let data = std::fs::read(std::path::Path::new(game).join("Setupf").join("gfxtweak.bin")).unwrap();
        let gfx = mao_formats::gfx::Gfx::parse(&data).unwrap();
        let groups = super::net::group_statel_effects(effects.clone(), Some(&gfx));
        let (visual, places) = groups.iter().find(|(_, places)| places.iter().any(|p| p.at == at)).expect("the beam's group");
        assert_eq!(places.len(), 1);
        // (seen from 60 away, nearer than where the strands begin to grow with the distance)
        let shells = crate::effects::placed_shells(visual, at, 30.0, [at[0], at[1] - 60.0, at[2]], [0.0, 1.0, 0.0]);
        assert_eq!(shells.len(), 1);
        assert!(shells[0].additive);
        let top = shells[0].vertices.iter().map(|v| v.position[2] - at[2]).fold(f32::MIN, f32::max);
        let wide = shells[0].vertices.iter().map(|v| (v.position[0] - at[0]).hypot(v.position[1] - at[1])).fold(0.0f32, f32::max);
        assert!((top - 51.0).abs() < 0.5 && wide > 3.0 && wide < 12.0, "{top} {wide}");
        // (the first gradient's bottom, 0x50e0ff: blue)
        assert!(shells[0].vertices.iter().any(|v| (v.colour[0] - 0x50 as f32 / 255.0).abs() < 1e-6 && v.colour[2] == 1.0));
        // Andromeda's: under the roof of the tower it stands in, by 40 units
        let icc = super::statel_effects(game, &db, 655);
        let beams: Vec<_> = icc.iter().filter(|(e, _)| e.id == 96003).collect();
        assert_eq!(beams.len(), 1);
        let foot = beams[0].1.at;
        let tower = super::placed_statels(game, &db, 655).unwrap().into_iter().find(|s| s.mesh == 296252 && (s.position[0] - foot[0]).hypot(s.position[2] - foot[1]) < 2.0).expect("the tower round the pillar");
        let object = db.get(mao_formats::resource::Id { kind: 0xf6951, instance: 296252 }).unwrap().unwrap();
        let model = mao_formats::model::build_dynel(&mao_formats::mesh::parse(&object).unwrap()).unwrap();
        let roof = model.parts.iter().flat_map(|p| p.vertices.iter().map(move |v| v.position[0] * p.world[1] + v.position[1] * p.world[5] + v.position[2] * p.world[9] + p.world[13])).fold(f32::MIN, f32::max);
        assert!((roof - 167.5).abs() < 0.5, "{roof}");
        assert!(foot[2] + top < tower.position[1] + roof - 40.0, "{} {}", foot[2] + top, tower.position[1] + roof);
    }

    /// `MAO_GAME`: the Arete Landing capture's alien ship (instance 0x20da1b, template playfield 382): its eight rooms laid out
    /// from the playfield message, and the six doors the server placed there (`DoorFullUpdate`) each on a room's edge.
    #[test]
    fn the_ship_rooms_meet_at_the_servers_doors() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let _one = BUILDING.lock().unwrap_or_else(|e| e.into_inner());
        let db = mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap();
        let hex = "00000000043fe6874041ab7ae1434d0290610000c79f00e0c856000000000000000000009c500020da1b0000c79f00e0c8560000000200030018001800800000017ec8c8c800000008000200000203000000030101000800060500000700070100000700040000000700040602000700090301000401090700ffffffffffffffff";
        let data: Vec<u8> = (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect();
        let m = mao_net::n3::Message { kind: mao_net::n3::PLAYFIELD, identity: (0x9c50, 0x20da1b), data };
        super::set_generated(m.generated());
        let (rooms, sources) = super::generated_rooms(&db, 382).expect("the generated rooms");
        // (the ship's statels carry effects, twenty smokes and a lamp's halo, and each stands in one of its rooms: a
        // generated building had none at all before)
        let effects = super::statel_effects(game.to_str().unwrap(), &db, 382);
        assert_eq!(effects.len(), 21);
        for (_, stand) in &effects {
            let at = stand.at;
            let inside = rooms.rooms.iter().any(|r| {
                let half = (r.rect[2].saturating_sub(r.rect[0]).max(r.rect[3].saturating_sub(r.rect[1])) as f32) + 10.0;
                (at[0] - r.position[0]).abs() <= half && (at[1] - r.position[2]).abs() <= half
            });
            assert!(inside, "{at:?}");
        }
        super::set_generated(None);
        let template = super::template_rooms(&db, 382).unwrap();
        let object = db.get(mao_formats::resource::Id { kind: 0xf4249, instance: template.tilemap }).unwrap().unwrap();
        let grid = mao_formats::rooms::Grid::new(&mao_formats::tilemap::parse_new(&object).unwrap()).unwrap();
        // each room's extent in the world: its rectangle times the scale, turned
        let extents: Vec<([f32; 2], [f32; 2])> = rooms
            .rooms
            .iter()
            .map(|r| {
                let (w, h) = ((r.rect[2] - r.rect[0]) as f32 * grid.scale / 2.0, (r.rect[3] - r.rect[1]) as f32 * grid.scale / 2.0);
                let (w, h) = if r.turn() & 1 == 1 { (h, w) } else { (w, h) };
                ([r.position[0] - w, r.position[2] - h], [r.position[0] + w, r.position[2] + h])
            })
            .collect();
        for (k, (r, e)) in rooms.rooms.iter().zip(&extents).enumerate() {
            eprintln!("room {k} (template {}, turn {}): centre ({:.1}, {:.1}, {:.1}) x {:.1}..{:.1} z {:.1}..{:.1}", sources[k], r.turn(), r.position[0], r.position[1], r.position[2], e.0[0], e.1[0], e.0[1], e.1[1]);
        }
        let doors = [[0.0, 205.0], [30.0, 205.0], [75.0, 190.0], [75.0, 220.0], [45.0, 230.0], [45.0, 180.0]];
        for d in doors {
            let on_edge = extents.iter().any(|(lo, hi)| {
                let inside = d[0] >= lo[0] - 1.5 && d[0] <= hi[0] + 1.5 && d[1] >= lo[1] - 1.5 && d[1] <= hi[1] + 1.5;
                let edge = (d[0] - lo[0]).abs() < 1.5 || (d[0] - hi[0]).abs() < 1.5 || (d[1] - lo[1]).abs() < 1.5 || (d[1] - hi[1]).abs() < 1.5;
                inside && edge
            });
            assert!(on_edge, "door at {d:?} is on no room's edge");
        }
        // The copies' doors are linked afresh by where they stand (FUN_100c92b3): every door into another room meets one back,
        // and the interior ties the server's doors to those doorways.
        let (mut linked, mut back) = (0, 0);
        for (i, r) in rooms.rooms.iter().enumerate() {
            for door in r.doors() {
                let Some(other) = door.room else { continue };
                linked += 1;
                let (at, facing) = r.door_place(&grid, door);
                if rooms.rooms[other as usize].doors().any(|d| d.room == Some(i as u16) && {
                    let (bt, bf) = rooms.rooms[other as usize].door_place(&grid, d);
                    (bt[0] - at[0]).abs() < 1.2 && (bt[2] - at[2]).abs() < 1.2 && bf == (facing + 2) & 3
                }) {
                    back += 1;
                }
            }
        }
        assert!(linked >= 6 && back == linked, "{back} of {linked} linked doors meet one back");
        let interior = crate::interior::Interior { rooms, grid, parts: Vec::new() };
        let doorways: Vec<Option<(usize, usize)>> = doors.iter().map(|d| interior.doorway_at([d[0], 0.0, d[1]])).collect();
        eprintln!("the server's doors stand in doorways {doorways:?}");
        assert!(doorways.iter().filter(|d| d.is_some()).count() >= 5, "{doorways:?}");
    }

    /// (the tests that set the generated building take turns: it is one for the whole process)
    pub(crate) static BUILDING: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// A Shadowlands mission's playfield message (proxy 0xc7a1, template 362 "SL ACG(dng)", 30 x 30 blocks, floor step 0)
    /// with the user's header of 2026-12-05 and rooms of its own: a 4x4 room at block (0, 8) on each of three floors.
    pub(crate) fn shadowlands_mission() -> mao_net::n3::Message {
        let hex = "00000000044448734342500a3d43430290610000c7a1c00110d6";
        let mut d: Vec<u8> = (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect();
        d.extend_from_slice(&[0; 8]);
        for w in [0x9c50u32, 0x20e992, 0xc7a1, 0xc00110d6, 2] {
            d.extend_from_slice(&w.to_be_bytes());
        }
        for s in [3u16, 30, 30, 0] {
            d.extend_from_slice(&s.to_be_bytes());
        }
        d.extend_from_slice(&362u32.to_be_bytes());
        d.extend_from_slice(&[30, 30, 30]);
        let rooms: [(u16, i8, u8, u8, u8); 4] = [(29, 0, 0, 8, 0), (29, 1, 0, 8, 0), (29, 2, 0, 8, 0), (32, 2, 4, 8, 0)];
        d.extend_from_slice(&(rooms.len() as u32).to_be_bytes());
        for (room, floor, x, y, turn) in rooms {
            d.extend_from_slice(&room.to_be_bytes());
            d.extend_from_slice(&[floor as u8, x, y, turn]);
        }
        d.extend_from_slice(&[0xff; 8]);
        mao_net::n3::Message { kind: mao_net::n3::PLAYFIELD, identity: (0x9c50, 0x20e992), data: d }
    }

    /// `MAO_GAME`: a Shadowlands mission (floor step 0) has its floors side by side, `width × 10 + 100` apart along x, at the
    /// template rooms' own height (Gamecode FUN_100ca6f8): the user's character, put by the server at (801.8, 52.0, 195.0)
    /// in "SL ACG(dng)", stands on the third floor's room at block (0, 8). Until 2026-12-05 every floor lay on the first's
    /// place, nothing stood at x 800, and the character fell through to the sky's horizon below.
    #[test]
    fn the_shadowlands_floors_lie_side_by_side() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let _one = BUILDING.lock().unwrap_or_else(|e| e.into_inner());
        let db = mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap();
        let m = shadowlands_mission();
        let building = m.generated().expect("a generated building");
        assert_eq!((building.width, building.height, building.floor_step, building.template), (30, 30, 0, 362));
        super::set_generated(Some(building));
        let (rooms, _) = super::generated_rooms(&db, 362).expect("the generated rooms");
        let x: Vec<f32> = rooms.rooms.iter().map(|r| r.position[0]).collect();
        assert!((x[1] - x[0] - 400.0).abs() < 1e-3 && (x[2] - x[0] - 800.0).abs() < 1e-3, "{x:?}");
        assert!(rooms.rooms.iter().all(|r| (r.position[1] - 52.0).abs() < 0.01), "{:?}", rooms.rooms.iter().map(|r| r.position).collect::<Vec<_>>());
        let (floors, _) = super::room_floors(&db, 362).expect("the rooms' floors");
        let (px, pz) = (801.8f32, 195.0f32);
        let under = floors.iter().filter(|t| {
            let side = |a: [f32; 3], b: [f32; 3]| (b[0] - a[0]) * (pz - a[2]) - (b[2] - a[2]) * (px - a[0]);
            let (s0, s1, s2) = (side(t[0], t[1]), side(t[1], t[2]), side(t[2], t[0]));
            (s0 >= 0.0 && s1 >= 0.0 && s2 >= 0.0) || (s0 <= 0.0 && s1 <= 0.0 && s2 <= 0.0)
        });
        let heights: Vec<f32> = under.map(|t| (t[0][1] + t[1][1] + t[2][1]) / 3.0).collect();
        super::set_generated(None);
        assert!(heights.iter().any(|h| (h - 52.0).abs() < 1.0), "floors under the character at {heights:?}");
    }

    /// The user's Inferno dungeon of 2026-12-06 (the log's whole message; its way in at (2840, 3273) in Inferno): 30 x 30
    /// blocks, floor step 0, 45 rooms on five floors.
    pub(crate) fn inferno_dungeon() -> mao_net::n3::Message {
        let hex = "000000000444ed465e42500a3e42aa0520610000c7a1c00311fd000000000000000000009c500020fa200000c7a1c00311fd000000010003001e001e00000000016a3232320000002d0017001b1403000a00121503002d00100f00001800171202001a00101600001e00180e02001a000d1503001e000e1901001d00160a02001c000b18020011001a1403001100131c02000c00171d020011001c1101000c001c0e01000c000d1400000c000e1800001100121c010011000d1c03000c00170900000c000a1a030021ff0103030027ff0500000026ff030902000cff0004030018fe1a07010027fe110403001bfe150d00002efe1510020011fe1d08010011fe1c1301001ffd010700001afd0507010021fd020b020022fd0402020021fd060a020028fd010f000019fd0104010024fd070e020020fd0114020023fd0118010011fd0008030011fd070100000cfd0005030042fc0b0b00ffffffffffffffff";
        let data: Vec<u8> = (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect();
        mao_net::n3::Message { kind: mao_net::n3::PLAYFIELD, identity: (0x9c50, 0x20fa20), data }
    }

    /// `MAO_GAME`: the user's Inferno dungeon (2026-12-06): every door the server placed on its top floor stands in a doorway
    /// of the rooms built from the message (the floors side by side, FUN_100ca6f8), the way out excepted, and 0x10cbb28c is
    /// the one from the entry room (room 0, where the server put the character) into the hall (room 1).
    #[test]
    fn the_inferno_dungeons_doors_stand_in_its_doorways() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let _one = BUILDING.lock().unwrap_or_else(|e| e.into_inner());
        let db = mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap();
        super::set_generated(inferno_dungeon().generated());
        let interior = inferno_interior(&db);
        super::set_generated(None);
        assert_eq!(interior.room_at([1898.2, 52.01, 85.0], None), Some(0));
        for (id, at) in INFERNO_DOORS {
            let doorway = interior.doorway_at(at);
            match id {
                0x10cbb28b => assert_eq!(doorway, None, "the way out"),
                0x10cbb28c => assert_eq!(doorway, Some((0, 1)), "the way into the hall"),
                _ => assert!(doorway.is_some(), "door {id:#x} at {at:?} stands in no doorway"),
            }
        }
    }

    /// The doors the server placed in the Inferno dungeon, in the order it told of them (the log of 2026-12-06): eight at
    /// once as the character came in, three more as it walked, the ids 0x10cbb293 and 294 never.
    pub(crate) const INFERNO_DOORS: [(u32, [f32; 3]); 11] = [
        (0x10cbb28b, [1900.0, 52.0, 85.0]),
        (0x10cbb28c, [1870.0, 52.0, 75.0]),
        (0x10cbb28d, [1795.0, 52.0, 80.0]),
        (0x10cbb28e, [1845.0, 52.0, 90.0]),
        (0x10cbb28f, [1790.0, 52.0, 75.0]),
        (0x10cbb295, [1870.0, 52.0, 95.0]),
        (0x10cbb296, [1795.0, 52.0, 20.0]),
        (0x10cbb297, [1835.0, 52.0, 10.0]),
        (0x10cbb290, [1845.0, 52.0, 120.0]),
        (0x10cbb291, [1760.0, 52.0, 75.0]),
        (0x10cbb292, [1775.0, 52.0, 50.0]),
    ];

    /// The Inferno dungeon's rooms as the client walks them (the generated building must be set).
    pub(crate) fn inferno_interior(db: &mao_formats::resource::ResourceDatabase) -> crate::interior::Interior {
        let (rooms, _) = super::generated_rooms(db, 362).expect("the generated rooms");
        let template = super::template_rooms(db, 362).unwrap();
        let object = db.get(mao_formats::resource::Id { kind: 0xf4249, instance: template.tilemap }).ok().flatten().unwrap();
        let grid = mao_formats::rooms::Grid::new(&mao_formats::tilemap::parse_new(&object).unwrap()).unwrap();
        crate::interior::Interior { rooms, grid, parts: Vec::new() }
    }
}

#[cfg(test)]
mod low_twin_texture_tests {
    /// `MAO_GAME`: Inferno's cliff walls (`shadow_mountain_brink_wall_01`, mesh 209127) are statels that give each of their
    /// mesh's three parts Inferno's dark rock (210252 and 206854, or 227090); the low-detail twin wears the same by its own
    /// parts, as the original's `SetMesh` of either mesh with the statel's list, not the file's grey stone.
    #[test]
    fn a_statels_textures_go_on_its_low_detail_twin() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let game = game.to_string_lossy().into_owned();
        let db = mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap();
        let mut model = mao_formats::model::Model::default();
        let part_mesh = crate::add_props(&game, &db, 4605, &mut model);
        let file = crate::load_model(&db, mao_formats::resource::Id { kind: 0xf6951, instance: 209127 }).unwrap().parts;
        let (mut checked, mut overridden) = (0, 0);
        for (full, low) in &model.lod_groups {
            if part_mesh.get(&full.start) != Some(&209127) {
                continue;
            }
            let low = low.clone().expect("the cliff wall has a low-detail twin");
            // (both meshes have three parts: each part the statel gives a texture of its own, the full mesh's differing from
            // the file's, the twin's part of that number wears too; a part it leaves keeps each mesh's own)
            let worn: Vec<_> = model.parts[low].iter().map(|p| p.material.textures.clone()).collect();
            let full_worn: Vec<_> = model.parts[full.clone()].iter().map(|p| p.material.textures.clone()).collect();
            assert_eq!((worn.len(), full_worn.len()), (3, 3));
            for k in 0..3 {
                if full_worn[k] != file[k].material.textures {
                    assert_eq!(worn[k], full_worn[k], "part {k}");
                    overridden += 1;
                }
            }
            checked += 1;
        }
        assert!(checked > 0 && overridden > 0, "no cliff wall statels with textures of their own found in Inferno");
    }
}

#[cfg(test)]
mod warp_stone_tests {
    /// `MAO_GAME`: Inferno's warp stone (`(0xc73d, 0xc00011fd)`, used in the 2026-10-31 capture) is in its dynel table.
    #[test]
    fn infernos_warp_stone_is_in_the_table() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap();
        let table = crate::table_dynels(&db, 4605);
        let stone = table.iter().find(|d| d.1 == 0xc00011fd);
        eprintln!("{} table dynels; the stone: {stone:?}", table.len());
        for d in table.iter().filter(|d| d.0 == 0xc73d).take(40) {
            eprintln!("  {:#x} {:#x} {:?} {} {}", d.0, d.1, d.2, d.3, d.4);
        }
        assert!(stone.is_some());
    }

    /// `MAO_GAME`: a city's controller (`(0xc418, 0xc000177a)` of playfield 6010's table), 19 units wide and 27 high, and
    /// its guest key machine are met by the mouse's line on their near sides (the triangles' fronts face outwards as the
    /// original's test wants them), and not over the machine's top.
    #[test]
    fn a_citys_controller_is_met_by_its_mesh() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap();
        let meshes = crate::table_pick_meshes(&db, 6010);
        let (controller, ..) = &meshes[&(0xc418, 0xc000_177a)];
        for (x, z) in [(40.0, 0.5), (-40.0, 0.5), (0.5, 40.0), (0.5, -40.0)] {
            let near = (1..26).filter_map(|y| controller.hit([x, y as f32, z], [-x, y as f32, -z])).fold(f32::MAX, f32::min);
            assert!((29.0..39.9).contains(&near), "from ({x}, {z}): {near}");
        }
        let (machine, ..) = &meshes[&(0xc73d, 0xc001_177a)];
        let near = (1..8).filter_map(|y| machine.hit([5.0, y as f32 * 0.5, 0.1], [-5.0, y as f32 * 0.5, 0.1])).fold(f32::MAX, f32::min);
        assert!((3.9..5.0).contains(&near), "{near}");
        assert!(machine.hit([5.0, 6.0, 0.1], [-5.0, 6.0, 0.1]).is_none());
    }

    /// `MAO_GAME`: the Shadowlands' portal statues (the garden's "Passage to ..." items, the Wailing Wastes' Shining Ancient
    /// Statue) have models that load, by their templates' `Mesh` stat.
    #[test]
    fn the_portal_statues_have_models() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap();
        for mesh in [244627, 223489] {
            let model = crate::load_model_dynel(&db, mao_formats::resource::Id { kind: 0xf6951, instance: mesh });
            assert!(model.as_ref().is_ok_and(|m| !m.parts.is_empty()), "mesh {mesh}");
        }
    }
}
