//! The launcher (`mao-client <game> launch`): the window the original's `Anarchy.exe` opens before the game.
//!
//! What the original's is made of, and what is done with each here:
//!
//! - A window of 794 by 575 with one of the pictures of `cd_image/data/launcher/skins/backgrounds` over all of it (the
//!   art is along the bottom). The same picture here, one of those the folder has; or, by the launcher's own
//!   `background` setting, this client's night sky with the game's steel emblem, or a picture of the user's
//!   (`launchskin.rs`), and the page can be left out (`page`).
//! - In its upper 428 pixels a web page (an embedded browser control at `SHOWURL` of
//!   `cd_image/data/launcher/AnarchyLauncher.url`: the banner, the row of links, the customer service messages and the
//!   tip of the day are all that page's). The same page here in a WebView2 child (wry, as the in-game pages); a link
//!   that asks for a new window goes to the system's browser.
//! - A list of the dimensions, downloaded from the address in `DimensionServer.url` (`dimensions.rs`), the one chosen
//!   last selected.
//! - SETTINGS and PLAY, pictures in the program's own resources (`mao_formats::pe`: bitmaps 176, 178 and 187 are PLAY
//!   as it is, under the pointer and switched off; 181, 182 and 186 SETTINGS). Drawn with those when the game folder
//!   has `Anarchy.exe`, as plain buttons otherwise. PLAY starts the login (`mao-client <game> play`) for the chosen
//!   dimension's server and the launcher goes.
//! - The window's title with the game folder's version and the dimension's.
//!
//! The settings (the original's three pages, dialog templates 153, 161 and 107 of the program): the pages are kept,
//! their contents are this client's own where the original's no longer mean anything.
//!
//! | original | here |
//! |---|---|
//! | Rendering Device (a Direct3D device) | the graphics device wgpu draws with (`mao_render::adapter_names`), or the system's choice |
//! | Resolution: predefined, custom, Run In Window, Borderless | the same; neither box ticked is exclusive full screen; no colour depth |
//! | Texture Quality, Compressed Textures, Texture Color Depth | gone (textures are always drawn whole); in their place the edges' smoothing, the monitor's refresh, the drawing scale and how far the world is seen |
//! | Skin (a folder name) | the interface colours' theme (`theme::available`) and the skin folder |
//! | Font, size, style | the original's bitmap font on or off, and the interface's size |
//! | Folders: skins, scripts, screenshots | this client's folders: settings, screenshots, chat logs |
//! | Client-to-Server and Dimension-check time-outs | the same two, kept in `launcher.ini` (the login's progress bar and the dimension download use them) |
//! | Automatically report disconnects to Funcom | gone |
//!
//! What it does so as not to fail or flicker (2026-11-17, after a report of a crash and the user's of a flash):
//!
//! - The window is made hidden and shows with its first frame in it: put up at once it stood empty for the second the
//!   graphics take to start. A window that has no frame after two seconds shows as it is.
//! - The page is made beside the window's inside, where nothing of it shows, and is moved into its place when it has
//!   loaded (or after [`PAGE_WAIT`]): a web view put up at once is a white sheet for half a second, on a dark window,
//!   and one hidden and then shown is white for a moment all the same. It is moved away, not hidden, while the
//!   settings are open, for the same reason.
//! - A frame is one pass and one submission, and the frame after the surface was set up anew (which the page's
//!   opening asks for) is drawn at once: no black frame between.
//! - The window is taken off the screen before it is taken down.
//! - A window, a surface or a graphics device that cannot be had ends the run with its reason, which is told in a box
//!   (`crash.rs`); the device is asked for leniently (`Gpu::lenient`: at the last the system's software device), since
//!   the launcher is where another device is chosen.
//! - The pictures and the page run guarded: a failure there leaves the plain window, which still has its settings and
//!   PLAY.
//!
//! - PLAY is PATCH while the chosen dimension needs a patch; PATCH starts the game's `AnarchyPatcher.exe` with the
//!   dimension's version and the game's expansion mark, in the game's folder, and the launcher closes (Anarchy.exe
//!   0x40c13d, 0x407d37). It is started through the shell (`start_patcher`), as the original's `ShellExecuteEx` does, so
//!   that Windows asks for the administrator's rights the patcher's manifest wants. The launcher closes whatever came of
//!   it, as the original's does (it may be among what a patch replaces); a patcher that could not be started is told in a
//!   box of the system's once the launcher is gone (the original only wrote a line in Anarchy.err). (The page of an
//!   error code, `ERRORURL`, is the login's: `launcher.rs`.)
//! - That is PATCH with Funcom's patcher, which only Windows can run and which the launcher's `patcher` setting
//!   asks for (`patcher = funcom`). Without that setting, and everywhere else, PATCH patches the game here, in a
//!   window of the launcher's, and PLAY comes when the patch is in (the user's choice, 2026-11-25). With no game
//!   folder at all PLAY's place holds INSTALL, which has the game downloaded from Funcom's servers. Both are
//!   `launchinstall.rs`.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

use mao_render::{wgpu, Gpu};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::{Window, WindowId};

use crate::dimensions::{self, Dimension, Prefs};
use crate::settings::{Settings, WindowMode};
use crate::ui::Ui;

/// The original window's inside, and how much of its height the page takes.
const WIDTH: f32 = 794.0;
const HEIGHT: f32 = 575.0;
const PAGE_HEIGHT: f32 = 428.0;
/// How long the page is waited for before it is shown as far as it has come.
#[cfg(any(windows, target_os = "macos"))]
const PAGE_WAIT: Duration = Duration::from_secs(8);
/// How long a loaded page is left to paint itself before it is moved in (at the moment it says it has loaded it is
/// still a white sheet for a tenth of a second or two).
#[cfg(any(windows, target_os = "macos"))]
const PAGE_SETTLE: Duration = Duration::from_millis(300);
/// Where the controls are in it (measured on the original's window).
const LIST: [f32; 4] = [403.0, 473.0, 240.0, 20.0];
const SETTINGS_BUTTON: [f32; 4] = [661.0, 470.0, 112.0, 26.0];
const PLAY_BUTTON: [f32; 4] = [661.0, 511.0, 112.0, 46.0];

/// A button's three pictures: as it is, under the pointer, switched off.
type ButtonPictures = [Option<egui::TextureHandle>; 3];

#[derive(Default)]
struct Pictures {
    background: Option<egui::TextureHandle>,
    /// This client's night sky in the background's place: what is drawn over it.
    sky: Option<Sky>,
    play: ButtonPictures,
    /// PLAY's place when the dimension needs a patch (Anarchy.exe's bitmaps 183-185, 0x40b2ec).
    patch: ButtonPictures,
    settings: ButtonPictures,
}

struct Sky {
    emblem: Option<egui::TextureHandle>,
    glow: egui::TextureHandle,
    twinklers: Vec<crate::launchskin::Twinkler>,
}

/// The background pictures a game folder has.
fn backgrounds(game: &Path) -> Vec<PathBuf> {
    let dir = mao_formats::files::find(&game.join("cd_image/data/launcher/skins/backgrounds"));
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("bmp"))).collect();
    files.sort();
    files
}

/// A picture file as the window's background.
fn picture(ctx: &egui::Context, file: &Path) -> Option<egui::TextureHandle> {
    let image = image::open(file).ok()?.to_rgba8();
    let (w, h) = image.dimensions();
    Some(ctx.load_texture("launcher-background", egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], image.as_raw()), egui::TextureOptions::LINEAR))
}

fn load_pictures(ctx: &egui::Context, game: &Path, prefs: &Prefs) -> Pictures {
    use crate::launchskin::{self, Background};
    // (`MAO_LAUNCH_PANIC=pictures`: the pictures fail, to see the window without them)
    assert!(std::env::var("MAO_LAUNCH_PANIC").as_deref() != Ok("pictures"), "made to fail (MAO_LAUNCH_PANIC=pictures)");
    let mut pictures = Pictures::default();
    let mut wanted = launchskin::background(&prefs.background);
    if let Background::Picture(file) = &wanted {
        pictures.background = picture(ctx, file);
        if pictures.background.is_none() {
            eprintln!("the launcher's background {} is no picture that can be read: the game's instead", file.display());
            wanted = Background::Game;
        }
    }
    match wanted {
        Background::Game => {
            let files = backgrounds(game);
            if !files.is_empty() {
                // (which of them the original shows was not read: here one by the clock)
                let pick = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as usize) % files.len();
                pictures.background = picture(ctx, &files[pick]);
            }
        }
        Background::Stars => {
            // (drawn at the window's own pixels, so it is as sharp on a scaled screen)
            let pixels = ctx.pixels_per_point();
            let size = ctx.content_rect().size() * pixels;
            let (w, h) = ((size.x.round() as usize).clamp(64, 8192), (size.y.round() as usize).clamp(64, 8192));
            pictures.background = Some(ctx.load_texture("launcher-background", egui::ColorImage::from_rgba_unmultiplied([w, h], &launchskin::sky(w, h)), egui::TextureOptions::LINEAR));
            // (the emblem is the game's own picture of it, from the game's own skin: none without the game)
            let high = launchskin::emblem_place(prefs.page)[3] * w as f32 / launchskin::FRAME[0];
            let emblem = crate::skin::Layer::open(&mao_formats::files::find(&game.join("cd_image/gui/Default")))
                .and_then(|layer| launchskin::emblem(layer.bytes("GFX_GUI_AO_LOGO")?, high.round() as u32))
                .map(|(pixels, size)| ctx.load_texture("launcher-emblem", egui::ColorImage::from_rgba_premultiplied(size, &pixels), egui::TextureOptions::LINEAR));
            let glow = ctx.load_texture("launcher-glow", egui::ColorImage::from_rgba_premultiplied([128, 128], &launchskin::glow(128)), egui::TextureOptions::LINEAR);
            pictures.sky = Some(Sky { emblem, glow, twinklers: launchskin::twinklers() });
        }
        Background::Picture(_) => {}
    }
    if let Ok(program) = std::fs::read(mao_formats::files::find(&game.join("Anarchy.exe"))) {
        let bitmaps = mao_formats::pe::bitmaps(&program);
        let texture = |id: u32| {
            bitmaps.iter().find(|(i, _)| *i == id).map(|(_, b)| ctx.load_texture(format!("launcher-button-{id}"), egui::ColorImage::from_rgba_unmultiplied([b.width as usize, b.height as usize], &b.rgba), egui::TextureOptions::LINEAR))
        };
        pictures.play = [texture(176), texture(178), texture(187)];
        pictures.patch = [texture(183), texture(184), texture(185)];
        pictures.settings = [texture(181), texture(182), texture(186)];
    }
    pictures
}

/// Opens an address or a folder with the system's own program for it.
fn open_outside(what: &str) {
    #[cfg(windows)]
    let _ = std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", what]).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(what).spawn();
    #[cfg(not(any(windows, target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(what).spawn();
}

/// The window modes as the original's two boxes: (run in a window, borderless).
pub fn mode_boxes(mode: WindowMode) -> (bool, bool) {
    match mode {
        WindowMode::Windowed => (true, false),
        WindowMode::Borderless => (true, true),
        WindowMode::Fullscreen => (false, false),
    }
}

pub fn boxes_mode(window: bool, borderless: bool) -> WindowMode {
    match (window, borderless) {
        (true, false) => WindowMode::Windowed,
        (true, true) => WindowMode::Borderless,
        (false, _) => WindowMode::Fullscreen,
    }
}

/// The predefined sizes: the monitor's, largest first, each once, with the size the settings have among them.
pub fn predefined(monitor: impl Iterator<Item = (u32, u32)>, current: (u32, u32)) -> Vec<(u32, u32)> {
    let mut sizes: Vec<(u32, u32)> = monitor.chain(std::iter::once(current)).filter(|s| s.0 >= 640 && s.1 >= 480).collect();
    sizes.sort_by_key(|s| std::cmp::Reverse((s.0 as u64 * s.1 as u64, s.0)));
    sizes.dedup();
    sizes
}

/// What a folder must have to be the original game's: the resource database and the version file. The folder's version
/// when it has them, else what is missing.
pub fn check_game_dir(folder: &Path) -> Result<String, String> {
    if folder.as_os_str().is_empty() {
        return Err("No folder chosen.".into());
    }
    if !folder.is_dir() {
        return Err("There is no such folder.".into());
    }
    for needed in ["cd_image/data/db/ResourceDatabase.dat", "version.id"] {
        if !mao_formats::files::exists(folder.join(needed)) {
            return Err(format!("Not the game's folder: it has no {needed}."));
        }
    }
    let version = mao_formats::files::read_to_string(folder.join("version.id")).map(|t| t.lines().next().unwrap_or("").trim().to_string()).unwrap_or_default();
    Ok(version)
}

/// Where the game is usually installed, looked through when no folder was ever chosen.
fn usual_game_dirs() -> Vec<PathBuf> {
    // (`MAO_NO_USUAL_DIRS=1`: none, to see the launcher with no game)
    if std::env::var_os("MAO_NO_USUAL_DIRS").is_some() {
        return Vec::new();
    }
    let mut out = vec![PathBuf::from(r"C:\Funcom\Anarchy Online")];
    for base in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Some(base) = std::env::var_os(base).map(PathBuf::from) {
            out.push(base.join("Funcom").join("Anarchy Online"));
            out.push(base.join("Steam").join("steamapps").join("common").join("Anarchy Online"));
        }
    }
    // (where the launcher's own install puts the game unless told otherwise)
    let own = crate::launchinstall::default_folder();
    if !out.contains(&own) {
        out.push(own);
    }
    out
}

