//! Where the player left the windows: each movable window's position is saved in `layout.ini` (one line per window, `name
//! x y`) and used as the window's starting place the next time. Like every file here it is the character's own, in
//! `chars/<character id>/` beside `mao.ini` (`charprefs.rs`), as the original keeps each window's `*Config` in the
//! character's `Prefs.xml`; before the character is known, the shared one beside `mao.ini`. `MAO_NO_LAYOUT=1` ignores it; the offline previews
//! (`MAO_UI_PREVIEW`) ignore it too so their pictures do not depend on the player's layout.
//!
//! A window the player can size keeps its size too, in `sizes.ini` beside it (`name width height`, the whole window's):
//! the original's `WindowFrame` is a rectangle, place and size together. It is the window's starting size the next time,
//! over the original client's own frame and the window's own default. The size kept is the room the window gives its
//! content plus its frame (`chrome::window` notes it, [`note_size`]), not the rectangle it was drawn in: a window whose
//! content stops short of its room, or overshoots it for a frame, would otherwise shrink or grow a little at every
//! start.
//!
//! Every window shown through `chrome::window` is kept (as the original keeps each window's place in its `*Config` value,
//! `Window::SaveWndConfig`), except the fixed dialogs ([`FIXED`]); the HUD areas are listed in [`NAMES`]. The tabs the
//! original keeps in a window's config are in `tabs.ini` beside it (`name tab`, by the config's name): the perk window's
//! `PerkWindowConfig` `SelectedTab` (FUN_10064a67), the wear and inspect windows' `WearViewConfig` / `InspectViewConfig`
//! `selected_tab` (FUN_100e1ce0). The research window keeps only its place (`ResearchConfig`, FUN_100f5461).
//!
//! A place is kept so that it fits any screen ([`Spot`]: the players' wish of 2026-12-02, to carry their layout from
//! one computer to another): its x as a distance from the left edge, the middle or the right edge, whichever the
//! window's middle was nearest (in thirds of the screen), and its y from the top, the middle or the bottom alike
//! (`Skills 12 -340 LB`: 12 from the left, 340 above the bottom). A window by the right edge stays by it on a
//! narrower screen, a bar at the bottom stays at the bottom; when the game's window changes its size the windows
//! go with its edges at once. A place of a file written before (`name x y`) is the screen's points as they were,
//! and is kept so from the next time the window moves. (The original keeps its frames in its display's pixels; its
//! frames are scaled to this window, `aoprefs.rs`.) The shortcut bars, the smart hotbars and the corner map keep
//! their places the same way (`shortcutbars.ini`, `hotbar.ini`, `automap.ini`).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The HUD areas whose positions are kept (the ids their `egui::Area` uses); the windows are added as they are shown ([`track`]).
pub const NAMES: &[&str] = &["vitals", "compass", "CCHealthBarConfig", "CCNanoBarConfig", "CCXPBarConfig", "CCAlienXPBarConfig", crate::ui::TIMER_BARS];

/// The windows whose place is not kept: the dialogs held in the middle of the screen (`DialogBox_c`, which has no config) and
/// the windows anchored where they are (the login screens', the client's options and Whom-Pah list).
pub const FIXED: &[&str] = &["Login", "LoginBrowser", "Progress", "NewCharacter", "Delete Character", "Options", "Whom-Pah"];

/// Whether a window's place is kept (not the fixed ones', nor the message boxes').
pub fn kept(name: &str) -> bool {
    !FIXED.contains(&name) && !crate::chrome::DIALOGS.contains(&name)
}

/// Which side of the screen a place is measured from, across or down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    /// The left or the top.
    Start,
    Middle,
    /// The right or the bottom.
    End,
}

impl Edge {
    /// The edge nearest a window's middle at `centre` on a side `length` long: in its first third the start, in its
    /// last the end, else the middle.
    fn nearest(centre: f32, length: f32) -> Edge {
        if centre < length / 3.0 {
            Edge::Start
        } else if centre > length * 2.0 / 3.0 {
            Edge::End
        } else {
            Edge::Middle
        }
    }

    fn origin(self, start: f32, length: f32) -> f32 {
        match self {
            Edge::Start => start,
            Edge::Middle => start + length / 2.0,
            Edge::End => start + length,
        }
    }
}

/// A place on the screen kept so that it fits another screen: a distance from the edges (or the middle) the window
/// was nearest, across and down. Without the edges: a place kept before, the screen's points as they were.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub at: [f32; 2],
    pub edges: Option<[Edge; 2]>,
}

impl Spot {
    /// A place in the screen's points as they are (the files' places from before: `name x y`).
    pub fn absolute(at: [f32; 2]) -> Spot {
        Spot { at, edges: None }
    }

    /// The `point` of a window (its top left, or for a bar the middle of its foot) that covers `rect` on `screen`,
    /// measured from the edges nearest the window's middle.
    pub fn on(point: egui::Pos2, rect: egui::Rect, screen: egui::Rect) -> Spot {
        let edges = [Edge::nearest(rect.center().x - screen.left(), screen.width()), Edge::nearest(rect.center().y - screen.top(), screen.height())];
        Spot { at: [point.x - edges[0].origin(screen.left(), screen.width()), point.y - edges[1].origin(screen.top(), screen.height())], edges: Some(edges) }
    }

    /// The place on `screen`.
    pub fn pos(&self, screen: egui::Rect) -> egui::Pos2 {
        match self.edges {
            None => egui::pos2(self.at[0], self.at[1]),
            Some([x, y]) => egui::pos2(self.at[0] + x.origin(screen.left(), screen.width()), self.at[1] + y.origin(screen.top(), screen.height())),
        }
    }

    /// `x y` and the edges (`LT`, `RB`, `CC` ...), as the files keep it.
    pub fn text(&self) -> String {
        let (x, y) = (self.at[0].round(), self.at[1].round());
        match self.edges {
            None => format!("{x} {y}"),
            Some([a, b]) => format!("{x} {y} {}{}", ["L", "C", "R"][a as usize], ["T", "C", "B"][b as usize]),
        }
    }

    /// The edges' word (`RB`), if it is one.
    fn edges_of(word: &str) -> Option<[Edge; 2]> {
        let mut letters = word.chars();
        let x = match letters.next()? {
            'L' => Edge::Start,
            'C' => Edge::Middle,
            'R' => Edge::End,
            _ => return None,
        };
        let y = match letters.next()? {
            'T' => Edge::Start,
            'C' => Edge::Middle,
            'B' => Edge::End,
            _ => return None,
        };
        letters.next().is_none().then_some([x, y])
    }

    /// A place from the end of a line's words (`x y` or `x y RB`), taking them off.
    pub fn take(words: &mut Vec<&str>) -> Option<Spot> {
        let edges = words.last().and_then(|w| Spot::edges_of(w));
        let keep = words.len();
        if edges.is_some() {
            words.pop();
        }
        let parsed = (|| {
            let y: f32 = words.pop()?.parse().ok()?;
            let x: f32 = words.pop()?.parse().ok()?;
            (x.is_finite() && y.is_finite()).then_some([x, y])
        })();
        match parsed {
            Some(at) => Some(Spot { at, edges }),
            None => {
                words.truncate(keep.min(words.len()));
                None
            }
        }
    }
}

/// The lines of a layout file: `name x y [edges]` (the name may hold spaces).
pub fn parse_spots(text: &str) -> BTreeMap<String, Spot> {
    text.lines()
        .filter_map(|line| {
            let mut words: Vec<&str> = line.split_whitespace().collect();
            let spot = Spot::take(&mut words)?;
            (!words.is_empty()).then(|| (words.join(" "), spot))
        })
        .collect()
}

pub fn render_spots(spots: &BTreeMap<String, Spot>) -> String {
    spots.iter().map(|(name, s)| format!("{name} {}\n", s.text())).collect()
}

struct Layout {
    spots: BTreeMap<String, Spot>,
    /// `sizes.ini`: the sizes of the windows the player can size, and which of the windows shown are such.
    sizes: BTreeMap<String, [f32; 2]>,
    sizable: BTreeSet<String>,
    sizes_dirty: bool,
    /// The original client's own layout for the character (`aoprefs.rs`), looked up once the character is known; the
    /// screen's size in points, noted each frame, to scale it.
    original: Option<Option<crate::aoprefs::Original>>,
    character: Option<u32>,
    screen: [f32; 2],
    /// The windows whose place was noted before the character was known (the loading screens' frames): their place is
    /// dropped once it is, and the window is moved to the original's frame (`relocate`).
    auto: BTreeSet<String>,
    relocate: BTreeSet<String>,
    /// The windows that asked for a place while the screen's size was not yet known (egui's first frames report a
    /// 10000-point screen): moved to the original's frame once it is.
    pending: BTreeSet<String>,
    /// The windows with a place kept by the screen's edges that asked for it before the screen's size was known: moved
    /// to it once it is.
    waiting: BTreeSet<String>,
    /// The windows shown since the client started (their places are noted each frame).
    shown: BTreeSet<String>,
    loaded: bool,
    dirty: bool,
    written: Option<Instant>,
    /// `tabs.ini`, once read.
    tabs: Option<BTreeMap<String, usize>>,
    /// `lists.ini`, once read, and whether it changed since it was written.
    lists: Option<BTreeMap<String, ListConfig>>,
    lists_dirty: bool,
}