/// The game's folder for a start of the launcher: the one named on the command line, else the settings', else the first
/// of the usual places that has the game (`found` says it was neither named nor kept).
pub fn resolve_game_dir(named: Option<&str>, kept: &str, usual: &[PathBuf]) -> Option<(String, bool)> {
    if let Some(named) = named {
        return Some((named.to_string(), false));
    }
    if check_game_dir(Path::new(kept)).is_ok() {
        return Some((kept.to_string(), false));
    }
    usual.iter().find(|p| check_game_dir(p).is_ok()).map(|p| (p.display().to_string(), true))
}

/// The window's title: the game folder's version and the chosen dimension's, as the original's has them.
pub fn title(local: &str, remote: &str) -> String {
    let or_unknown = |v: &str| if v.is_empty() { "unknown".to_string() } else { v.to_string() };
    format!("Modern Anarchy Online - Local Version: {} - Remote version: {}", or_unknown(local), or_unknown(remote))
}

/// The line Windows' command shell is given to start the patcher through `start`, which hands it to `ShellExecuteEx`
/// "open" as the original's own call does: `start "" /D "<folder>" "<patcher>" <argument>`. `None` when a part cannot
/// go through the shell as it is: a `%` or a quote in a path (the shell would read it), an argument that is not the
/// plain letters, digits, dots, underscores and dashes a dimension's version and the expansion mark are.
pub fn patcher_shell_line(folder: &str, exe: &str, argument: &str) -> Option<String> {
    let path = |p: &str| (!p.is_empty() && !p.contains(['"', '%'])).then(|| p.replace('/', "\\"));
    let plain = argument.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b));
    let (folder, exe) = (path(folder)?, path(exe)?);
    plain.then(|| format!("/d /c start \"\" /D \"{folder}\" \"{exe}\" {argument}").trim_end().to_string())
}

/// Starts the game's patcher, `AnarchyPatcher.exe` in the game's folder with the dimension's version and the game's
/// expansion mark (Anarchy.exe 0x407d37: `ShellExecuteEx` "open" in that folder). The patcher's manifest asks to run
/// as an administrator (`requireAdministrator`), and a plain start of a program (`CreateProcess`, which is what
/// `Command::spawn` is) is refused for such a one ("The requested operation requires elevation", os error 740): the
/// launcher used to start it so, and closed with nothing started and nothing said. Through the shell Windows asks
/// for that permission, as for the original's call. Waits for the shell's answer, so for the permission's box: run it
/// off the window's thread. What went wrong, in words, otherwise.
pub fn start_patcher(folder: &Path, argument: &str) -> Result<(), String> {
    let exe = mao_formats::files::find(&folder.join("AnarchyPatcher.exe"));
    if !exe.is_file() {
        return Err(format!("The game's folder has no AnarchyPatcher.exe ({}).", folder.display()));
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let line = patcher_shell_line(&folder.display().to_string(), &exe.display().to_string(), argument)
            .ok_or_else(|| format!("The patcher cannot be started from this folder's name or with this version ({argument})."))?;
        // (no console window: CREATE_NO_WINDOW; no pipes either, which the patcher could hold open past the shell)
        let null = std::process::Stdio::null;
        let status = std::process::Command::new("cmd").raw_arg(&line).creation_flags(0x0800_0000).stdin(null()).stdout(null()).stderr(null()).status().map_err(|e| format!("Windows' command shell could not be started: {e}"))?;
        match status.code() {
            Some(0) => Ok(()),
            // (ERROR_CANCELLED: the permission was refused)
            Some(1223) => Err("Windows was not given the permission it asked for (the patcher changes the game's files, so it runs as an administrator).".into()),
            code => Err(format!("Windows did not start it (code {}).", code.unwrap_or(-1))),
        }
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new(&exe).arg(argument).current_dir(folder).spawn().map(drop).map_err(|e| format!("It could not be started: {e}"))
    }
}

/// What the launcher says when the patcher could not be started.
pub fn patch_failed_text(why: &str, dimension: &str, wanted: &str, local: &str, folder: &str) -> String {
    format!(
        "The patcher could not be started.\n\n{why}\n\n{dimension} runs version {wanted} and this game folder has {local}: the server lets in only a game patched to its version. Funcom's own launcher can patch it too: Anarchy.exe in {folder}. Start Modern Anarchy Online again when the patch is done."
    )
}

/// The drawing scales offered: the share of the window's size the scene is drawn at before it is upscaled (FSR's own
/// steps), with their names.
pub const SCALES: [(f32, &str); 5] = [(1.0, "Native"), (0.77, "Ultra quality"), (0.67, "Quality"), (0.59, "Balanced"), (0.5, "Performance")];

/// A drawing scale's name: its step's, with the per cent; a scale that is no step (set by hand) by its per cent alone.
pub fn scale_name(scale: f32) -> String {
    let percent = (scale * 100.0).round();
    match SCALES.iter().find(|(s, _)| (s - scale).abs() < 0.005) {
        Some((_, name)) => format!("{name} ({percent:.0}%)"),
        None => format!("{percent:.0}%"),
    }
}

/// The frame limits offered (0: none; 100 is where the original stopped), and the background's (0: the same).
pub const FRAME_LIMITS: [u32; 6] = [0, 60, 100, 120, 144, 240];
pub const BACKGROUND_LIMITS: [u32; 4] = [0, 15, 30, 60];

/// The quality presets: each sets the edges' smoothing, the shadows, the drawing scale, the two distances and the client's
/// own looks that cost the most (`Preset::looks`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    Low,
    Medium,
    High,
    Ultra,
}

impl Preset {
    pub const ALL: [Preset; 4] = [Preset::Low, Preset::Medium, Preset::High, Preset::Ultra];

    pub fn name(self) -> &'static str {
        match self {
            Preset::Low => "Low",
            Preset::Medium => "Medium",
            Preset::High => "High",
            Preset::Ultra => "Ultra",
        }
    }

    /// What the preset sets: smoothing, shadows, scale, view distance, character distance (0: all).
    fn values(self) -> (mao_render::Antialiasing, mao_render::Shadows, f32, f32, f32) {
        use mao_render::{Antialiasing, Shadows};
        match self {
            Preset::Low => (Antialiasing::Off, Shadows::Off, 0.59, 800.0, 150.0),
            Preset::Medium => (Antialiasing::Fsr3, Shadows::Low, 0.67, 1500.0, 250.0),
            Preset::High => (Antialiasing::Msaa, Shadows::Medium, 1.0, 1800.0, 0.0),
            Preset::Ultra => (Antialiasing::Msaa, Shadows::High, 1.0, 4000.0, 0.0),
        }
    }

    /// Which of the client's own looks that cost the card time the preset has modern (the rest, which cost next to nothing,
    /// are left as the player set them). Measured 2026-12-06 at 2560 by 1440 on an integrated card (Radeon 8060S), each
    /// look's time a frame with all the others modern: ambient occlusion 0.9 to 1.6 ms, the mist and light shafts 0.9 to
    /// 1.4, bloom 0.9 to 1.2, the storms 1.5 to 1.8 in a downpour (after `storm_noise` was made one texture read), the lamps'
    /// light, the effects' light and the water about 0.4 each. In the order: water, lighting, storms, bloom, effect
    /// lights, ambient occlusion, mist.
    fn looks(self) -> [bool; 7] {
        match self {
            Preset::Low => [false; 7],
            Preset::Medium => [true, true, true, true, true, false, false],
            Preset::High | Preset::Ultra => [true; 7],
        }
    }

    fn looks_of(settings: &mut Settings) -> [&mut bool; 7] {
        [&mut settings.modern_water, &mut settings.modern_lighting, &mut settings.modern_storms, &mut settings.modern_bloom, &mut settings.modern_effect_lights, &mut settings.modern_ao, &mut settings.modern_fog]
    }

    pub fn apply(self, settings: &mut Settings) {
        (settings.antialiasing, settings.shadows, settings.render_scale, settings.view_distance, settings.char_distance) = self.values();
        for (look, on) in Self::looks_of(settings).into_iter().zip(self.looks()) {
            *look = on;
        }
    }

    /// Whether the settings are the preset's.
    pub fn matches(self, settings: &Settings) -> bool {
        let (antialiasing, shadows, scale, view, characters) = self.values();
        let looks = [settings.modern_water, settings.modern_lighting, settings.modern_storms, settings.modern_bloom, settings.modern_effect_lights, settings.modern_ao, settings.modern_fog];
        settings.antialiasing == antialiasing && settings.shadows == shadows && (settings.render_scale - scale).abs() < 0.005 && (settings.view_distance - view).abs() < 0.5 && (settings.char_distance - characters).abs() < 0.5 && looks == self.looks()
    }
}

/// How much of its colour a switched-off control keeps in the launcher's windows (egui's own is half).
const DISABLED_ALPHA: f32 = 0.75;

/// A colour lightened most of the way to white.
pub fn lighter(c: egui::Color32) -> egui::Color32 {
    let up = |v: u8| v + ((255 - v) as f32 * 0.55).round() as u8;
    egui::Color32::from_rgb(up(c.r()), up(c.g()), up(c.b()))
}

/// The launcher's windows (the settings, the licence, a message) in the interface theme's colours, made easy to read
/// over the launcher's pictures, which a tester found them too dark against: the window's fill opaque (the theme's is
/// see-through, for the game's world), the theme's text colour lightened most of the way to white (the original
/// theme's 0x99ccaa becomes 209,232,217) and a switched-off control less faded. The original's settings were the
/// system's own dialogs (Anarchy.exe dialog templates 153, 161 and 107: black on the system's grey); these pages are
/// the client's own, in its own colours.
pub fn readable(v: &mut egui::Visuals) {
    v.window_fill = v.window_fill.to_opaque();
    v.panel_fill = v.panel_fill.to_opaque();
    v.extreme_bg_color = v.extreme_bg_color.to_opaque();
    v.override_text_color = Some(lighter(v.override_text_color.unwrap_or(egui::Color32::from_gray(200))));
    v.disabled_alpha = DISABLED_ALPHA;
}

/// What the settings' window is told of the screens: the sizes to offer and the monitors' names.
#[derive(Default)]
struct Screens {
    sizes: Vec<(u32, u32)>,
    monitors: Vec<String>,
    /// What a span of the window's monitor takes, at the shared height and filled (`span::note`).
    span: (String, String),
}

/// The settings' window while it is open: copies that OK writes back.
struct Dialog {
    tab: usize,
    settings: Settings,
    prefs: Prefs,
    width: String,
    height: String,
    adapters: Vec<String>,
    choosing_device: bool,
    sizes: Vec<(u32, u32)>,
    monitors: Vec<String>,
    span: (String, String),
    themes: Vec<String>,
    network: String,
    dimension: String,
    /// The launcher's background: 0 the game's pictures, 1 the night sky, 2 a picture of the user's, and that picture.
    background: usize,
    picture: String,
    /// The game folder's field as it was last checked, and what the check said.
    checked: Option<(String, Result<String, String>)>,
    /// The folder to import the original client's preferences from (`prefsimport.rs`), and what the last import said.
    import_from: String,
    imported: Option<Result<String, String>>,
    /// An import under way (on a thread of its own: thousands of small files, some seconds).
    importing: Option<std::sync::mpsc::Receiver<Result<String, String>>>,
    /// A move of the settings' folder, a backup or a restore under way (`settingsfolder.rs`, on a thread of its own),
    /// whether the settings shown here are read again when it is done (they changed under them), and what it said.
    folder_task: Option<(std::sync::mpsc::Receiver<Result<String, String>>, bool)>,
    folder_said: Option<Result<String, String>>,
}

enum Closed {
    Ok,
    Cancel,
}

impl Dialog {
    fn new(settings: &Settings, prefs: &Prefs, screens: Screens) -> Dialog {
        Dialog {
            tab: 0,
            settings: settings.clone(),
            prefs: prefs.clone(),
            width: settings.width.to_string(),
            height: settings.height.to_string(),
            adapters: mao_render::adapter_names(),
            choosing_device: false,
            sizes: predefined(screens.sizes.into_iter(), (settings.width, settings.height)),
            monitors: screens.monitors,
            span: screens.span,
            themes: crate::theme::available(&settings.aou_mod),
            network: prefs.network_timeout.to_string(),
            dimension: prefs.dimension_timeout.to_string(),
            background: match crate::launchskin::background(&prefs.background) {
                crate::launchskin::Background::Game => 0,
                crate::launchskin::Background::Stars => 1,
                crate::launchskin::Background::Picture(_) => 2,
            },
            picture: match crate::launchskin::background(&prefs.background) {
                crate::launchskin::Background::Picture(file) => file.display().to_string(),
                _ => String::new(),
            },
            checked: None,
            import_from: crate::prefsimport::default_source().map(|p| p.display().to_string()).unwrap_or_default(),
            imported: None,
            importing: None,
            folder_task: None,
            folder_said: None,
        }
    }