static LAYOUT: Mutex<Layout> = Mutex::new(Layout { spots: BTreeMap::new(), sizes: BTreeMap::new(), sizable: BTreeSet::new(), sizes_dirty: false, original: None, character: None, screen: [0.0; 2], auto: BTreeSet::new(), relocate: BTreeSet::new(), pending: BTreeSet::new(), waiting: BTreeSet::new(), shown: BTreeSet::new(), loaded: false, dirty: false, written: None, tabs: None, lists: None, lists_dirty: false });

fn path() -> std::path::PathBuf {
    crate::charprefs::file("layout.ini")
}

/// (the tests never read or write the player's files)
fn disabled() -> bool {
    cfg!(test) || std::env::var_os("MAO_NO_LAYOUT").is_some() || std::env::var_os("MAO_UI_PREVIEW").is_some()
}

/// The lines of a layout file: `name x y` (the name may hold spaces; the last two words are the position).
pub fn parse(text: &str) -> BTreeMap<String, [f32; 2]> {
    text.lines()
        .filter_map(|line| {
            let mut words: Vec<&str> = line.split_whitespace().collect();
            let y = words.pop()?.parse().ok()?;
            let x = words.pop()?.parse().ok()?;
            (!words.is_empty()).then(|| (words.join(" "), [x, y]))
        })
        .collect()
}

pub fn render(spots: &BTreeMap<String, [f32; 2]>) -> String {
    spots.iter().map(|(name, p)| format!("{name} {} {}\n", p[0].round(), p[1].round())).collect()
}

/// The mark in the kept places that the control center's bars are the upright ones (see `load`).
const UPRIGHT_BARS: &str = "upright-bars";

/// Where a window starts: its saved place, else `default`.
pub fn pos(name: &str, default: egui::Pos2) -> egui::Pos2 {
    saved(name).unwrap_or(default)
}

/// A window's saved place, else where the original client's layout for this character puts it (`aoprefs.rs`, scaled to
/// the screen), else none.
pub fn saved(name: &str) -> Option<egui::Pos2> {
    if disabled() {
        return None;
    }
    let mut layout = LAYOUT.lock().unwrap_or_else(|e| e.into_inner());
    load(&mut layout);
    if let Some(spot) = layout.spots.get(name).copied() {
        if spot.edges.is_some() && !screen_known(&layout) {
            if !name.is_empty() {
                layout.waiting.insert(name.to_string());
            }
            return None;
        }
        return Some(on_screen(spot.pos(screen_rect(&layout)), &layout));
    }
    if !name.is_empty() && !screen_known(&layout) {
        layout.pending.insert(name.to_string());
        return None;
    }
    original_frame(&mut layout, name).map(|f| egui::pos2(f[0], f[1]))
}

/// The place this client kept for a window (`layout.ini`), not the original's.
pub fn spot(name: &str) -> Option<egui::Pos2> {
    if disabled() {
        return None;
    }
    let mut layout = LAYOUT.lock().unwrap_or_else(|e| e.into_inner());
    load(&mut layout);
    let spot = layout.spots.get(name).copied()?;
    (spot.edges.is_none() || screen_known(&layout)).then(|| on_screen(spot.pos(screen_rect(&layout)), &layout))
}

/// The screen as the places are measured on it (its size in points, from the top left).
fn screen_rect(layout: &Layout) -> egui::Rect {
    egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(layout.screen[0], layout.screen[1]))
}

/// A window's top left kept where some of the window shows (a place from a larger screen).
fn on_screen(at: egui::Pos2, layout: &Layout) -> egui::Pos2 {
    if !screen_known(layout) {
        return at;
    }
    let [w, h] = layout.screen;
    egui::pos2(at.x.clamp(0.0, (w - 60.0).max(0.0)), at.y.clamp(0.0, (h - 30.0).max(0.0)))
}

/// Reads the files, once.
fn load(layout: &mut Layout) {
    if !layout.loaded {
        layout.loaded = true;
        layout.spots = std::fs::read_to_string(path()).map(|t| parse_spots(&t)).unwrap_or_default();
        // (the four bars of the control center were lying bars under the screen's top until 2026-11-11 and are the
        // original's upright ones since: a place kept for the old ones is dropped once, so that they stand in the wings)
        if !layout.spots.contains_key(UPRIGHT_BARS) {
            for name in ["CCHealthBarConfig", "CCNanoBarConfig", "CCXPBarConfig", "CCAlienXPBarConfig"] {
                layout.spots.remove(name);
            }
            layout.spots.insert(UPRIGHT_BARS.to_string(), Spot::absolute([1.0, 0.0]));
        }
        layout.sizes = std::fs::read_to_string(path().with_file_name("sizes.ini")).map(|t| parse(&t)).unwrap_or_default();
    }
}

/// The size the player left a window at (`sizes.ini`: the whole window's, frame and title included), for a window that
/// can be sized; its size is noted from now on.
pub fn saved_size(name: &str) -> Option<egui::Vec2> {
    if disabled() || !kept(name) {
        return None;
    }
    let mut layout = LAYOUT.lock().unwrap_or_else(|e| e.into_inner());
    load(&mut layout);
    if !layout.sizable.contains(name) {
        layout.sizable.insert(name.to_string());
    }
    layout.sizes.get(name).filter(|s| sensible(**s)).map(|s| egui::vec2(s[0], s[1]))
}

/// A sizable window's size this frame (its room and frame), from `chrome::window`.
pub fn note_size(name: &str, size: egui::Vec2) {
    if disabled() {
        return;
    }
    let size = [size.x, size.y];
    let mut layout = LAYOUT.lock().unwrap_or_else(|e| e.into_inner());
    if layout.sizable.contains(name) && sensible(size) && screen_known(&layout) && layout.sizes.get(name).is_none_or(|old| (old[0] - size[0]).abs() > 1.0 || (old[1] - size[1]).abs() > 1.0) {
        if std::env::var_os("MAO_TRACE_LAYOUT").is_some() {
            eprintln!("size of {name:?}: {size:?} (was {:?})", layout.sizes.get(name));
        }
        layout.sizes.insert(name.to_string(), size);
        layout.sizes_dirty = true;
    }
}

/// A size worth keeping: a window's, not a frame of laying out (nothing, or the whole of a placeholder screen).
fn sensible(size: [f32; 2]) -> bool {
    size.iter().all(|v| v.is_finite() && *v >= 40.0 && *v < 8000.0)
}

/// Whether the screen's size is a real one (egui's first frames, before the window is sized, report squares of 5000 or
/// 10000 points).
fn screen_known(layout: &Layout) -> bool {
    let [w, h] = layout.screen;
    w >= 200.0 && h >= 100.0 && w < 8000.0 && h < 8000.0 && !(w == h && w >= 4000.0)
}

/// The screen's size in points, once it is a real one.
pub fn screen() -> Option<[f32; 2]> {
    let layout = LAYOUT.lock().unwrap_or_else(|e| e.into_inner());
    screen_known(&layout).then_some(layout.screen)
}

/// The original's frame for a window, scaled: left, top, width, height.
fn original_frame(layout: &mut Layout, name: &str) -> Option<[f32; 4]> {
    let character = layout.character?;
    if layout.original.is_none() {
        layout.original = Some(crate::aoprefs::load(character));
        if std::env::var_os("MAO_TRACE_LAYOUT").is_some() {
            eprintln!("original layout for {character}: {:?}", layout.original.as_ref().unwrap().as_ref().map(|o| (o.display, o.frames.len(), crate::aoprefs::prefs_dirs(character))));
        }
    }
    let screen = layout.screen;
    let frame = layout.original.as_ref()?.as_ref()?.frame(name, screen);
    if std::env::var_os("MAO_TRACE_LAYOUT").is_some() {
        eprintln!("original frame for {name:?} on {screen:?}: {frame:?}");
    }
    frame
}

/// The size the original's layout gives a window, when it has one and the player has not placed the window here yet.
pub fn original_size(name: &str) -> Option<egui::Vec2> {
    if disabled() {
        return None;
    }
    let mut layout = LAYOUT.lock().unwrap_or_else(|e| e.into_inner());
    if layout.spots.contains_key(name) || !screen_known(&layout) {
        return None;
    }
    original_frame(&mut layout, name).map(|f| egui::vec2(f[2], f[3]))
}

/// The character playing, once known.
pub fn character() -> Option<u32> {
    LAYOUT.lock().unwrap_or_else(|e| e.into_inner()).character
}