    /// Runs a move, backup or restore on a thread of its own (`reload`: the settings shown are read again after it).
    fn folder_job(&mut self, reload: bool, job: impl FnOnce() -> Result<String, String> + Send + 'static) {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(job());
        });
        self.folder_task = Some((rx, reload));
        self.folder_said = None;
    }

    /// Where the settings are kept (moved to a cloud drive's folder, or back), and their backups: made, restored, and
    /// the automatic ones (`settingsfolder.rs`). Done at once, not by OK.
    fn settings_folder(&mut self, ui: &mut egui::Ui) {
        use crate::settingsfolder as sf;
        let busy = self.folder_task.is_some();
        ui.group(|ui| {
            ui.set_width(ui.available_width());
            ui.strong("Where the settings are kept");
            ui.label("Move them to a folder a cloud drive keeps (OneDrive, Dropbox, iCloud Drive) to have the same windows, bars, keys and chat on every computer that uses it. Each computer keeps its own display and graphics settings.");
            ui.horizontal(|ui| {
                let here = sf::current_dir();
                let mut shown = here.display().to_string();
                ui.add_enabled(false, egui::TextEdit::singleline(&mut shown).desired_width(300.0));
                if ui.button("Open").clicked() {
                    open_outside(&shown);
                }
            });
            if let Some(problem) = sf::problem() {
                ui.colored_label(egui::Color32::from_rgb(230, 120, 90), problem);
            }
            ui.horizontal(|ui| {
                if ui.add_enabled(!busy, egui::Button::new("Move to a folder...")).clicked()
                    && let Some(folder) = rfd::FileDialog::new().set_title("The folder to keep the settings in").pick_folder()
                {
                    let arrival = if sf::holds_settings(&folder) {
                        let (theirs, mine) = ("Use the settings there".to_string(), "Put this computer's there".to_string());
                        match rfd::MessageDialog::new()
                            .set_level(rfd::MessageLevel::Warning)
                            .set_title("Modern Anarchy Online: Settings folder")
                            .set_description(format!("{} holds settings already (another computer's?).\n\nUse the settings there, or put this computer's there in their place (theirs are backed up first)?", folder.display()))
                            .set_buttons(rfd::MessageButtons::YesNoCancelCustom(theirs.clone(), mine.clone(), "Cancel".to_string()))
                            .show()
                        {
                            rfd::MessageDialogResult::Custom(c) if c == theirs => Some(sf::Arrival::Take),
                            rfd::MessageDialogResult::Custom(c) if c == mine => Some(sf::Arrival::Bring),
                            rfd::MessageDialogResult::Yes => Some(sf::Arrival::Take),
                            rfd::MessageDialogResult::No => Some(sf::Arrival::Bring),
                            _ => None,
                        }
                    } else {
                        let sure = rfd::MessageDialog::new()
                            .set_title("Modern Anarchy Online: Settings folder")
                            .set_description(format!("Keep the settings in {} from now on?\n\nThey are copied there (and a backup of them made first); this computer's display and graphics settings stay here.", folder.display()))
                            .set_buttons(rfd::MessageButtons::YesNo)
                            .show();
                        (sure == rfd::MessageDialogResult::Yes).then_some(sf::Arrival::Bring)
                    };
                    if let Some(arrival) = arrival {
                        self.folder_job(arrival == sf::Arrival::Take, move || sf::move_to(&folder, arrival));
                    }
                }
                if sf::pointer().is_some() && ui.add_enabled(!busy, egui::Button::new("Back to this computer")).clicked() {
                    let sure = rfd::MessageDialog::new()
                        .set_title("Modern Anarchy Online: Settings folder")
                        .set_description(format!("Keep the settings in this computer's own folder ({}) again?\n\nThe settings in the folder they are in now are copied back; that folder is left as it is.", sf::local_dir().display()))
                        .set_buttons(rfd::MessageButtons::YesNo)
                        .show();
                    if sure == rfd::MessageDialogResult::Yes {
                        self.folder_job(false, || sf::move_home(true));
                    }
                }
            });
            ui.add_space(4.0);
            ui.strong("Backups");
            ui.label(format!("A backup is one .zip file of every setting above (not the display's). One is made by itself at each game start when something changed, and before a restore, an import or a move; the newest {} of each are kept.", sf::KEEP));
            ui.horizontal(|ui| {
                if ui.add_enabled(!busy, egui::Button::new("Back up...")).clicked() {
                    let now = time::OffsetDateTime::now_local().unwrap_or_else(|_| time::OffsetDateTime::now_utc());
                    let name = format!("mao-settings-{:04}-{:02}-{:02}.zip", now.year(), u8::from(now.month()), now.day());
                    if let Some(file) = rfd::FileDialog::new().set_title("Back up the settings").add_filter("Backup", &["zip"]).set_file_name(&name).save_file() {
                        self.folder_job(false, move || sf::backup_to(&file));
                    }
                }
                if ui.add_enabled(!busy, egui::Button::new("Restore...")).clicked()
                    && let Some(file) = rfd::FileDialog::new().set_title("Restore the settings from a backup").add_filter("Backup", &["zip"]).set_directory(sf::backups_dir()).pick_file()
                {
                    self.ask_restore(file);
                }
                if ui.button("Open the backups").clicked() {
                    let dir = sf::backups_dir();
                    let _ = std::fs::create_dir_all(&dir);
                    open_outside(&dir.display().to_string());
                }
            });
            let made = sf::auto_backups();
            if !made.is_empty() {
                egui::CollapsingHeader::new(format!("The automatic backups ({})", made.len())).id_salt("auto-backups").show(ui, |ui| {
                    egui::ScrollArea::vertical().max_height(120.0).show(ui, |ui| {
                        for (file, kind) in made {
                            ui.horizontal(|ui| {
                                let name = file.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                                let when = name.split('_').take(2).collect::<Vec<_>>().join(" ");
                                let why = match kind.as_str() {
                                    "start" => "a game's start",
                                    "before-restore" => "before a restore",
                                    "before-import" => "before an import",
                                    "before-move" => "before a move",
                                    "replaced" => "a folder's settings replaced",
                                    other => other,
                                };
                                ui.add_sized([190.0, 18.0], egui::Label::new(format!("{when}, {why}")));
                                if ui.add_enabled(!busy, egui::Button::new("Restore")).clicked() {
                                    self.ask_restore(file.clone());
                                }
                            });
                        }
                    });
                });
            }
            if let Some((rx, reload)) = &self.folder_task {
                match rx.try_recv() {
                    Ok(result) => {
                        if *reload && result.is_ok() {
                            self.reload_settings();
                        }
                        self.folder_said = Some(result);
                        self.folder_task = None;
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        self.folder_said = Some(Err("It stopped without a word".to_string()));
                        self.folder_task = None;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("Working...");
                        });
                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
                    }
                }
            }
            match &self.folder_said {
                Some(Ok(text)) => {
                    ui.colored_label(egui::Color32::from_rgb(120, 200, 120), text);
                }
                Some(Err(why)) => {
                    ui.colored_label(egui::Color32::from_rgb(230, 120, 90), why);
                }
                None => {}
            }
        });
    }

    /// Asks before a restore, then runs it.
    fn ask_restore(&mut self, file: PathBuf) {
        let sure = rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Warning)
            .set_title("Modern Anarchy Online: Restore")
            .set_description(format!("Restore the settings from {}?\n\nThe settings now are replaced (a backup of them is made first); this computer's display and graphics settings stay as they are.", file.display()))
            .set_buttons(rfd::MessageButtons::YesNo)
            .show();
        if sure == rfd::MessageDialogResult::Yes {
            self.folder_job(true, move || crate::settingsfolder::restore(&file));
        }
    }

    /// The settings read again (a restore or another folder's changed them): what OK writes is what is there now.
    fn reload_settings(&mut self) {
        let settings = Settings::load();
        self.width = settings.width.to_string();
        self.height = settings.height.to_string();
        self.themes = crate::theme::available(&settings.aou_mod);
        self.settings = settings;
    }

    /// The original client's preferences: where from, Browse, Import (done at once, not by OK), and what it did.
    fn original_prefs(&mut self, ui: &mut egui::Ui) {
        ui.group(|ui| {
            ui.set_width(ui.available_width());
            ui.strong("The original client's preferences");
            ui.label("Window places, shortcut bars, macros, chat windows, keys, scripts, ignore lists and settings from the original client's folder on this computer, or Browse to a copy. The old files here go to a backup folder.");
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.import_from).desired_width(270.0).hint_text("the original's Prefs folder, or a folder above it"));
                if ui.button("Browse").clicked() {
                    let mut picker = rfd::FileDialog::new().set_title("The original client's preferences");
                    if Path::new(self.import_from.trim()).is_dir() {
                        picker = picker.set_directory(self.import_from.trim());
                    }
                    if let Some(folder) = picker.pick_folder() {
                        self.import_from = folder.display().to_string();
                        self.imported = None;
                    }
                }
                if ui.add_enabled(!self.import_from.trim().is_empty() && self.importing.is_none(), egui::Button::new("Import")).clicked() {
                    let sure = rfd::MessageDialog::new()
                        .set_level(rfd::MessageLevel::Warning)
                        .set_title("Modern Anarchy Online: Import")
                        .set_description(format!("Import the original client's preferences from {}?\n\nThe characters found there take the original's window places and settings; this client's earlier files are kept in a backup folder.", self.import_from.trim()))
                        .set_buttons(rfd::MessageButtons::YesNo)
                        .show();
                    if sure == rfd::MessageDialogResult::Yes {
                        let (tx, rx) = std::sync::mpsc::channel();
                        let (from, settings) = (PathBuf::from(self.import_from.trim()), Settings::path());
                        std::thread::spawn(move || {
                            let _ = tx.send(crate::prefsimport::import(&from, &settings).map(|report| report.text()));
                        });
                        self.importing = Some(rx);
                        self.imported = None;
                    }
                }
            });
            if let Some(rx) = &self.importing {
                match rx.try_recv() {
                    Ok(result) => {
                        self.imported = Some(result);
                        self.importing = None;
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        self.imported = Some(Err("The import stopped without a word".to_string()));
                        self.importing = None;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("Importing...");
                        });
                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
                    }
                }
            }
            match &self.imported {
                Some(Ok(text)) => {
                    ui.colored_label(egui::Color32::from_rgb(120, 200, 120), text);
                }
                Some(Err(why)) => {
                    ui.colored_label(egui::Color32::from_rgb(230, 120, 90), why);
                }
                None => {}
            }
        });
    }

    /// The text fields into the copies (a field that is no number keeps what was there).
    fn take_fields(&mut self) {
        self.settings.width = self.width.trim().parse().unwrap_or(self.settings.width).clamp(320, 16384);
        self.settings.height = self.height.trim().parse().unwrap_or(self.settings.height).clamp(240, 16384);
        // (the Connection page's OK: each time-out `atoi` of its field, unchecked: Anarchy.exe 0x40ecdc)
        self.prefs.network_timeout = crate::dimensions::page_number(&self.network);
        self.prefs.dimension_timeout = crate::dimensions::page_number(&self.dimension);
        // (a picture of one's own with no file named is the game's pictures)
        self.prefs.background = match (self.background, self.picture.trim()) {
            (1, _) => crate::launchskin::STARS.to_string(),
            (2, file) if !file.is_empty() => file.to_string(),
            _ => crate::launchskin::GAME.to_string(),
        };
    }

    fn visual(&mut self, ui: &mut egui::Ui) {
        ui.group(|ui| {
            ui.set_width(ui.available_width());
            ui.strong("Rendering Device");
            ui.horizontal(|ui| {
                let shown = if self.settings.adapter.is_empty() { "The system's choice".to_string() } else { self.settings.adapter.clone() };
                ui.label(shown);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Change").clicked() {
                        self.choosing_device = !self.choosing_device;
                    }
                });
            });
            if self.choosing_device {
                if ui.selectable_label(self.settings.adapter.is_empty(), "The system's choice").clicked() {
                    self.settings.adapter.clear();
                    self.choosing_device = false;
                }
                for name in self.adapters.clone() {
                    if ui.selectable_label(self.settings.adapter == name, &name).clicked() {
                        self.settings.adapter = name;
                        self.choosing_device = false;
                    }
                }
            }
        });
        ui.group(|ui| {
            ui.set_width(ui.available_width());
            ui.strong("Resolution");
            let (mut window, mut borderless) = mode_boxes(self.settings.mode);
            ui.horizontal(|ui| {
                ui.checkbox(&mut window, "Run In Window");
                ui.add_enabled(window, egui::Checkbox::new(&mut borderless, "Borderless"));
            });
            self.settings.mode = boxes_mode(window, borderless);
            // (a size is the window's own only: the borderless and full-screen modes take the monitor's)
            let sized = self.settings.mode == WindowMode::Windowed;
            ui.add_enabled_ui(sized, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Predefined");
                    let current = format!("{}x{}", self.width.trim(), self.height.trim());
                    egui::ComboBox::from_id_salt("launcher-sizes").selected_text(current).width(150.0).show_ui(ui, |ui| {
                        for (w, h) in self.sizes.clone() {
                            if ui.selectable_label(self.width.trim() == w.to_string() && self.height.trim() == h.to_string(), format!("{w}x{h}")).clicked() {
                                (self.width, self.height) = (w.to_string(), h.to_string());
                            }
                        }
                    });
                });
                ui.horizontal(|ui| {
                    ui.label("Custom");
                    ui.add(egui::TextEdit::singleline(&mut self.width).desired_width(60.0));
                    ui.label("x");
                    ui.add(egui::TextEdit::singleline(&mut self.height).desired_width(60.0));
                });
            });
            if !sized {
                ui.weak("The monitor's own size is used.");
            }
            ui.add_enabled_ui(!sized, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Monitor");
                    let name = monitor_choice;
                    egui::ComboBox::from_id_salt("launcher-monitors").selected_text(name(self.settings.monitor, &self.monitors)).width(220.0).show_ui(ui, |ui| {
                        for i in 0..=self.monitors.len() as u32 {
                            ui.selectable_value(&mut self.settings.monitor, i, name(i, &self.monitors));
                        }
                        // (the monitors of a row as one: the borderless mode's, full screen being one monitor's)
                        ui.add_enabled_ui(self.settings.mode == WindowMode::Borderless, |ui| {
                            let hint = "Full screen covers one monitor: tick Run In Window and Borderless to span";
                            ui.selectable_value(&mut self.settings.monitor, crate::span::CHOICE, crate::span::LABEL).on_disabled_hover_text(hint);
                            ui.selectable_value(&mut self.settings.monitor, crate::span::CHOICE_FILL, crate::span::LABEL_FILL).on_disabled_hover_text(hint);
                        });
                    });
                });
            });
            if let Some(line) = crate::ui::span_line(self.settings.mode, self.settings.monitor, &self.span) {
                ui.weak(line);
            }
        });
        ui.group(|ui| {
            ui.set_width(ui.available_width());
            ui.strong("Quality");
            ui.horizontal(|ui| {
                for preset in Preset::ALL {
                    if ui.selectable_label(preset.matches(&self.settings), preset.name()).on_hover_text("Sets the edges, the shadows, the drawing scale, the two distances and the modern looks that cost the most speed (water, lamps, storms, bloom, effect lights, ambient occlusion, mist): Low has them all original, Medium all but ambient occlusion and mist modern, High and Ultra all modern.").clicked() {
                        preset.apply(&mut self.settings);
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.label("Edges");
                for (value, name, tip) in [(mao_render::Antialiasing::Off, "Off", "One sample a pixel: the sharpest and the most jagged."), (mao_render::Antialiasing::Msaa, "MSAA 4x", "Four samples at the edges of shapes: smooth outlines, plants and fences still shimmer."), (mao_render::Antialiasing::Taa, "TAA", "Each frame blended with the ones before: smooth edges, little shimmer, a little soft."), (mao_render::Antialiasing::Fsr3, "FSR 3", "AMD FSR 3.1: the frames blended and upscaled together: smooth edges and fine detail kept, the sharpest way to draw below 100%.")] {
                    ui.radio_value(&mut self.settings.antialiasing, value, name).on_hover_text(tip);
                }
            });
            ui.horizontal(|ui| {
                ui.label("Shadows");
                for (value, name) in [(mao_render::Shadows::Off, "Off"), (mao_render::Shadows::Low, "Low"), (mao_render::Shadows::Medium, "Medium"), (mao_render::Shadows::High, "High")] {
                    ui.radio_value(&mut self.settings.shadows, value, name);
                }
            });
            // (the modern looks, one a row: a label, then Modern and Original, in columns)
            {
                let s = &mut self.settings;
                let looks: [(&str, &mut bool, &str, &str); 16] = [
                    ("Water", &mut s.modern_water, "This client's own water: what lies under it seen through it, the world mirrored in it, the sun's glint off the waves, foam at the shore.", "The water as the original game drew it."),
                    ("Smoke and steam", &mut s.modern_smoke, "Soft, lit puffs that fade where they meet the ground.", "The original game's sprites."),
                    ("Lamps", &mut s.modern_lighting, "Every lamp, lantern and fire lights what is round it, in its own colour, fading softly; outdoors more as night falls.", "The original game's light only: the sun, the area's ambient and the rooms' baked light."),
                    ("Under water", &mut s.modern_underwater, "The water takes the colours away with the distance, red first, and glows in its own colour; the sunlight comes down in rippling caustics and shafts, dimmer the deeper; the surface above shows the sky in a circle, as from under real water.", "The original game's look: a fog in the water's colour."),
                    ("Lightning", &mut s.modern_lightning, "A strike lights the ground, the buildings and the clouds round it for a moment, as real lightning does.", "The original game's lightning: the bolts and the flashes in the clouds only."),
                    ("Storms", &mut s.modern_storms, "Rain, snow, sand storms and fallout as real storms look: dense rain lit by the sky, wet ground with puddles and splashes, a haze that swallows the distance, dust and sand blowing past and over the ground, the sun dimmed.", "The original game's storms: its lines of rain and dust and its tints over the screen."),
                    ("Wind", &mut s.modern_wind, "Trees, bushes and grass sway in the wind: they lean with it, swing in its gusts, and their leaves flutter; a calm day barely stirs them, a storm bends them.", "The original game's plants: they stand still whatever the weather."),
                    ("Bloom and exposure", &mut s.modern_bloom, "Light brighter than white glows softly round itself (the sun on the water, lamps, fires, lightning) and fades to white instead of clipping; the eye adapts as you go from a bright place into a dark one and back, a part of the way, as eyes do.", "The original game's picture: bright light clipped at white, no adaptation."),
                    ("Effect lights", &mut s.modern_effect_lights, "Glowing effects light what is round them: a nano program's glow on the caster and the ground, fires and sparks on the walls, flickering as they do.", "The original game's effects: they glow but light nothing round them."),
                    ("Confetti parades", &mut s.modern_confetti, "On New Year's Day and the game's anniversary (27 June), confetti and ticker tape fall over the cities' streets for the first minutes of every hour; and for ten minutes over the cities of the side that has just taken a tower base.", "The original game's streets: nothing of the kind falls. (/fxscript confetti still shows it.)"),
                    ("Ambient occlusion", &mut s.modern_ao, "Corners, creases, doorways and the ground under people and things are shaded by how much of the scene closes round them, so they sit in the world instead of floating on it. Costs a little speed.", "The original game's picture: the light alone, no shading in corners or under things."),
                    ("Ambient particles", &mut s.modern_ambient, "Life in the air: fireflies blinking among the bushes and trees at night, pollen and seeds drifting in the sun by day, leaves now and then falling from the trees, and dust hanging in the air indoors. None of it in rain or snow.", "The original game's air: nothing drifting in it."),
                    ("Lava, toxic and ice", &mut s.modern_liquids, "Lava as molten rock: a dark cracked crust drifting on a glowing flow that lights the rocks round it, by night as by day. Toxic pools as a thick sludge that bubbles, with an oily sheen. Ice glossy, mirroring the sky and glittering in the sun.", "The original game's lava and toxic liquid, flat textured sheets, and its ice like any other ground."),
                    ("Breath in the cold", &mut s.modern_breath, "In the cold, among Penumbra's snow and ice or where snow is falling, the characters' breath shows as small puffs of vapour, quicker when they run.", "The original game's characters: no breath to be seen."),
                    ("Mist and light shafts", &mut s.modern_fog, "A thin mist lies in the low ground, thicker in the mornings, evenings and rain; where the sun reaches it, it glows, and the shadows of trees and buildings cut dark shafts through it. Costs some speed.", "The original game's air: the distance fog alone, no mist and no shafts of light."),
                    ("Footprints and splashes", &mut s.modern_footprints, "Footprints left behind on the open ground, darker in the rain and the snow and fading after a while, and splashes and spreading rings where the characters wade through water.", "The original game's ground and water: no marks of anyone walking."),
                ];
                egui::Grid::new("launcher-looks").num_columns(3).spacing([12.0, 4.0]).show(ui, |ui| {
                    for (label, value, modern, original) in looks {
                        ui.label(label);
                        ui.radio_value(value, true, "Modern").on_hover_text(modern);
                        ui.radio_value(value, false, "Original").on_hover_text(original);
                        ui.end_row();
                    }
                });
            }
            ui.add(egui::Slider::new(&mut self.settings.lightning_flash, 0.0..=1.0).step_by(0.05).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)).text("Lightning flashes")).on_hover_text("How strong the lightning's flashes are, in the world and in the clouds. At 0% the bolts still show, with no flash.");
            ui.checkbox(&mut self.settings.soft_flashes, "Soft lightning flashes").on_hover_text("Each strike's light rises and falls once, softly, instead of flickering.");
            ui.checkbox(&mut self.settings.lightning_shake, "Lightning shakes the view").on_hover_text("A strike near the character jolts the view, as in the original game.");
            ui.checkbox(&mut self.settings.texture_compression, "Compressed textures").on_hover_text("Keeps the textures on the graphics card in compressed blocks: about a quarter of the video memory, for a little longer loading. Off: as the files are.");
            ui.horizontal(|ui| {
                ui.label("Drawing scale");
                egui::ComboBox::from_id_salt("launcher-scale").selected_text(scale_name(self.settings.render_scale)).width(170.0).show_ui(ui, |ui| {
                    for (scale, _) in SCALES {
                        ui.selectable_value(&mut self.settings.render_scale, scale, scale_name(scale));
                    }
                });
            });
            // (the sharpening is the upscaler's: it does nothing at the window's own size)
            if self.settings.render_scale < 0.999 {
                // (the setting counts stops down from the sharpest: shown the other way round, more to the right)
                let mut sharpening = 2.0 - self.settings.sharpness.clamp(0.0, 2.0);
                if ui.add(egui::Slider::new(&mut sharpening, 0.0..=2.0).step_by(0.05).show_value(false).text("Sharpening")).changed() {
                    self.settings.sharpness = 2.0 - sharpening;
                }
            }
            ui.add(egui::Slider::new(&mut self.settings.view_distance, 150.0..=6000.0).text("View distance").fixed_decimals(0));
            ui.add(egui::Slider::new(&mut self.settings.char_distance, 0.0..=400.0).step_by(5.0).custom_formatter(|v, _| if v < 1.0 { "all".to_string() } else { format!("{v:.0}") }).text("Character distance"));
        });
        ui.group(|ui| {
            ui.set_width(ui.available_width());
            ui.strong("Frame rate");
            ui.checkbox(&mut self.settings.vsync, "Wait for the monitor's refresh (VSync)");
            ui.horizontal(|ui| {
                ui.label("Limit");
                egui::ComboBox::from_id_salt("launcher-limit").selected_text(limit_name(self.settings.fps_limit, "None")).width(120.0).show_ui(ui, |ui| {
                    for fps in FRAME_LIMITS {
                        ui.selectable_value(&mut self.settings.fps_limit, fps, limit_name(fps, "None"));
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.label("In the background");
                egui::ComboBox::from_id_salt("launcher-background").selected_text(limit_name(self.settings.background_fps, "The same")).width(120.0).show_ui(ui, |ui| {
                    for fps in BACKGROUND_LIMITS {
                        ui.selectable_value(&mut self.settings.background_fps, fps, limit_name(fps, "The same"));
                    }
                });
            });
        });
    }

    fn gui(&mut self, ui: &mut egui::Ui) {
        // (the original game's own folder, which everything the client shows is read from: first on the page, as a
        // tester did not find it at the foot of the folders, under three other groups)
        ui.group(|ui| {
            ui.set_width(ui.available_width());
            ui.strong("Anarchy Online folder");
            ui.label("The installed game, which this client reads everything it shows from. Found by itself in the usual places (C:\\Funcom, the program folders, Steam); Browse to use another.");
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.settings.game_dir).desired_width(270.0).hint_text("the folder with cd_image in it"));
                if ui.button("Browse").clicked() {
                    let mut picker = rfd::FileDialog::new().set_title("The Anarchy Online folder");
                    if Path::new(self.settings.game_dir.trim()).is_dir() {
                        picker = picker.set_directory(self.settings.game_dir.trim());
                    }
                    if let Some(folder) = picker.pick_folder() {
                        self.settings.game_dir = folder.display().to_string();
                    }
                }
                if ui.button("Open").clicked() && Path::new(self.settings.game_dir.trim()).is_dir() {
                    open_outside(self.settings.game_dir.trim());
                }
            });
            if self.checked.as_ref().is_none_or(|(text, _)| *text != self.settings.game_dir) {
                self.checked = Some((self.settings.game_dir.clone(), check_game_dir(Path::new(self.settings.game_dir.trim()))));
            }
            match self.checked.as_ref().map(|(_, result)| result) {
                Some(Ok(version)) => ui.colored_label(egui::Color32::from_rgb(120, 200, 120), format!("The game is there, version {version}.")),
                Some(Err(why)) => ui.colored_label(egui::Color32::from_rgb(230, 120, 90), why),
                None => ui.label(""),
            };
        });
        ui.group(|ui| {
            ui.set_width(ui.available_width());
            ui.strong("Skin");
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("launcher-themes").selected_text(self.settings.theme.clone()).width(220.0).show_ui(ui, |ui| {
                    for name in self.themes.clone() {
                        ui.selectable_value(&mut self.settings.theme, name.clone(), name);
                    }
                });
                if ui.button("Set Default").clicked() {
                    self.settings.theme = Settings::default().theme;
                }
            });
            ui.horizontal(|ui| {
                ui.label("Skin folder");
                ui.add(egui::TextEdit::singleline(&mut self.settings.gui_dir).desired_width(260.0));
            });
        });
        ui.group(|ui| {
            ui.set_width(ui.available_width());
            ui.strong("Launcher");
            ui.horizontal(|ui| {
                ui.label("Background");
                let names = ["The game's pictures", "Stars and the steel emblem", "A picture of your own"];
                egui::ComboBox::from_id_salt("launcher-skin").selected_text(names[self.background.min(2)]).width(200.0).show_ui(ui, |ui| {
                    for (i, name) in names.into_iter().enumerate() {
                        ui.selectable_value(&mut self.background, i, name);
                    }
                });
            });
            if self.background == 2 {
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.picture).desired_width(290.0).hint_text("a picture of 794 by 575, or of that shape"));
                    if ui.button("Browse").clicked() {
                        if let Some(file) = rfd::FileDialog::new().set_title("The launcher's background").add_filter("Pictures", &["png", "jpg", "jpeg", "bmp"]).pick_file() {
                            self.picture = file.display().to_string();
                        }
                    }
                });
            }
            ui.checkbox(&mut self.prefs.page, "The game's news page over the top");
        });
        ui.group(|ui| {
            ui.set_width(ui.available_width());
            ui.strong("Font");
            ui.checkbox(&mut self.settings.original_font, "The original's own font");
            ui.horizontal(|ui| {
                ui.spacing_mut().slider_width = 170.0;
                ui.add(egui::Slider::new(&mut self.settings.ui_scale, 0.6..=2.0).step_by(0.05).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)).text("Interface size"));
                if ui.button("Set Default").clicked() {
                    self.settings.ui_scale = Settings::default().ui_scale;
                }
            });
        });
        ui.group(|ui| {
            ui.set_width(ui.available_width());
            ui.strong("Colours");
            ui.horizontal(|ui| {
                egui::ComboBox::from_label("Colour filter").selected_text(self.settings.colour_filter.label()).show_ui(ui, |ui| {
                    for kind in mao_render::colourfilter::ColourVision::ALL {
                        ui.selectable_value(&mut self.settings.colour_filter, kind, kind.label());
                    }
                })
                .response
                .on_hover_text("For players who do not tell some colours apart: the whole picture, world and interface, with the colours that eye loses moved into the ones it sees. Greys stay as they are.");
            });
            if self.settings.colour_filter != mao_render::colourfilter::ColourVision::Usual {
                ui.horizontal(|ui| {
                    ui.spacing_mut().slider_width = 170.0;
                    ui.add(egui::Slider::new(&mut self.settings.colour_strength, 0.1..=1.0).step_by(0.05).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)).text("Filter strength"));
                });
            }
        });
    }

    /// The settings' files: where they are kept, their backups, the original's imported, this computer's folders.
    fn files(&mut self, ui: &mut egui::Ui) {
        self.settings_folder(ui);
        self.original_prefs(ui);
        ui.group(|ui| {
            ui.set_width(ui.available_width());
            ui.strong("Folders");
            for (name, folder) in [("This computer", crate::settingsfolder::local_dir()), ("Screenshots", Settings::local_file("screenshots")), ("Chat logs", Settings::local_file("chat"))] {
                ui.horizontal(|ui| {
                    ui.add_sized([92.0, 18.0], egui::Label::new(name));
                    let mut shown = folder.display().to_string();
                    ui.add_enabled(false, egui::TextEdit::singleline(&mut shown).desired_width(218.0));
                    if ui.button("Open").clicked() {
                        let _ = std::fs::create_dir_all(&folder);
                        open_outside(&folder.display().to_string());
                    }
                });
            }
        });
    }

    fn connection(&mut self, ui: &mut egui::Ui) {
        ui.group(|ui| {
            ui.set_width(ui.available_width());
            ui.strong("Timeouts");
            for (label, field) in [("Server answer time-out (seconds):", &mut self.network), ("Dimension list time-out (seconds):", &mut self.dimension)] {
                ui.horizontal(|ui| {
                    ui.add_sized([230.0, 18.0], egui::Label::new(label));
                    ui.add(egui::TextEdit::singleline(field).desired_width(50.0));
                });
            }
        });
        // (only Windows can run Funcom's patcher: elsewhere the client's own is all there is)
        if cfg!(windows) {
            ui.group(|ui| {
                ui.set_width(ui.available_width());
                ui.strong("Patching");
                ui.checkbox(&mut self.prefs.funcom_patcher, "Patch with Funcom's patcher (AnarchyPatcher.exe)");
                ui.weak("Off: PATCH patches the game here, in the launcher's window, from Funcom's servers. On: PATCH starts Funcom's own patcher, as the original's launcher does (Windows asks for an administrator's rights, which a game under the program folders needs).");
            });
        }
    }

    fn show(&mut self, ctx: &egui::Context) -> Option<Closed> {
        let mut closed = None;
        egui::Window::new("Settings").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).fixed_size(egui::vec2(440.0, 520.0)).show(ctx, |ui| {
            ui.horizontal(|ui| {
                for (i, name) in ["Visual", "GUI", "Connection", "Files"].into_iter().enumerate() {
                    if ui.selectable_label(self.tab == i, name).clicked() {
                        self.tab = i;
                    }
                }
            });
            ui.separator();
            egui::ScrollArea::vertical().max_height(440.0).show(ui, |ui| match self.tab {
                0 => self.visual(ui),
                1 => self.gui(ui),
                2 => self.connection(ui),
                _ => self.files(ui),
            });
            ui.separator();
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Cancel").clicked() {
                    closed = Some(Closed::Cancel);
                }
                if ui.button("   OK   ").clicked() {
                    closed = Some(Closed::Ok);
                }
            });
        });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            closed = Some(Closed::Cancel);
        }
        closed
    }
}

struct Gfx {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    gpu: Gpu,
    ui: Ui,
    pictures: Option<Pictures>,
    #[cfg(any(windows, target_os = "macos"))]
    page: Option<(wry::WebView, wry::WebContext)>,
    frames: u32,
    /// When the window drew its first frame, and whether the page was opened since.
    first_frame: Option<Instant>,
    page_tried: bool,
    /// The window is on the screen (it is made hidden and shows with its first frame), and when it was made.
    shown: bool,
    created: Instant,
    /// The page: set by it when it has loaded, when it was opened, and whether it is on the screen now.
    #[cfg(any(windows, target_os = "macos"))]
    page_loaded: Arc<std::sync::atomic::AtomicBool>,
    #[cfg(any(windows, target_os = "macos"))]
    page_opened: Option<Instant>,
    /// When the page was first seen to have loaded.
    #[cfg(any(windows, target_os = "macos"))]
    page_loaded_at: Option<Instant>,
    #[cfg(any(windows, target_os = "macos"))]
    page_up: bool,
}

impl Gfx {
    fn show(&mut self) {
        if !self.shown {
            self.shown = true;
            self.window.set_visible(true);
        }
    }
}

struct Launch {
    game: String,
    settings: Settings,
    prefs: Prefs,
    gfx: Option<Gfx>,
    dimensions: Vec<Dimension>,
    selected: usize,
    status: String,
    list: Option<Receiver<Result<String, String>>>,
    local_version: String,
    /// The game's expansion mark from `version.id` (`_EP1`, `_EP2` or nothing), which the patcher is given.
    episode: &'static str,
    titled: String,
    dialog: Option<Dialog>,
    play: bool,
    /// The folder is the game's (PLAY needs it).
    game_ok: bool,
    /// The settings chose another game folder: the launcher starts again.
    restart: bool,
    /// The settings chose another background: the pictures are made anew.
    new_pictures: bool,
    started: Instant,
    /// The window or its graphics could not be started: the run ends with this.
    failed: Option<String>,
    /// `MAO_LAUNCH_QUIT=<seconds>`: the window closes by itself (for pictures of it).
    quit_after: Option<f32>,
    play_after: Option<f32>,
    /// The game's licence text while it waits to be accepted (`anarchy.eula`, dialog 152 of Anarchy.exe).
    eula: Option<String>,
    /// The licence was declined: the launcher ends.
    declined: bool,
    /// PATCH was pressed and the patcher's start is answered: the launcher ends, whether it started or not.
    patching: bool,
    /// PATCH is starting the patcher: what came of it.
    patcher: Option<Receiver<Result<(), String>>>,
    /// Why the patcher could not be started: told in a box of the system's once the launcher's window is gone.
    patch_failed: Option<String>,
    /// The launcher's own install and patch (`launchinstall.rs`): their windows and the work behind them.
    getting: crate::launchinstall::Getting,
}