/// The character playing (the original's per-character preferences are looked up by its id). Its own files are read
/// from now on (`charprefs.rs`: `chars/<id>/` beside `mao.ini`, started from the shared ones on its first start); what
/// was read or noted before it was known is dropped, and the windows shown so far go to the character's places.
pub fn set_character(id: u32) {
    crate::charprefs::set_character(id);
    let mut layout = LAYOUT.lock().unwrap_or_else(|e| e.into_inner());
    if layout.character != Some(id) {
        layout.character = Some(id);
        layout.original = None;
        if layout.loaded {
            layout.loaded = false;
            layout.spots.clear();
            layout.sizes.clear();
            (layout.dirty, layout.sizes_dirty) = (false, false);
            let shown: Vec<String> = layout.shown.iter().cloned().collect();
            layout.relocate.extend(shown);
        }
        (layout.tabs, layout.lists, layout.lists_dirty) = (None, None, false);
        // (places noted while no character was known are not the player's: the windows go to the original's frames)
        let auto = std::mem::take(&mut layout.auto);
        for name in auto {
            layout.spots.remove(&name);
            layout.relocate.insert(name);
        }
    }
}

/// A window put at a place now (a chat tab dropped where it opens its own window): kept, and moved there when next shown.
pub fn place(name: &str, at: egui::Pos2) {
    if disabled() {
        return;
    }
    let mut layout = LAYOUT.lock().unwrap_or_else(|e| e.into_inner());
    load(&mut layout);
    let spot = if screen_known(&layout) { Spot::on(at, egui::Rect::from_min_size(at, egui::vec2(1.0, 1.0)), screen_rect(&layout)) } else { Spot::absolute([at.x, at.y]) };
    layout.spots.insert(name.to_string(), spot);
    layout.relocate.insert(name.to_string());
}

/// Whether a window is to be moved to its starting place now (once, after `set_character` dropped a place noted too early).
pub fn relocate(name: &str) -> bool {
    LAYOUT.lock().unwrap_or_else(|e| e.into_inner()).relocate.remove(name)
}

/// A window shown (by `chrome::window`): its place is noted from now on, unless it is one of the [`FIXED`] ones.
pub fn track(name: &str) {
    if disabled() || !kept(name) {
        return;
    }
    let mut layout = LAYOUT.lock().unwrap_or_else(|e| e.into_inner());
    if !layout.shown.contains(name) {
        layout.shown.insert(name.to_string());
    }
}

/// The lines of `tabs.ini`: `name tab` (the config's name, then the tab's number).
pub fn parse_tabs(text: &str) -> BTreeMap<String, usize> {
    text.lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let name = words.next()?;
            let tab = words.next()?.parse().ok()?;
            words.next().is_none().then(|| (name.to_string(), tab))
        })
        .collect()
}

pub fn render_tabs(tabs: &BTreeMap<String, usize>) -> String {
    tabs.iter().map(|(name, tab)| format!("{name} {tab}\n")).collect()
}

fn with_tabs<R>(f: impl FnOnce(&mut BTreeMap<String, usize>) -> R) -> R {
    let mut layout = LAYOUT.lock().unwrap_or_else(|e| e.into_inner());
    let tabs = layout.tabs.get_or_insert_with(|| std::fs::read_to_string(path().with_file_name("tabs.ini")).map(|t| parse_tabs(&t)).unwrap_or_default());
    f(tabs)
}

/// The tab a window's config kept (`PerkWindowConfig`, `WearViewConfig`, `InspectViewConfig`).
pub fn tab(config: &str) -> Option<usize> {
    if disabled() {
        return None;
    }
    with_tabs(|tabs| tabs.get(config).copied())
}

/// Keeps a window's selected tab (written when it changes; the original writes the config when the window goes).
pub fn set_tab(config: &str, tab: usize) {
    if disabled() {
        return;
    }
    with_tabs(|tabs| {
        if tabs.get(config) != Some(&tab) {
            tabs.insert(config.to_string(), tab);
            let _ = write_whole(path().with_file_name("tabs.ini"), render_tabs(tabs));
        }
    });
}

/// What a list view keeps between sessions: its sort (column and order) and its columns' widths, in the columns'
/// order. The original keeps them in each window's config as `listview_config` (GUI.dll `MultiListView_c::StoreColumnInfo`
/// 0x10133655: `col_id`, `col_flags`, `col_width`; `ItemListViewBase_c`'s FUN_100411b8 adds `list_sort_column` and
/// `list_sort_order`), written when the window goes and read when it is made (`LoadColumnInfo` 0x10136a6d,
/// FUN_10041352). Here: a line of `lists.ini` beside `layout.ini`, the character's own like `tabs.ini`, written
/// with the windows' places soon after a change. Not kept: the hidden flag and the columns' order as something the
/// player can change (this client's headers have neither the menu nor the dragging), the grid's own sort and the
/// list mode (kept in `tabs.ini` where a window has them).
#[derive(Clone, Debug, PartialEq)]
pub struct ListConfig {
    pub sort: (i32, i32),
    pub columns: Vec<(i32, f32)>,
}