impl Launch {
    fn dimension(&self) -> Option<&Dimension> {
        self.dimensions.get(self.selected)
    }

    /// PATCH with Funcom's patcher: the game's AnarchyPatcher.exe, opened in the game's folder with the dimension's
    /// version and the game's expansion mark, and the launcher closes, as Cancel closes it: Anarchy.exe 0x40c13d,
    /// 0x407d37 ShellExecuteEx "open", mfc100 ordinal 8137 EndDialog(2). The original closes on a failure too, with
    /// only a line in Anarchy.err; here the failure is also told in a box once the launcher is gone, since a window
    /// that just goes looks like a crash. Started off the window's thread: Windows' box asking for the
    /// administrator's rights waits for an answer.
    fn start_funcom_patcher(&mut self) {
        let argument = dimensions::patcher_argument(self.dimension().map_or("", |d| d.version.as_str()), self.episode);
        let folder = PathBuf::from(&self.game);
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(start_patcher(&folder, &argument));
        });
        self.patcher = Some(rx);
        self.status = "Starting the patcher (Windows asks for permission)...".into();
    }

    fn set_list(&mut self, text: &str) {
        let list = dimensions::parse(text);
        if list.is_empty() {
            return;
        }
        let wanted = self.dimension().map(|d| d.name.clone()).unwrap_or_else(|| self.prefs.dimension.clone());
        self.selected = list.iter().position(|d| d.name.eq_ignore_ascii_case(&wanted)).unwrap_or(0);
        self.dimensions = list;
    }

    /// The window's inside, drawn each frame; says whether the page may be shown over its top.
    fn screen(&mut self, ctx: &egui::Context, pictures: &Pictures, monitor: &dyn Fn() -> Screens) -> bool {
        if let Some(rx) = &self.patcher {
            let got = match rx.try_recv() {
                Ok(result) => Some(result),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => Some(Err("It ended without an answer.".to_string())),
                Err(std::sync::mpsc::TryRecvError::Empty) => None,
            };
            if let Some(result) = got {
                self.patcher = None;
                self.status.clear();
                // (the launcher closes either way, as the original's EndDialog(2) after its ShellExecuteEx: the launcher
                // may be among what a patch replaces)
                self.patching = true;
                if let Err(why) = result {
                    eprintln!("could not start the patcher: {why}");
                    crate::crash::note(&format!("the launcher could not start the patcher: {why}"));
                    let (name, wanted) = self.dimension().map_or((String::new(), String::new()), |d| (d.name.clone(), d.version.clone()));
                    self.patch_failed = Some(patch_failed_text(&why, &name, &wanted, &self.local_version, &self.game));
                }
            }
        }
        if let Some(rx) = &self.list {
            // (a download that ended without a word, its thread gone, is one that failed)
            let got = match rx.try_recv() {
                Ok(result) => Some(result),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => Some(Err("the download ended without an answer".to_string())),
                Err(std::sync::mpsc::TryRecvError::Empty) => None,
            };
            if let Some(result) = got {
                self.list = None;
                match result {
                    Ok(text) => {
                        let _ = std::fs::write(dimensions::cache_path(), &text);
                        self.set_list(&text);
                        self.status.clear();
                    }
                    Err(e) => {
                        eprintln!("the dimension list: {e}");
                        self.status = if self.dimensions.is_empty() { "The dimension server did not answer.".into() } else { "The dimension server did not answer: this is the list kept from before.".into() };
                    }
                }
            }
        }
        // (the launcher's windows easy to read: once, as the context keeps it)
        if ctx.global_style().visuals.disabled_alpha != DISABLED_ALPHA {
            ctx.global_style_mut(|style| readable(&mut style.visuals));
        }
        let screen = ctx.content_rect();
        // (a window of no size, as a minimized one is told to be on some systems: nothing to lay out)
        if screen.width() < 8.0 || screen.height() < 8.0 {
            return self.dialog.is_none() && self.prefs.page;
        }
        let k = screen.width() / WIDTH;
        let at = |r: [f32; 4]| egui::Rect::from_min_size(screen.min + egui::vec2(r[0], r[1]) * k, egui::vec2(r[2], r[3]) * k);
        let whole = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        let enabled = self.dialog.is_none() && self.eula.is_none() && !self.getting.busy();
        let mut open_settings = false;
        // (`MAO_LAUNCH_PATCH`: PATCH presses itself, once the dimensions are there)
        let press_patch = enabled && self.list.is_none() && self.getting.patch_due(self.started.elapsed().as_secs_f32());
        let no_pictures = ButtonPictures::default();
        egui::Area::new(egui::Id::unique("launcher")).order(egui::Order::Background).fixed_pos(screen.min).show(ctx, |ui| {
            ui.set_min_size(screen.size());
            let painter = ui.painter().clone();
            match &pictures.background {
                Some(texture) => {
                    painter.image(texture.id(), screen, whole, egui::Color32::WHITE);
                }
                None => {
                    painter.rect_filled(screen, 0.0, egui::Color32::from_rgb(12, 12, 12));
                }
            }
            if let Some(sky) = &pictures.sky {
                // (the stars that change: a point and a faint ring of light round it, both added to the sky)
                let seconds = self.started.elapsed().as_secs_f32();
                for star in &sky.twinklers {
                    let centre = screen.min + egui::vec2(star.at[0] * screen.width(), star.at[1] * screen.height());
                    let light = |part: f32| egui::Color32::from_rgba_premultiplied((star.colour[0] as f32 * part) as u8, (star.colour[1] as f32 * part) as u8, (star.colour[2] as f32 * part) as u8, 0);
                    let bright = star.brightness(seconds);
                    painter.circle_filled(centre, star.radius * k * 2.8, light(bright * 0.09));
                    painter.circle_filled(centre, star.radius * k, light(bright));
                }
                if let Some(emblem) = &sky.emblem {
                    let rect = at(crate::launchskin::emblem_place(self.prefs.page));
                    // (a blue light behind it, added to the sky, so the dark steel stands off the dark)
                    let glow = egui::Rect::from_center_size(rect.center(), egui::vec2(rect.height() * 1.7, rect.height() * 1.9));
                    painter.image(sky.glow.id(), glow, whole, egui::Color32::from_rgba_premultiplied(30, 54, 112, 0));
                    painter.image(emblem.id(), rect, whole, egui::Color32::WHITE);
                }
            }
            // (the page's place while it is away: a line saying so, or what the list is waiting for)
            if !self.status.is_empty() {
                painter.text(at([403.0, 452.0, 0.0, 0.0]).min, egui::Align2::LEFT_TOP, &self.status, egui::FontId::proportional(11.0 * k), egui::Color32::from_gray(190));
            }
            let button = |ui: &mut egui::Ui, id: &'static str, r: [f32; 4], textures: &ButtonPictures, on: bool, label: &str| -> bool {
                let rect = at(r);
                let response = ui.interact(rect, egui::Id::unique(id), if on { egui::Sense::click() } else { egui::Sense::hover() });
                let which = if !on { 2 } else if response.hovered() { 1 } else { 0 };
                match textures[which].as_ref().or(textures[0].as_ref()) {
                    Some(texture) => {
                        painter.image(texture.id(), rect, whole, egui::Color32::WHITE);
                    }
                    None => {
                        let fill = if !on { egui::Color32::from_gray(60) } else if response.hovered() { egui::Color32::from_rgb(230, 120, 40) } else { egui::Color32::from_rgb(200, 90, 20) };
                        painter.rect_filled(rect, 2.0, fill);
                        painter.text(rect.center(), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(rect.height() * 0.5), egui::Color32::WHITE);
                    }
                }
                on && response.clicked()
            };
            if button(ui, "launcher-settings", SETTINGS_BUTTON, &pictures.settings, enabled, "SETTINGS") {
                open_settings = true;
            }
            // (PLAY is PATCH while the dimension needs a patch, and starts the patcher; an older server is refused, as the
            // original's click check 0x40b60f does)
            let state = self.dimension().map_or(dimensions::VersionState::Same, |d| dimensions::version_state(&self.local_version, &d.version));
            // (with no game folder PLAY's place holds INSTALL, a plain button: the pictures are the game's)
            let (faces, label) = if !self.game_ok {
                (&no_pictures, "INSTALL")
            } else if state == dimensions::VersionState::NeedPatch {
                (&pictures.patch, "PATCH")
            } else {
                (&pictures.play, "PLAY")
            };
            let on = if self.game_ok { enabled && self.dimension().is_some() && self.patcher.is_none() } else { enabled };
            let pressed = button(ui, "launcher-play", PLAY_BUTTON, faces, on, label);
            if !self.game_ok {
                if pressed {
                    self.getting.offer(&self.settings.game_dir);
                }
            } else if pressed || (press_patch && on && state == dimensions::VersionState::NeedPatch) {
                match state {
                    dimensions::VersionState::Same => self.play = true,
                    // (the client's own patcher, unless Funcom's is asked for where it can be run)
                    dimensions::VersionState::NeedPatch if crate::launchinstall::own_patcher(&self.prefs) => self.getting.patch(Path::new(&self.game)),
                    dimensions::VersionState::NeedPatch => self.start_funcom_patcher(),
                    dimensions::VersionState::OldServer => {
                        self.status = format!("{} runs an older version ({}) than this game folder ({}).", self.dimension().map_or("", |d| d.name.as_str()), self.dimension().map_or("", |d| d.version.as_str()), self.local_version);
                    }
                }
            }
            // (the dimensions: a plain white list box as the original's)
            let list = at(LIST);
            ui.scope_builder(egui::UiBuilder::new().max_rect(list), |ui| {
                if !enabled {
                    ui.disable();
                }
                *ui.visuals_mut() = egui::Visuals::light();
                ui.visuals_mut().override_text_color = Some(egui::Color32::BLACK);
                ui.spacing_mut().interact_size.y = list.height();
                let widgets = &mut ui.visuals_mut().widgets;
                for w in [&mut widgets.inactive, &mut widgets.hovered, &mut widgets.active, &mut widgets.open] {
                    w.corner_radius = egui::CornerRadius::ZERO;
                    w.weak_bg_fill = egui::Color32::WHITE;
                    w.bg_fill = egui::Color32::WHITE;
                }
                let local = self.local_version.clone();
                let named = |d: &Dimension| format!("{}{}", d.name, dimensions::version_label(dimensions::version_state(&local, &d.version)));
                let shown = self.dimension().map_or_else(|| "(no dimension)".to_string(), named);
                egui::ComboBox::from_id_salt("launcher-dimensions").selected_text(shown).width(list.width()).show_ui(ui, |ui| {
                    for (i, d) in self.dimensions.iter().enumerate() {
                        ui.selectable_value(&mut self.selected, i, named(d));
                    }
                });
            });
        });
        if open_settings {
            self.dialog = Some(Dialog::new(&self.settings, &self.prefs, monitor()));
        }
        // (the licence: I Accept goes on, I Decline ends the launcher, as dialog 152 does)
        if let Some(text) = &self.eula {
            let mut answer = None;
            egui::Window::new("End User License Agreement").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).fixed_size(egui::vec2(screen.width().min(560.0) - 40.0, screen.height().min(480.0) - 90.0)).show(ctx, |ui| {
                egui::ScrollArea::vertical().max_height(screen.height().min(480.0) - 150.0).show(ui, |ui| {
                    ui.label(text.as_str());
                });
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("I accept").clicked() {
                        answer = Some(true);
                    }
                    if ui.button("I decline").clicked() {
                        answer = Some(false);
                    }
                });
            });
            match answer {
                Some(true) => {
                    self.eula = None;
                    self.prefs.eula = true;
                    self.prefs.save();
                }
                Some(false) => self.declined = true,
                None => {}
            }
        }
        if let Some(dialog) = self.dialog.as_mut() {
            match dialog.show(ctx) {
                Some(Closed::Ok) => {
                    dialog.take_fields();
                    self.settings = dialog.settings.clone();
                    self.settings.game_dir = self.settings.game_dir.trim().to_string();
                    self.new_pictures = dialog.prefs.background != self.prefs.background || dialog.prefs.page != self.prefs.page;
                    self.prefs = dialog.prefs.clone();
                    self.settings.save();
                    self.dialog = None;
                    // (another game folder: the launcher starts again with it, since its pictures, its page, its
                    // version and the interface's skin all came from the old one)
                    if self.settings.game_dir != self.game {
                        self.restart = true;
                    }
                }
                Some(Closed::Cancel) => self.dialog = None,
                None => {}
            }
        }
        // (the launcher's own install and patch: `launchinstall.rs`)
        if self.dialog.is_none() && self.eula.is_none() {
            use crate::launchinstall::Outcome;
            match self.getting.show(ctx) {
                Some(Outcome::ChooseFolder) => {
                    let mut dialog = Dialog::new(&self.settings, &self.prefs, monitor());
                    dialog.tab = 1;
                    self.dialog = Some(dialog);
                }
                Some(Outcome::Began(folder)) => {
                    self.settings.game_dir = folder;
                    self.settings.save();
                    self.status.clear();
                }
                // (the launcher starts again with the folder, as after another was chosen in the settings)
                Some(Outcome::Use { folder, licence }) => {
                    self.settings.game_dir = folder;
                    self.settings.save();
                    self.prefs.eula |= licence;
                    self.restart = true;
                }
                Some(Outcome::Patched(version)) => {
                    self.local_version = version.split('_').next().unwrap_or("").to_string();
                    self.episode = dimensions::episode(&version);
                    self.status = format!("The game is patched to version {}.", self.local_version);
                }
                Some(Outcome::FuncomPatcher) => self.start_funcom_patcher(),
                Some(Outcome::Said(text)) => self.status = text,
                None => {}
            }
        }
        if let Some(name) = self.dimension().map(|d| d.name.clone()).filter(|n| *n != self.prefs.dimension) {
            self.prefs.dimension = name;
        }
        // (the page is a window of its own over the top: away while the settings are open over it, and when the
        // launcher's settings leave it out)
        self.dialog.is_none() && self.eula.is_none() && self.prefs.page && !self.getting.busy()
    }
}