/// The lines of `lists.ini`: `name sort-column sort-order id:width id:width ...`. A width that is no number, or
/// not between 5 and 2000, drops its column (the list keeps the width it was built with).
pub fn parse_lists(text: &str) -> BTreeMap<String, ListConfig> {
    text.lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let name = words.next()?;
            let sort = (words.next()?.parse().ok()?, words.next()?.parse().ok()?);
            let columns = words
                .filter_map(|w| {
                    let mut parts = w.split(':');
                    let id = parts.next()?.parse().ok()?;
                    let width: f32 = parts.next()?.parse().ok()?;
                    (width.is_finite() && (5.0..=2000.0).contains(&width)).then_some((id, width))
                })
                .collect();
            Some((name.to_string(), ListConfig { sort, columns }))
        })
        .collect()
}

pub fn render_lists(lists: &BTreeMap<String, ListConfig>) -> String {
    lists.iter().map(|(name, l)| format!("{name} {} {}{}\n", l.sort.0, l.sort.1, l.columns.iter().map(|(id, w)| format!(" {id}:{w}")).collect::<String>())).collect()
}

fn lists_of(layout: &mut Layout) -> &mut BTreeMap<String, ListConfig> {
    layout.lists.get_or_insert_with(|| std::fs::read_to_string(path().with_file_name("lists.ini")).map(|t| parse_lists(&t)).unwrap_or_default())
}

/// What a list kept (by its window's config name: `NCUWindowConfig`, `MissionViewConfig` ...).
pub fn list(config: &str) -> Option<ListConfig> {
    if disabled() {
        return None;
    }
    lists_of(&mut LAYOUT.lock().unwrap_or_else(|e| e.into_inner())).get(config).cloned()
}

/// Keeps a list's widths and sort; the file is written with the windows' places ([`remember`], [`flush`]), not at
/// once: a width being dragged changes every frame.
pub fn set_list(config: &str, list: &ListConfig) {
    if disabled() {
        return;
    }
    let mut layout = LAYOUT.lock().unwrap_or_else(|e| e.into_inner());
    if lists_of(&mut layout).get(config) != Some(list) {
        lists_of(&mut layout).insert(config.to_string(), list.clone());
        layout.lists_dirty = true;
    }
}

/// Notes where the windows are now (call once a frame); the file is written when something moved, at most every two seconds.
pub fn remember(ctx: &egui::Context) {
    if disabled() {
        return;
    }
    // (the saved places first, so the file written keeps the windows not shown this time)
    let _ = saved("");
    let mut layout = LAYOUT.lock().unwrap_or_else(|e| e.into_inner());
    let size = ctx.content_rect().size();
    let before = screen_known(&layout).then_some(layout.screen);
    layout.screen = [size.x, size.y];
    if !screen_known(&layout) {
        return;
    }
    // (the windows placed before the screen had its size are moved to their starting places now, and those with a
    // place kept by the edges to it)
    let pending = std::mem::take(&mut layout.pending);
    for name in pending {
        layout.spots.remove(&name);
        layout.relocate.insert(name);
    }
    let waiting = std::mem::take(&mut layout.waiting);
    layout.relocate.extend(waiting);
    let names: Vec<String> = NAMES.iter().map(|n| n.to_string()).chain(layout.shown.iter().cloned()).collect();
    // (the game's window took another size, or the interface another scale: the windows go with the edges they are
    // kept by, before what the screen did to them is noted)
    if before.is_some_and(|b| (b[0] - size.x).abs() > 1.0 || (b[1] - size.y).abs() > 1.0) {
        let moving: Vec<String> = names.iter().filter(|n| layout.spots.get(*n).is_some_and(|s| s.edges.is_some())).cloned().collect();
        layout.relocate.extend(moving);
    }
    let screen = screen_rect(&layout);
    for name in names {
        // (a window about to be moved to its starting place is noted once it is there)
        if layout.relocate.contains(&name) {
            continue;
        }
        if let Some(rect) = ctx.memory(|m| m.area_rect(egui::Id::unique(name.as_str()))) {
            let old = layout.spots.get(&name).map(|s| s.pos(screen));
            if old.is_none_or(|old| (old.x - rect.min.x).abs() > 1.0 || (old.y - rect.min.y).abs() > 1.0) {
                if layout.character.is_none() && !layout.spots.contains_key(&name) {
                    layout.auto.insert(name.clone());
                }
                layout.spots.insert(name, Spot::on(rect.min, rect, screen));
                layout.dirty = true;
            }
        }
    }
    if (layout.dirty || layout.sizes_dirty || layout.lists_dirty) && layout.written.is_none_or(|t| t.elapsed() > Duration::from_secs(2)) {
        layout.written = Some(Instant::now());
        write(&mut layout);
    }
}