/// The sizes of the monitor the window is on (its video modes and its own) and every monitor's name with its size.
fn screens(window: &Window) -> Screens {
    let sizes = window.current_monitor().map(|m| m.video_modes().map(|v| (v.size().width, v.size().height)).chain(std::iter::once((m.size().width, m.size().height))).collect()).unwrap_or_default();
    let span = crate::viewer::window_span(window);
    Screens { sizes, monitors: monitor_names(window), span: (crate::span::note(&span, false), crate::span::note(&span, true)) }
}

/// The system's monitors as the settings name them: their number (the settings' `monitor`), name and size.
pub fn monitor_names(window: &Window) -> Vec<String> {
    window.available_monitors().enumerate().map(|(i, m)| format!("{}: {} ({}x{})", i + 1, m.name().unwrap_or_else(|| "monitor".into()), m.size().width, m.size().height)).collect()
}

/// A monitor choice's name: 0 the window's own, a span of its row (`span::CHOICE`, `CHOICE_FILL`), else the system's
/// n-th.
pub fn monitor_choice(choice: u32, monitors: &[String]) -> String {
    if crate::span::is_choice(choice) {
        return if crate::span::fills(choice) { crate::span::LABEL_FILL } else { crate::span::LABEL }.to_string();
    }
    if choice == 0 { "The one the window is on".to_string() } else { monitors.get(choice as usize - 1).cloned().unwrap_or_else(|| format!("Monitor {choice}")) }
}

/// A frame limit's name (`none` for 0).
pub fn limit_name(fps: u32, none: &str) -> String {
    if fps == 0 { none.to_string() } else { format!("{fps} a second") }
}

#[cfg(any(windows, target_os = "macos"))]
/// `loaded`: the page sets this when it has loaded (for a caller that made it out of sight, to move it in then).
pub(crate) fn open_page(window: &Window, address: &str, bounds: wry::Rect, loaded: Option<Arc<std::sync::atomic::AtomicBool>>) -> Option<(wry::WebView, wry::WebContext)> {
    let data = Settings::local_path().parent().map_or_else(|| PathBuf::from("Browser"), |d| d.join("Browser"));
    let mut context = wry::WebContext::new(Some(data));
    let mut builder = wry::WebViewBuilder::new_with_web_context(&mut context);
    if let Some(loaded) = loaded {
        builder = builder.with_on_page_load_handler(move |event, _| {
            if matches!(event, wry::PageLoadEvent::Finished) {
                loaded.store(true, std::sync::atomic::Ordering::Relaxed);
            }
        });
    }
    let view = builder
        .with_bounds(bounds)
        .with_background_color((12, 12, 12, 255))
        .with_url(address)
        // (the page's links ask for a new window, as they did of the original's browser control: the system's browser has them)
        .with_new_window_req_handler(|url, _| {
            open_outside(&url);
            wry::NewWindowResponse::Deny
        })
        .build_as_child(window);
    match view {
        Ok(view) => Some((view, context)),
        Err(e) => {
            eprintln!("the launcher's page: {e}");
            None
        }
    }
}

/// The page's place in the window, in the window's own pixels.
#[cfg(any(windows, target_os = "macos"))]
fn page_bounds(size: winit::dpi::PhysicalSize<u32>) -> wry::Rect {
    let height = (size.height as f32 * PAGE_HEIGHT / HEIGHT).round() as u32;
    wry::Rect { position: wry::dpi::PhysicalPosition::new(0, 0).into(), size: wry::dpi::PhysicalSize::new(size.width.max(1), height.max(1)).into() }
}

impl Launch {
    /// The window (hidden: it shows with its first frame) and what draws in it; what could not be had otherwise.
    fn open(&self, event_loop: &ActiveEventLoop) -> Result<Gfx, String> {
        let attributes = Window::default_attributes()
            .with_title(title(&self.local_version, ""))
            .with_window_icon(crate::icon::window_icon())
            .with_inner_size(LogicalSize::new(WIDTH, HEIGHT))
            .with_resizable(false)
            .with_enabled_buttons(winit::window::WindowButtons::CLOSE | winit::window::WindowButtons::MINIMIZE)
            .with_visible(false);
        let window = Arc::new(event_loop.create_window(attributes).map_err(|e| format!("The launcher's window could not be opened: {e}"))?);
        let instance = wgpu::Instance::default();
        let surface = instance.create_surface(window.clone()).map_err(|e| format!("The launcher's window cannot be drawn to: {e}"))?;
        let gpu = Gpu::lenient(&instance, &surface).map_err(|e| format!("No graphics device could be started (the client needs Direct3D 12, Vulkan or Metal): {e}"))?;
        let size = window.inner_size();
        let config = surface.get_default_config(&gpu.adapter, size.width.max(1), size.height.max(1)).ok_or("The graphics device cannot draw to the launcher's window.")?;
        surface.configure(&gpu.device, &config);
        let ui = Ui::new(&window, &gpu, config.format, &self.settings);
        Ok(Gfx {
            window,
            surface,
            config,
            gpu,
            ui,
            pictures: None,
            #[cfg(any(windows, target_os = "macos"))]
            page: None,
            frames: 0,
            first_frame: None,
            page_tried: false,
            shown: false,
            created: Instant::now(),
            #[cfg(any(windows, target_os = "macos"))]
            page_loaded: Arc::default(),
            #[cfg(any(windows, target_os = "macos"))]
            page_opened: None,
            #[cfg(any(windows, target_os = "macos"))]
            page_loaded_at: None,
            #[cfg(any(windows, target_os = "macos"))]
            page_up: false,
        })
    }

    /// One frame of the window.
    fn draw(&mut self, gfx: &mut Gfx, event_loop: &ActiveEventLoop) {
        // (a minimized window has no size to draw at)
        if gfx.window.is_minimized() == Some(true) {
            return;
        }
        match gfx.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                let view = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());
                let size = (gfx.config.width, gfx.config.height);
                let game = self.game.clone();
                let window = gfx.window.clone();
                let monitor = move || screens(&window);
                let pictures = &mut gfx.pictures;
                let mut page_may_show = true;
                let ui_frame = gfx.ui.run_custom(&gfx.window, &mut |ctx| {
                    let pictures = pictures.get_or_insert_with(|| crate::crash::guarded("the launcher's pictures", || load_pictures(ctx, Path::new(&game), &self.prefs)).unwrap_or_default());
                    page_may_show = self.screen(ctx, pictures, &monitor);
                });
                if std::mem::take(&mut self.new_pictures) {
                    gfx.pictures = None;
                }
                // (the page is on the screen once it has loaded, and not while the settings are open over it)
                #[cfg(not(any(windows, target_os = "macos")))]
                let _ = page_may_show;
                #[cfg(any(windows, target_os = "macos"))]
                if let Some((page, _)) = &gfx.page {
                    if gfx.page_loaded_at.is_none() && gfx.page_loaded.load(std::sync::atomic::Ordering::Relaxed) {
                        gfx.page_loaded_at = Some(Instant::now());
                    }
                    let loaded = gfx.page_loaded_at.is_some_and(|t| t.elapsed() > PAGE_SETTLE) || gfx.page_opened.is_some_and(|t| t.elapsed() > PAGE_WAIT);
                    let wanted = page_may_show && loaded;
                    if wanted != gfx.page_up {
                        gfx.page_up = wanted;
                        let size = gfx.window.inner_size();
                        let _ = page.set_bounds(if wanted { page_bounds(size) } else { page_away(size) });
                        if !wanted {
                            let _ = page.focus_parent();
                        }
                    }
                }
                let wanted = title(&self.local_version, self.dimension().map_or("", |d| d.version.as_str()));
                if wanted != self.titled {
                    gfx.window.set_title(&wanted);
                    self.titled = wanted;
                }
                // (one pass: cleared and painted, with nothing presented between)
                gfx.ui.paint_over(&gfx.gpu, &view, size, ui_frame, wgpu::LoadOp::Clear(wgpu::Color { r: 0.0, g: 0.0, b: 0.0, a: 1.0 }));
                gfx.window.pre_present_notify();
                gfx.gpu.queue.present(frame);
                gfx.show();
                // (the page is opened once the window has been drawing itself for half a second: opened before the
                // first frame, the window's own drawing never showed under it, and once in a dozen starts neither did
                // it when the page came after the third frame; the surface is set up anew after it for the same reason)
                gfx.frames += 1;
                // (`MAO_LAUNCH_PANIC=frame`: the window fails at its thirtieth frame, to see what a person is told)
                assert!(gfx.frames != 30 || std::env::var("MAO_LAUNCH_PANIC").as_deref() != Ok("frame"), "made to fail (MAO_LAUNCH_PANIC=frame)");
                let drawing_since = *gfx.first_frame.get_or_insert_with(Instant::now);
                #[cfg(any(windows, target_os = "macos"))]
                if !gfx.page_tried && self.prefs.page && gfx.frames >= 10 && drawing_since.elapsed() > Duration::from_millis(500) && std::env::var_os("MAO_LAUNCH_NO_PAGE").is_none() {
                    gfx.page_tried = true;
                    if let Some(address) = dimensions::page_address(Path::new(&self.game)) {
                        // (out of sight until it has loaded; a page that cannot be made is done without)
                        let (window, loaded, bounds) = (gfx.window.clone(), gfx.page_loaded.clone(), page_away(gfx.window.inner_size()));
                        gfx.page = crate::crash::guarded("the launcher's page", move || open_page(&window, &address, bounds, Some(loaded))).flatten();
                        gfx.page_opened = Some(Instant::now());
                        gfx.page_up = false;
                        // (nothing of the frame just shown may be held when the surface is set up anew: Direct3D 12
                        // refuses to make the window's pictures anew while a view of one is alive, "Invalid surface",
                        // which closed the launcher a second after it opened on every machine drawing with it;
                        // Vulkan lets it pass)
                        drop(view);
                        gfx.surface.configure(&gfx.gpu.device, &gfx.config);
                        // (the surface set up anew holds nothing: its next frame now, not a sixtieth of a second on)
                        return self.draw(gfx, event_loop);
                    }
                }
                // (`MAO_LAUNCH_PLAY=<seconds>`: PLAY presses itself, for a test of the way into the login)
                if self.play_after.is_some_and(|s| self.started.elapsed().as_secs_f32() > s) && self.list.is_none() && self.game_ok {
                    self.play = true;
                }
                // (a patch step that is writing is waited for: `Getting::may_close`)
                let quit = self.quit_after.is_some_and(|s| self.started.elapsed().as_secs_f32() > s) && self.getting.may_close();
                if self.play || self.restart || self.declined || self.patching || quit || self.getting.closed() {
                    gfx.window.set_visible(false);
                    event_loop.exit();
                } else {
                    gfx.window.request_redraw();
                }
            }
            // (a window not on the screen is given no frame on macOS: nothing is wrong with the surface then; a window
            // still hidden shows, since it may be given none before it does)
            wgpu::CurrentSurfaceTexture::Occluded | wgpu::CurrentSurfaceTexture::Timeout => gfx.show(),
            _ => {
                gfx.show();
                gfx.surface.configure(&gfx.gpu.device, &gfx.config);
            }
        }
    }
}

/// The page's place while it is not to be seen: its own size, beside the window's inside (a child window is cut
/// off at its parent's edge).
#[cfg(any(windows, target_os = "macos"))]
fn page_away(size: winit::dpi::PhysicalSize<u32>) -> wry::Rect {
    let mut bounds = page_bounds(size);
    bounds.position = wry::dpi::PhysicalPosition::new(-(size.width.max(1) as i32) - 64, 0).into();
    bounds
}

impl ApplicationHandler for Launch {
    /// The window is drawn about sixty times a second whatever else happens: asking for the next frame from inside a frame
    /// alone stopped once the page (a window of its own with its own messages) was there, and with it the buttons.
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(mut gfx) = self.gfx.take() {
            if gfx.shown {
                gfx.window.request_redraw();
            } else if gfx.created.elapsed() > Duration::from_secs(2) {
                gfx.show();
            } else {
                // (a window not on the screen yet is asked for no frame by the system: its first is drawn from here)
                self.draw(&mut gfx, event_loop);
            }
            self.gfx = Some(gfx);
        }
        event_loop.set_control_flow(winit::event_loop::ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(16)));
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.gfx.is_some() || self.failed.is_some() {
            return;
        }
        match self.open(event_loop) {
            Ok(gfx) => self.gfx = Some(gfx),
            Err(e) => {
                self.failed = Some(e);
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Some(mut gfx) = self.gfx.take() else { return };
        let consumed = gfx.ui.event(&gfx.window, &event);
        match event {
            // (an install or a patch at work is told to stop; a patch step that is writing is waited for, and the
            // window goes when it is in: `launchinstall.rs`)
            WindowEvent::CloseRequested if !self.getting.may_close() => {}
            WindowEvent::CloseRequested => {
                // (off the screen first: the page, taken down, is a white sheet for a moment)
                gfx.window.set_visible(false);
                event_loop.exit();
            }
            // (a window minimized is told a size of nothing on Windows: the surface keeps the size it had)
            WindowEvent::Resized(size) if size.width == 0 || size.height == 0 => {}
            WindowEvent::Resized(size) => {
                gfx.config.width = size.width.max(1);
                gfx.config.height = size.height.max(1);
                gfx.surface.configure(&gfx.gpu.device, &gfx.config);
                #[cfg(any(windows, target_os = "macos"))]
                if let Some((view, _)) = &gfx.page {
                    let _ = view.set_bounds(if gfx.page_up { page_bounds(size) } else { page_away(size) });
                }
                gfx.window.request_redraw();
            }
            WindowEvent::RedrawRequested => self.draw(&mut gfx, event_loop),
            _ => {
                if consumed {
                    gfx.window.request_redraw();
                }
            }
        }
        self.gfx = Some(gfx);
    }
}