/// Writes the files that changed.
fn write(layout: &mut Layout) {
    if layout.dirty {
        layout.dirty = false;
        let _ = write_whole(path(), render_spots(&layout.spots));
    }
    if layout.sizes_dirty {
        layout.sizes_dirty = false;
        let _ = write_whole(path().with_file_name("sizes.ini"), render(&layout.sizes));
    }
    if layout.lists_dirty {
        layout.lists_dirty = false;
        if let Some(lists) = &layout.lists {
            let _ = write_whole(path().with_file_name("lists.ini"), render_lists(lists));
        }
    }
}

/// Writes a whole file so that a crash or a cut power in the middle leaves the old one: the text goes to `<name>.tmp`
/// beside it, which then takes the file's place (a rename replaces it at once). This client's own: the original wrote its
/// `Prefs.xml` in place, and players lost their layout to a crash ("UI layout lost on a crash or Alt+F4": copy the
/// prefs by hand). The layout's files are written while one plays, every few seconds of moving windows, so one cut
/// short would have lost every place.
pub fn write_whole(path: impl AsRef<std::path::Path>, contents: impl AsRef<[u8]>) -> std::io::Result<()> {
    let path = path.as_ref();
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".tmp");
    let temporary = std::path::PathBuf::from(temporary);
    std::fs::write(&temporary, contents)?;
    std::fs::rename(&temporary, path).inspect_err(|_| drop(std::fs::remove_file(&temporary)))
}

/// Writes the windows' places now if any moved since the last write (the game closing: a logout, `/quit`, the window shut).
pub fn flush() {
    if disabled() {
        return;
    }
    let mut layout = LAYOUT.lock().unwrap_or_else(|e| e.into_inner());
    if layout.dirty || layout.sizes_dirty || layout.lists_dirty {
        layout.written = Some(Instant::now());
        write(&mut layout);
    }
}

/// The windows that were open when the client last ran (`open.ini` beside `layout.ini`, one name per line); none when
/// there is no file yet (the first start).
pub fn load_open() -> Option<Vec<String>> {
    if disabled() {
        return Some(Vec::new());
    }
    std::fs::read_to_string(path().with_file_name("open.ini")).ok().map(|t| t.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect())
}