/// Opens the launcher; PLAY starts the login for the chosen dimension.
pub fn run(named: Option<&str>) -> Result<(), String> {
    let mut settings = Settings::load();
    // (the game's folder: named on the command line, else the settings', else one of the usual places, which is then
    // kept; with none, the launcher opens on its settings to have one chosen)
    let resolved = resolve_game_dir(named, &settings.game_dir, &usual_game_dirs());
    let game_ok = resolved.as_ref().is_some_and(|(folder, _)| check_game_dir(Path::new(folder)).is_ok());
    let game_owned = resolved.as_ref().map(|(folder, _)| folder.clone()).unwrap_or_default();
    let game = game_owned.as_str();
    if game_ok && (settings.game_dir.is_empty() || resolved.as_ref().is_some_and(|(_, found)| *found)) && settings.game_dir != game {
        settings.game_dir = game.to_string();
        settings.save();
    }
    if game_ok {
        crate::theme::set_game_dir(game);
    }
    crate::font::set_enabled(settings.original_font);
    mao_render::prefer_adapter(&settings.adapter);
    let prefs = Prefs::load();
    // (the folder's version without what follows an underscore, the expansion's mark, as the original's title has it and
    // as the dimension list gives a version)
    let version_id = mao_formats::files::read_to_string(Path::new(game).join("version.id")).map(|t| t.lines().next().unwrap_or("").trim().to_string()).unwrap_or_default();
    let local_version = version_id.split('_').next().unwrap_or("").to_string();
    let episode = dimensions::episode(&version_id);
    let mut launch = Launch {
        game: game.to_string(),
        settings,
        prefs: prefs.clone(),
        gfx: None,
        dimensions: Vec::new(),
        selected: 0,
        status: String::new(),
        list: None,
        local_version,
        episode,
        titled: String::new(),
        dialog: None,
        play: false,
        game_ok,
        restart: false,
        new_pictures: false,
        failed: None,
        started: Instant::now(),
        quit_after: std::env::var("MAO_LAUNCH_QUIT").ok().and_then(|v| v.parse().ok()),
        play_after: std::env::var("MAO_LAUNCH_PLAY").ok().and_then(|v| v.parse().ok()),
        // (the licence until it is accepted; read as the bytes are, one character each)
        eula: if prefs.eula { None } else { std::fs::read(mao_formats::files::find(&Path::new(game).join("anarchy.eula"))).ok().map(|b| b.iter().map(|&c| c as char).collect::<String>().replace('\r', "")) },
        declined: false,
        patching: false,
        patcher: None,
        patch_failed: None,
        getting: crate::launchinstall::Getting::new(),
    };
    // (the list kept from before until the server's comes; with neither, the one dimension the client knows itself, at
    // the game's own version, as it is not known: the original has no such dimension, and an empty version would need
    // a patch)
    launch.set_list(&std::fs::read_to_string(dimensions::cache_path()).unwrap_or_default());
    if launch.dimensions.is_empty() {
        let (connect, port) = mao_net::session::RUBI_KA.split_once(':').unwrap_or((mao_net::session::RUBI_KA, "7505"));
        launch.dimensions = vec![Dimension { name: "Rubi-Ka".into(), connect: connect.into(), port: port.parse().unwrap_or(7505), version: launch.local_version.clone() }];
    }
    if let Some(address) = dimensions::list_address(Path::new(game)) {
        let (tx, rx) = channel();
        launch.list = Some(rx);
        launch.status = "Getting the dimensions...".into();
        let timeout = Duration::from_secs(prefs.dimension_timeout as u64);
        std::thread::spawn(move || {
            let _ = tx.send(dimensions::download(&address, timeout));
        });
    }
    // (no game: a window that says so and offers the two ways on, its folder named in the settings or the game
    // downloaded from Funcom; it is INSTALL's when it was closed)
    if !game_ok {
        launch.status = "Choose the game's folder in the settings, or INSTALL.".into();
        launch.getting.offer(&launch.settings.game_dir);
    }
    // (MAO_LAUNCH_DEMO=patch-failed: the launcher closes at once and tells a patcher that could not be started, for
    // pictures of the box)
    if std::env::var("MAO_LAUNCH_DEMO").as_deref() == Ok("patch-failed") {
        launch.patching = true;
        launch.patch_failed = Some(patch_failed_text("Windows was not given the permission it asked for (the patcher changes the game's files, so it runs as an administrator).","Rubi-Ka", "18.8.63", &launch.local_version, game));
    }
    // (MAO_LAUNCH_SETTINGS=<page 0-3>: the settings open at that page, for pictures)
    if let Some(tab) = std::env::var("MAO_LAUNCH_SETTINGS").ok().and_then(|v| v.parse::<usize>().ok()) {
        let mut dialog = Dialog::new(&launch.settings, &launch.prefs, Screens::default());
        dialog.tab = tab.min(3);
        launch.dialog = Some(dialog);
    }
    let event_loop = EventLoop::new().map_err(|e| format!("The launcher's window could not be opened: {e}"))?;
    event_loop.run_app(&mut launch).map_err(|e| format!("The launcher's window ended with an error: {e}"))?;
    if let Some(e) = launch.failed.take() {
        return Err(e);
    }
    if launch.prefs != prefs {
        launch.prefs.save();
    }
    // (the patcher could not be started: the launcher's window is gone, as after a patch that did start, and the reason
    // is told in a box of the system's, on this, the main thread)
    if let Some(text) = launch.patch_failed.take() {
        launch.gfx = None;
        #[cfg(any(windows, target_os = "macos"))]
        {
            let _ = rfd::MessageDialog::new().set_level(rfd::MessageLevel::Warning).set_title("Modern Anarchy Online: Patch").set_description(text).set_buttons(rfd::MessageButtons::Ok).show();
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        eprintln!("{text}");
        return Ok(());
    }
    if launch.restart {
        launch.gfx = None;
        // (this run is over before the next starts, or the next would take it for one that never ended: `crash.rs`)
        crate::crash::end("launch-window", None);
        let exe = std::env::current_exe().map_err(|e| format!("The launcher could not find its own program to start again: {e}"))?;
        std::process::Command::new(exe).arg("launch").spawn().map_err(|e| format!("The launcher could not be started again: {e}"))?;
        return Ok(());
    }
    if !launch.play {
        return Ok(());
    }
    let Some(dimension) = launch.dimension().cloned() else { return Ok(()) };
    if !dimension.version.is_empty() && !launch.local_version.is_empty() && dimension.version != launch.local_version {
        eprintln!("the game folder is version {}, {} wants {}: the login may be refused", launch.local_version, dimension.name, dimension.version);
    }
    // (this run is over before the login starts, or the login would take it for one that never ended: `crash.rs`)
    crate::crash::end("launcher", None);
    let exe = std::env::current_exe().map_err(|e| format!("The login could not be started: the launcher cannot find its own program ({e})"))?;
    std::process::Command::new(exe).args([game, "play"]).env("MAO_SERVER", dimension.server()).env("MAO_DIMENSION", &dimension.name).spawn().map_err(|e| format!("The login could not be started: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder is the game's when it has the resource database and the version file; the launcher takes the folder
    /// named, else the one kept, else the first usual place that has the game.
    #[test]
    fn the_game_folder_is_checked_and_resolved() {
        let base = std::env::temp_dir().join(format!("mao-gamedir-{}", std::process::id()));
        let (good, empty) = (base.join("good"), base.join("empty"));
        std::fs::create_dir_all(good.join("cd_image/data/db")).unwrap();
        std::fs::create_dir_all(&empty).unwrap();
        std::fs::write(good.join("cd_image/data/db/ResourceDatabase.dat"), b"x").unwrap();
        assert!(check_game_dir(&good).unwrap_err().contains("version.id"));
        std::fs::write(good.join("version.id"), "18.8.62_EP1\r\n").unwrap();
        assert_eq!(check_game_dir(&good).as_deref(), Ok("18.8.62_EP1"));
        assert!(check_game_dir(&empty).unwrap_err().contains("ResourceDatabase"));
        assert!(check_game_dir(&base.join("missing")).is_err());
        assert!(check_game_dir(Path::new("")).is_err());
        let (good_text, empty_text) = (good.display().to_string(), empty.display().to_string());
        // (named: taken as it is; kept and good: kept; kept and bad: the usual places; nothing anywhere: none)
        assert_eq!(resolve_game_dir(Some("anything"), &good_text, &[]), Some(("anything".to_string(), false)));
        assert_eq!(resolve_game_dir(None, &good_text, std::slice::from_ref(&empty)), Some((good_text.clone(), false)));
        assert_eq!(resolve_game_dir(None, &empty_text, &[empty.clone(), good.clone()]), Some((good_text.clone(), true)));
        assert_eq!(resolve_game_dir(None, "", std::slice::from_ref(&empty)), None);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// A preset sets its values and is known again by them; a scale has its step's name.
    #[test]
    fn the_presets_set_and_know_their_values() {
        let mut settings = Settings::default();
        for preset in Preset::ALL {
            preset.apply(&mut settings);
            assert_eq!(Preset::ALL.into_iter().filter(|p| p.matches(&settings)).collect::<Vec<_>>(), vec![preset]);
        }
        Preset::Low.apply(&mut settings);
        assert_eq!((settings.antialiasing, settings.shadows), (mao_render::Antialiasing::Off, mao_render::Shadows::Off));
        // (Low leaves the costly looks original, Medium the ambient occlusion and the mist only; the cheap ones as they were)
        settings.modern_wind = false;
        assert!(!settings.modern_ao && !settings.modern_fog && !settings.modern_bloom && !settings.modern_storms && !settings.modern_water);
        Preset::Medium.apply(&mut settings);
        assert!(!settings.modern_ao && !settings.modern_fog && settings.modern_bloom && settings.modern_storms && settings.modern_water && settings.modern_lighting && settings.modern_effect_lights);
        assert!(!settings.modern_wind && settings.modern_footprints);
        Preset::Ultra.apply(&mut settings);
        assert!(settings.modern_ao && settings.modern_fog);
        // (a look turned by hand: no preset is the settings' any more)
        settings.modern_fog = false;
        assert!(Preset::ALL.into_iter().all(|p| !p.matches(&settings)));
        Preset::Low.apply(&mut settings);
        settings.view_distance = 1234.0;
        assert!(Preset::ALL.into_iter().all(|p| !p.matches(&settings)));
        assert_eq!(scale_name(0.77), "Ultra quality (77%)");
        assert_eq!(scale_name(1.0), "Native (100%)");
        assert_eq!(scale_name(0.9), "90%");
        // (the names the launcher's page and the game's options window share for a monitor and a frame limit)
        let monitors = vec!["1: Left (2560x1440)".to_string()];
        assert_eq!(monitor_choice(0, &monitors), "The one the window is on");
        assert_eq!(monitor_choice(1, &monitors), "1: Left (2560x1440)");
        assert_eq!(monitor_choice(3, &monitors), "Monitor 3");
        assert_eq!(monitor_choice(crate::span::CHOICE, &monitors), "All in a row: the height they share");
        assert_eq!(monitor_choice(crate::span::CHOICE_FILL, &monitors), "All in a row: every monitor filled");
        // (beside the list while a span is chosen: what it takes, or why full screen takes none)
        let notes = ("3 monitors, 9600x1080".to_string(), "3 monitors, 9600x1600".to_string());
        let line = |mode, monitor| crate::ui::span_line(mode, monitor, &notes);
        assert_eq!(line(WindowMode::Borderless, crate::span::CHOICE).as_deref(), Some("3 monitors, 9600x1080"));
        assert_eq!(line(WindowMode::Borderless, crate::span::CHOICE_FILL).as_deref(), Some("3 monitors, 9600x1600"));
        assert_eq!(line(WindowMode::Fullscreen, crate::span::CHOICE_FILL).as_deref(), Some("full screen covers one monitor"));
        assert_eq!(line(WindowMode::Windowed, crate::span::CHOICE), None);
        assert_eq!(line(WindowMode::Borderless, 1), None);
        assert_eq!(crate::ui::span_line(WindowMode::Borderless, crate::span::CHOICE, &(String::new(), String::new())), None);
        assert_eq!((limit_name(0, "None"), limit_name(144, "None")), ("None".to_string(), "144 a second".to_string()));
    }

    #[test]
    fn the_two_boxes_are_the_three_window_modes() {
        for mode in [WindowMode::Windowed, WindowMode::Borderless, WindowMode::Fullscreen] {
            let (window, borderless) = mode_boxes(mode);
            assert_eq!(boxes_mode(window, borderless), mode);
        }
        // (borderless means nothing without the window box)
        assert_eq!(boxes_mode(false, true), WindowMode::Fullscreen);
    }

    #[test]
    fn the_predefined_sizes_are_the_monitors_and_the_one_set() {
        let sizes = predefined([(1920, 1080), (5120, 1440), (1920, 1080), (320, 200), (2560, 1440)].into_iter(), (1280, 800));
        assert_eq!(sizes, vec![(5120, 1440), (2560, 1440), (1920, 1080), (1280, 800)]);
    }

    /// The patcher goes through the shell's `start` (which asks Windows for the administrator's rights its manifest
    /// wants); nothing the shell would read goes into the line.
    #[test]
    fn the_patcher_is_started_through_the_shell() {
        assert_eq!(
            patcher_shell_line("C:/Funcom/Anarchy Online", "C:/Funcom/Anarchy Online/AnarchyPatcher.exe", "18.8.63_EP1").as_deref(),
            Some(r#"/d /c start "" /D "C:\Funcom\Anarchy Online" "C:\Funcom\Anarchy Online\AnarchyPatcher.exe" 18.8.63_EP1"#)
        );
        // (an empty version, as a dimension without one: the expansion mark alone, or nothing)
        assert_eq!(patcher_shell_line(r"D:\AO", r"D:\AO\AnarchyPatcher.exe", "").as_deref(), Some(r#"/d /c start "" /D "D:\AO" "D:\AO\AnarchyPatcher.exe""#));
        // (what the shell would read: a version from the dimension list with more than a version's characters, a % or
        // a quote in a folder's name)
        assert_eq!(patcher_shell_line(r"D:\AO", r"D:\AO\AnarchyPatcher.exe", "18.8 & calc"), None);
        assert_eq!(patcher_shell_line(r"D:\AO", r"D:\AO\AnarchyPatcher.exe", "18.8|x"), None);
        assert_eq!(patcher_shell_line(r"D:\100%AO", r"D:\100%AO\AnarchyPatcher.exe", "18.8.63"), None);
        assert_eq!(patcher_shell_line("", r"D:\AO\AnarchyPatcher.exe", "18.8.63"), None);
        // (a folder without the patcher is told, not started)
        let base = std::env::temp_dir().join(format!("mao-nopatcher-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        assert!(start_patcher(&base, "18.8.63_EP1").unwrap_err().contains("no AnarchyPatcher.exe"));
        let _ = std::fs::remove_dir_all(&base);
        let text = patch_failed_text("Windows did not start it.", "Rubi-Ka", "18.8.63", "18.8.62", r"C:\AO");
        assert!(text.contains("Windows did not start it.") && text.contains("Rubi-Ka runs version 18.8.63") && text.contains(r"Anarchy.exe in C:\AO"));
    }

    /// The launcher's windows are opaque and their text light: the original theme's green-grey text is lightened.
    #[test]
    fn the_launcher_windows_are_easy_to_read() {
        let mut v = egui::Visuals::dark();
        v.window_fill = egui::Color32::from_rgba_unmultiplied(18, 30, 30, 215);
        v.override_text_color = Some(egui::Color32::from_rgb(0x99, 0xcc, 0xaa));
        readable(&mut v);
        assert_eq!(v.window_fill.a(), 255);
        assert_eq!(v.override_text_color, Some(egui::Color32::from_rgb(209, 232, 217)));
        assert_eq!(v.disabled_alpha(), DISABLED_ALPHA);
        // (white stays white, black comes most of the way up)
        assert_eq!(lighter(egui::Color32::WHITE), egui::Color32::WHITE);
        assert_eq!(lighter(egui::Color32::BLACK), egui::Color32::from_gray(140));
    }

    #[test]
    fn the_title_names_both_versions() {
        assert_eq!(title("18.8.62", "18.8.62"), "Modern Anarchy Online - Local Version: 18.8.62 - Remote version: 18.8.62");
        assert_eq!(title("18.8.62", ""), "Modern Anarchy Online - Local Version: 18.8.62 - Remote version: unknown");
    }
}