pub fn save_open(names: &[&str]) {
    if !disabled() {
        let _ = write_whole(path().with_file_name("open.ini"), names.iter().map(|n| format!("{n}
")).collect::<String>());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `lists.ini` comes back as it was written; a line with a bad width loses that column alone, a line without its
    /// sort is dropped.
    /// A whole write replaces the file and leaves no `.tmp` beside it.
    #[test]
    fn a_whole_write_replaces_the_file() {
        let dir = std::env::temp_dir().join(format!("mao-write-whole-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("layout.ini");
        std::fs::write(&file, "old text that is longer").unwrap();
        write_whole(&file, "new").unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "new");
        assert!(!dir.join("layout.ini.tmp").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_lists_file_round_trips() {
        let mut lists = BTreeMap::new();
        lists.insert("NCUWindowConfig".to_string(), ListConfig { sort: (12, 1), columns: vec![(0, 16.0), (1, 212.5), (12, 55.0)] });
        lists.insert("MissionViewConfig".to_string(), ListConfig { sort: (0, 0), columns: vec![] });
        let text = render_lists(&lists);
        assert_eq!(parse_lists(&text), lists);
        let odd = parse_lists("A 1 0 0:16 1:nan 2:3 3:99999 4:80 5\nB 1\nC x 0 1:20\n");
        assert_eq!(odd.len(), 1);
        assert_eq!(odd["A"], ListConfig { sort: (1, 0), columns: vec![(0, 16.0), (4, 80.0)] });
    }

    #[test]
    fn the_file_round_trips() {
        let mut spots = BTreeMap::new();
        spots.insert("Nano programs".to_string(), [220.0, 90.0]);
        spots.insert("Chat".to_string(), [8.0, 450.5]);
        let text = render(&spots);
        assert_eq!(text, "Chat 8 451\nNano programs 220 90\n");
        let back = parse(&text);
        assert_eq!(back.get("Nano programs"), Some(&[220.0, 90.0]));
        assert_eq!(back.get("Chat"), Some(&[8.0, 451.0]));
        assert!(parse("junk\n 5 6\nname x y\n").is_empty());
    }

    /// `sizes.ini` is the same kind of file; a size that is no window's is not used.
    #[test]
    fn sizes_are_kept_like_places() {
        let mut sizes = BTreeMap::new();
        sizes.insert("MissionView".to_string(), [330.4, 172.0]);
        assert_eq!(render(&sizes), "MissionView 330 172\n");
        assert_eq!(parse("MissionView 330 172\n").get("MissionView"), Some(&[330.0, 172.0]));
        assert!(sensible([330.0, 172.0]));
        assert!(!sensible([0.0, 172.0]) && !sensible([330.0, 10000.0]) && !sensible([f32::NAN, 100.0]));
    }

    #[test]
    fn the_tabs_file_round_trips() {
        let mut tabs = BTreeMap::new();
        tabs.insert("PerkWindowConfig".to_string(), 2);
        tabs.insert("WearViewConfig".to_string(), 0);
        let text = render_tabs(&tabs);
        assert_eq!(text, "PerkWindowConfig 2\nWearViewConfig 0\n");
        assert_eq!(parse_tabs(&text), tabs);
        // (a name with no number, a negative number, or more words is left out)
        assert!(parse_tabs("PerkWindowConfig\nWearViewConfig -1\nInspect View 3\n").is_empty());
    }

    /// A place kept on a wide desktop fits a laptop's screen: a window by the right edge stays as far from it, one at the
    /// bottom as far from the bottom, one in the middle as far from the middle; the files' words come back as written,
    /// and a place from before (no edges) is the points it was.
    #[test]
    fn places_fit_another_screen() {
        let desktop = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(5120.0, 1440.0));
        let laptop = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1366.0, 768.0));
        let window = |x: f32, y: f32, w: f32, h: f32| egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, h));
        // (the chat by the bottom right, the skills at the top left, the inventory in the middle)
        let chat = window(4600.0, 1100.0, 500.0, 320.0);
        let spot = Spot::on(chat.min, chat, desktop);
        assert_eq!(spot.edges, Some([Edge::End, Edge::End]));
        assert_eq!(spot.pos(laptop), egui::pos2(1366.0 - 520.0, 768.0 - 340.0));
        let skills = window(12.0, 40.0, 300.0, 400.0);
        assert_eq!(Spot::on(skills.min, skills, desktop).pos(laptop), skills.min);
        let inventory = window(2400.0, 500.0, 320.0, 400.0);
        let spot = Spot::on(inventory.min, inventory, desktop);
        assert_eq!(spot.edges, Some([Edge::Middle, Edge::Middle]));
        assert_eq!(spot.pos(laptop), egui::pos2(683.0 - 160.0, 384.0 - 220.0));
        // (back on the desktop it is where it was)
        assert_eq!(spot.pos(desktop), inventory.min);
        // (the files: `x y edges`, and `x y` from before)
        let mut spots = BTreeMap::new();
        spots.insert("Chat".to_string(), Spot::on(chat.min, chat, desktop));
        spots.insert("Nano programs".to_string(), Spot::absolute([220.0, 90.0]));
        let text = render_spots(&spots);
        assert_eq!(text, "Chat -520 -340 RB\nNano programs 220 90\n");
        assert_eq!(parse_spots(&text), spots);
        assert_eq!(parse_spots("Skills 10 20\nMap CC 1 1 CC\njunk\nx y RB\n").len(), 2);
        assert_eq!(parse_spots("Map CC 1 1 CC\n")["Map CC"], Spot { at: [1.0, 1.0], edges: Some([Edge::Middle, Edge::Middle]) });
        assert_eq!(Spot::absolute([30.0, 40.0]).pos(laptop), egui::pos2(30.0, 40.0));
    }

    #[test]
    fn dialogs_keep_no_place() {
        assert!(kept("Tradeskill") && kept("PetWindow") && kept("Inspect") && kept("Research") && kept("Faction"));
        assert!(!kept("perk-dialog") && !kept("Login") && !kept("TradeDoubleConfirmDlg"));
    }
}
