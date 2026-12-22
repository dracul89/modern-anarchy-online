//! The items: what the character wears (equipment, implants, NCU units)
//! and carries (the backpack), from the world-entry message's item list
//! ([`mao_net::inventory`]) with each item's name, description and icon read
//! from the game's database ([`mao_formats::item`]).

use std::collections::HashMap;
use std::sync::Arc;

use mao_formats::item::{self, Item};
use mao_formats::resource::{Id, ResourceDatabase};
use mao_net::inventory::Entry;

use crate::theme::Palette;

/// An item's icon: 48x48 RGBA.
pub struct Icon {
    pub id: u32,
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

/// One item ready to show.
pub struct GearItem {
    pub slot: u32,
    /// The item's template id (what a hotbar slot remembers it by), and its high template's.
    pub item_id: u32,
    pub high_id: u32,
    pub count: u16,
    pub quality: u32,
    pub bag: bool,
    /// A bag's own identity (what its window is known by); zeros for anything else.
    pub container: (u32, u32),
    /// The template's flags (stat 0: NoDrop and the like).
    pub flags: u32,
    /// The template's `Can` flags (stat 0x1e: 0x200 stackable, 0x1000000 not to be split).
    pub can: u32,
    pub name: String,
    pub icon: Option<Arc<Icon>>,
    /// What the item adds to the stats when worn (`derived::effects`: stat, amount), for the tooltip.
    pub effects: Vec<(u32, i64)>,
    /// What the item needs to be used, worn or wielded, at its quality (`derived::actions`).
    pub actions: Vec<mao_formats::item::Action>,
    /// The item's kind for this client's order "By Kind" (`tidy::kind`).
    pub kind: u8,
    /// The item's rarity (stat 688; nought without it): its row's colour in a list (`multilist::Item::rarity`).
    pub rarity: u8,
}

/// The inventory place of the item in hand (`u32::MAX` for none): other windows (an open bag) take drops from it.
///
/// An item is taken up by a click on it and stays on the pointer until the next click puts it down, or by a press that
/// moves, and is then put down where the button is let go. The original's item lists do the first with their "new
/// mouse" (`UseNewMouseFunc`): the left button going down with neither Shift nor Ctrl raises the list's pick-up signal
/// at once (GUI.dll FUN_10041aa4 -> FUN_1004258f), which the inventory answers with `View::BeginDrag` (FUN_100cc6e8),
/// and the drag lasts until the next click.
pub static DRAGGED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(u32::MAX);

/// The inventory places of the items that wait on the city controller's map (GUI.dll's `InventoryItemLocker_c`, fed
/// by the map's FUN_100e4cef and emptied by its delete, its construct and its going): locked. A locked item shows
/// the lock's picture and is not taken up, used, traded or dropped on.
static CITY_LOCKS: std::sync::Mutex<Vec<u32>> = std::sync::Mutex::new(Vec::new());

/// The frame's word from the city controller's window: the places that wait on its map now.
pub fn set_city_locks(places: Vec<u32>) {
    let mut locks = CITY_LOCKS.lock().unwrap_or_else(|e| e.into_inner());
    if *locks != places {
        *locks = places;
    }
}

pub fn city_locked(place: u32) -> bool {
    CITY_LOCKS.lock().unwrap_or_else(|e| e.into_inner()).contains(&place)
}

/// The wear places locked one by one: a worn item's menu has "Lock Item" / "Unlock Item" (GUI.dll FUN_100caf07,
/// FUN_100ca3ae), which puts the place's identity into the same `InventoryItemLocker_c` and into the character's
/// kept `EquipmentLocks` (a list of identities: 0x65 to 0x67 and 0x73 with the place's number). Gamecode reads the
/// kept list (FUN_100266c9): nothing is worn on a locked place and nothing taken off it
/// (`N3Msg_IsItemPossibleToWear`, `N3Msg_IsItemPossibleToUnWear`). The wear window's "Unlock All Items" empties it
/// (FUN_100e1f9b).
///
/// Here: a bit for each of the 64 wear places, kept for the character with the windows' kept numbers (the original
/// keeps it in the character's preferences).
struct EquipmentLocks {
    /// The character the bits were read for (`None` inside: none known yet).
    read_for: Option<Option<u32>>,
    bits: u64,
}

static EQUIPMENT_LOCKS: std::sync::Mutex<EquipmentLocks> = std::sync::Mutex::new(EquipmentLocks { read_for: None, bits: 0 });

/// The wear places: below the backpack's first.
const WEAR_PLACES: u32 = 64;

fn with_equipment_locks<R>(f: impl FnOnce(&mut u64) -> R) -> R {
    let character = crate::layout::character();
    let key = |c: u32| format!("EquipmentLocks{c}");
    let mut locks = EQUIPMENT_LOCKS.lock().unwrap_or_else(|e| e.into_inner());
    if locks.read_for != Some(character) {
        // (`MAO_EQUIPMENT_LOCKS=<place>,<place>`: locked places for a picture of the interface)
        let forced = std::env::var("MAO_EQUIPMENT_LOCKS").ok().map(|t| t.split(',').filter_map(|p| p.trim().parse::<u32>().ok()).filter(|p| *p < WEAR_PLACES).fold(0u64, |bits, p| bits | 1 << p));
        locks.bits = forced.or_else(|| character.and_then(|c| crate::layout::tab(&key(c))).map(|bits| bits as u64)).unwrap_or(0);
        locks.read_for = Some(character);
    }
    let before = locks.bits;
    let out = f(&mut locks.bits);
    if locks.bits != before
        && let Some(c) = character
    {
        crate::layout::set_tab(&key(c), locks.bits as usize);
    }
    out
}

/// Whether a wear place is locked by its item's menu.
pub fn equipment_locked(place: u32) -> bool {
    place < WEAR_PLACES && with_equipment_locks(|bits| *bits >> place & 1 == 1)
}

/// "Lock Item" / "Unlock Item" on a worn item.
pub fn set_equipment_lock(place: u32, on: bool) {
    if place < WEAR_PLACES {
        with_equipment_locks(|bits| *bits = if on { *bits | 1 << place } else { *bits & !(1 << place) });
    }
}

/// "Unlock All Items".
pub fn unlock_all_equipment() {
    with_equipment_locks(|bits| *bits = 0);
}

/// The wear check (`N3Msg_IsItemPossibleToWear`) of the item in hand at every wear place, made by the game loop which
/// keeps the character's state: the held place and the wear places that refuse it. The wear window asks it as the
/// original's does, at once: over a cell (FUN_100e1ded, the "no" pointer) and when the item is let go there
/// (FUN_100e220f: refused, the drag is not accepted and the item stays in hand).
static WEAR_VERDICT: std::sync::Mutex<Option<(u32, Vec<u32>)>> = std::sync::Mutex::new(None);

/// The game loop's verdict for the item in hand (nothing: none in hand).
pub fn set_wear_verdict(verdict: Option<(u32, Vec<u32>)>) {
    *WEAR_VERDICT.lock().unwrap_or_else(|e| e.into_inner()) = verdict;
}

/// Whether the item at `held` is refused at a wear place (nothing: not judged yet).
pub fn wear_refused(held: u32, place: u32) -> Option<bool> {
    WEAR_VERDICT.lock().unwrap_or_else(|e| e.into_inner()).as_ref().filter(|v| v.0 == held).map(|v| v.1.contains(&place))
}

/// Whether the item at a place of the character's own is locked, either way: it shows the lock's picture and is not
/// taken up, used, traded or dropped on.
pub fn locked(place: u32) -> bool {
    city_locked(place) || equipment_locked(place)
}
/// The item in hand was taken up this frame: the click that takes it up does not also put it down. (A flag the
/// interface clears when the frame is over, not the frame's number: what follows the frame's drawing, the use of an
/// item on the world, already counts the next one.)
static TAKEN_UP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// How many of the stack in hand are being split off it (0: the item itself is in hand). The original's drag object
/// carries a `split_count` (GUI.dll FUN_100cc6e8), and everything but an empty cell of the stack's own container
/// turns such a drag away (FUN_100cc855, FUN_100e220f, FUN_100cbcb5, FUN_100e015f).
static SPLIT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// The inventory place of the item in hand.
pub fn held() -> Option<u32> {
    Some(DRAGGED.load(std::sync::atomic::Ordering::Relaxed)).filter(|&d| d != u32::MAX)
}

/// How many of the stack in hand are being split off (0: none, the item itself is in hand).
pub fn split_count() -> u32 {
    if held().is_some() { SPLIT.load(std::sync::atomic::Ordering::Relaxed) } else { 0 }
}

/// A stack being split by the mouse (GUI.dll `ItemListViewBase_c`: MouseDown FUN_10041926, MouseMove FUN_10041ca4,
/// MouseUp FUN_100419d5): the left button pressed with Ctrl on a stack of more than one starts it at one; while the
/// button is down the count takes the mouse's way sideways, a pixel a unit, right for more, held between one and one
/// fewer than the stack; the pointer is put back where it was pressed after every move, and from the first move the
/// count stands there in yellow in a small window of its own; letting the button go takes that many in hand. Escape,
/// the right button and Ctrl let go change nothing. Until 2026-11-25 Ctrl + click opened a box of this client's that
/// asked for the number (INV-008).
#[derive(Clone, Copy, Debug)]
struct Counting {
    /// The stack: its container's identity (none: the inventory) and its place.
    key: (Option<(u32, u32)>, i64),
    total: u32,
    count: u32,
    /// Where the button went down (points), and the pixels a point has.
    anchor: egui::Pos2,
    pixels: f32,
    /// The mouse has moved since the press (the count's window is up), and moved this frame (the pointer goes back).
    moved: bool,
    hold: bool,
    released: bool,
}

static COUNTING: std::sync::Mutex<Option<Counting>> = std::sync::Mutex::new(None);

/// The count after the mouse went `dx` pixels sideways from where it is held (FUN_10041ca4, 0x10041cfb..0x10041d53):
/// the whole pixels are added, then the count is no less than 1, then no more than one fewer than the stack.
pub fn count_step(count: u32, dx: f32, total: u32) -> u32 {
    let count = (i64::from(count) + dx.trunc() as i64).max(1);
    if count >= i64::from(total) { total.saturating_sub(1).max(1) } else { count as u32 }
}

/// The left button went down with Ctrl on a stack of `total` (more than one) at `place` of `container` (none: the
/// inventory): the split's count begins at one.
pub fn count_begin(ctx: &egui::Context, container: Option<(u32, u32)>, place: i64, total: u32) {
    let (Some(at), pixels) = ctx.input(|i| (i.pointer.interact_pos(), i.pixels_per_point)) else { return };
    // (a whole pixel: the pointer is put back there)
    let anchor = egui::pos2((at.x * pixels).round() / pixels, (at.y * pixels).round() / pixels);
    if traced() {
        eprintln!("items: a split of place {place} begun at {anchor:?}");
    }
    *COUNTING.lock().unwrap_or_else(|e| e.into_inner()) = Some(Counting { key: (container, place), total, count: 1, anchor, pixels, moved: false, hold: false, released: false });
}

/// Once a frame, before the windows: the count follows the mouse and is drawn; the button let go ends the counting
/// (the stack's window takes the count this frame, [`count_take`]; untaken, it is forgotten the next).
pub fn count_frame(ctx: &egui::Context) {
    let mut counting = COUNTING.lock().unwrap_or_else(|e| e.into_inner());
    let Some(c) = counting.as_mut() else { return };
    if c.released {
        *counting = None;
        return;
    }
    let (at, down) = ctx.input(|i| (i.pointer.latest_pos(), i.pointer.primary_down()));
    c.hold = false;
    if let Some(at) = at {
        let way = (at - c.anchor) * c.pixels;
        if way.x.round() != 0.0 || way.y.round() != 0.0 {
            c.count = count_step(c.count, way.x.round(), c.total);
            (c.moved, c.hold) = (true, true);
        }
    }
    if !down {
        c.released = true;
        return;
    }
    if c.moved {
        // (`Window(.., 3, 0xd3c)` with one text view, moved to the press point: the count alone, in yellow)
        let text = c.count.to_string();
        egui::Area::new(egui::Id::unique("split-count")).order(egui::Order::Tooltip).fixed_pos(c.anchor).interactable(false).show(ctx, |ui| {
            let galley = ui.painter().layout_no_wrap(text, crate::font::verdana(ui.ctx(), 13.0), egui::Color32::YELLOW);
            let (rect, _) = ui.allocate_exact_size(galley.size() + egui::vec2(6.0, 4.0), egui::Sense::hover());
            ui.painter().rect_filled(rect, 0.0, egui::Color32::from_rgba_unmultiplied(0, 0, 0, 0xc0));
            ui.painter().galley(rect.min + egui::vec2(3.0, 2.0), galley, egui::Color32::YELLOW);
        });
        ctx.request_repaint();
    }
}

/// The count of the split of this stack that just ended (the click of the release): taken once.
pub fn count_take(container: Option<(u32, u32)>, place: i64) -> Option<u32> {
    let mut counting = COUNTING.lock().unwrap_or_else(|e| e.into_inner());
    let count = counting.filter(|c| c.key == (container, place)).map(|c| c.count)?;
    *counting = None;
    Some(count)
}

/// Where the pointer is to be put back to this frame, in the window's pixels (`WindowController_c::SetMousePosition`
/// after every move of a split, 0x10041f67): asked by the viewer after the frame.
pub fn count_hold() -> Option<(f64, f64)> {
    let counting = COUNTING.lock().unwrap_or_else(|e| e.into_inner());
    counting.filter(|c| c.hold && !c.released).map(|c| (f64::from((c.anchor.x * c.pixels).round()), f64::from((c.anchor.y * c.pixels).round())))
}

/// Takes `count` of the stack of an inventory place into the hand: a split, made when they are put into an empty cell.
pub fn pick_up_split(place: u32, count: u32) {
    pick_up(place);
    if traced() {
        eprintln!("items: {count} of place {place} in hand, to be split off");
    }
    SPLIT.store(count, std::sync::atomic::Ordering::Relaxed);
}

/// `MAO_ITEM_TRACE=1`: what is done with the items by the mouse is printed (for tests by script).
pub fn traced() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("MAO_ITEM_TRACE").is_some())
}

/// Takes the item of an inventory place into the hand.
pub fn pick_up(place: u32) {
    if traced() {
        eprintln!("items: place {place} taken up");
    }
    DRAGGED.store(place, std::sync::atomic::Ordering::Relaxed);
    SPLIT.store(0, std::sync::atomic::Ordering::Relaxed);
    TAKEN_UP.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// The frame is over: an item taken up in it can be put down from the next on.
pub fn end_frame() {
    TAKEN_UP.store(false, std::sync::atomic::Ordering::Relaxed);
}

/// The hand is empty again (the item stays where it was unless something took it).
pub fn put_down() {
    if traced() && held().is_some() {
        eprintln!("items: place {} put down", held().unwrap_or(0));
    }
    DRAGGED.store(u32::MAX, std::sync::atomic::Ordering::Relaxed);
    SPLIT.store(0, std::sync::atomic::Ordering::Relaxed);
}

/// Whether the item in hand is let go this frame: the left button released, other than by the click that took it up.
/// Not a split in hand: nothing takes one but an empty cell of its own container ([`hand_opening`]).
pub fn letting_go(ctx: &egui::Context) -> bool {
    split_count() == 0 && hand_opening(ctx)
}

/// Whether the item in hand is let go over the world this frame, the pointer on no window: GUI.dll's
/// `WindowController_c::HandleMouseUp` (0x10157f13) drops a drag object over no window on the release of ANY button (its
/// drop signal +0xc, FUN_100cbcb5, is told no button), then cancels it. So a right click over the world uses the item in
/// hand as a left click does. Not a split, and not the click that took the item up.
pub fn letting_go_on_world(ctx: &egui::Context) -> bool {
    let (left, right) = ctx.input(|i| (i.pointer.button_released(egui::PointerButton::Primary), i.pointer.button_released(egui::PointerButton::Secondary)));
    world_release(held().is_some(), TAKEN_UP.load(std::sync::atomic::Ordering::Relaxed), split_count(), left, right)
}

/// [`letting_go_on_world`]'s rule: an item in hand, not a split, not just taken up, and either button let go.
pub fn world_release(held: bool, taken_up: bool, split: u32, left: bool, right: bool) -> bool {
    held && !taken_up && split == 0 && (left || right)
}

/// Whether what is in hand, an item or a split of one, is let go this frame.
pub fn hand_opening(ctx: &egui::Context) -> bool {
    held().is_some() && !TAKEN_UP.load(std::sync::atomic::Ordering::Relaxed) && ctx.input(|i| i.pointer.button_released(egui::PointerButton::Primary))
}

/// What the window asks for besides moves: items to use and to destroy (by inventory place).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct GearEvents {
    pub moves: Vec<(u32, u32)>,
    pub uses: Vec<u32>,
    pub deletes: Vec<u32>,
    /// Info pages asked for (`itemref://` URLs for the info view).
    pub infos: Vec<String>,
    /// Items Ctrl+double-clicked: put into the open trade, as the original's inventory list does with a trade open
    /// (FUN_100cae1b on the list's double-click, the qualifiers' Ctrl bits 0xc: `N3Msg_TradeAddItem`).
    pub trade_adds: Vec<u32>,
    /// The backpack item in hand combined with another by Shift + right click on it: (the item, the one it went on).
    pub combines: Vec<(u32, u32)>,
    /// The item in hand used on another by a right click on it: (the item, the one it went on).
    pub use_ons: Vec<(u32, u32)>,
    /// Item links for the chat's line (the item menu's "Create Reference").
    pub references: Vec<String>,
    /// Two stacks to make one: (the stack that stays, the one in hand that goes into it).
    pub joins: Vec<(u32, u32)>,
    /// A stack to split: (its place, how many to take off it).
    pub splits: Vec<(u32, u32)>,
    /// Feedback lines to tell (the game's text names).
    pub feedback: Vec<&'static str>,
    /// Lines of this client's own for the chat (`tidy.rs`).
    pub told: Vec<String>,
}

/// How many places the backpack has.
pub const PACK_SLOTS: u32 = 30;

/// The original's "Wear" window: four tabs of three columns, with each cell's placement
/// (from the original client's own window and the capture: the belt "Deck" holds the NCU units
/// "Deck 1-6", the social tab starts at placement 49). `None` is a cell whose placement is not known.
pub const TABS: &[(&str, &[(&str, Option<u32>)])] = &[
    (
        "Weap",
        &[
            ("Hud 1", Some(1)), ("Hud 2", Some(15)), ("Hud 3", Some(2)),
            ("Utils 1", Some(3)), ("Utils 2", Some(4)), ("Utils 3", Some(5)),
            ("Right Hand", Some(6)), ("Belt", Some(7)), ("Left Hand", Some(8)),
            ("Deck 1", Some(9)), ("Deck 2", Some(10)), ("Deck 3", Some(11)),
            ("Deck 4", Some(12)), ("Deck 5", Some(13)), ("Deck 6", Some(14)),
        ],
    ),
    (
        "Cloth",
        &[
            ("Neck", Some(17)), ("Head", Some(18)), ("Back", Some(19)),
            ("Right Shoulder", Some(20)), ("Chest", Some(21)), ("Left Shoulder", Some(22)),
            ("Right Arm", Some(23)), ("Hands", Some(24)), ("Left Arm", Some(25)),
            ("Right Wrist", Some(26)), ("Legs", Some(27)), ("Left Wrist", Some(28)),
            ("Right Finger", Some(29)), ("Feet", Some(30)), ("Left Finger", Some(31)),
        ],
    ),
    (
        "Impl",
        &[
            ("Eyes", Some(33)), ("Head", Some(34)), ("Ears", Some(35)),
            ("Right Arm", Some(36)), ("Chest", Some(37)), ("Left Arm", Some(38)),
            ("Right Wrist", Some(39)), ("Waist", Some(40)), ("Left Wrist", Some(41)),
            ("Right Hand", Some(42)), ("Legs", Some(43)), ("Left Hand", Some(44)),
            ("", None), ("Feet", Some(45)), ("", None),
        ],
    ),
    (
        "Social",
        &[
            ("Neck", Some(49)), ("Head", Some(50)), ("Back", Some(51)),
            ("Right Shoulder", Some(52)), ("Chest", Some(53)), ("Left Shoulder", Some(54)),
            ("Right Arm", Some(55)), ("Hands", Some(56)), ("Left Arm", Some(57)),
            ("Right Wrist", Some(58)), ("Legs", Some(59)), ("Left Wrist", Some(60)),
            ("Right Hand", Some(61)), ("Feet", Some(62)), ("Left Hand", Some(63)),
        ],
    ),
];

/// An item's tip, as the original's item lists give it (GUI.dll FUN_10042193): the title, the name in its rarity's
/// colour, and under it the item's page as a tip shows it (`iteminfo::item_tip`: the info view's sections without the
/// header and the description, and on some pages without the requirements). The original's `ItemDescriptionTooltips`
/// preference (on in the shipped `LoginPrefs.xml`) is taken as on. Without the game's database, the name alone.
///
/// Gives the tip's title and text; it is shown by the window controller's own tip (`gui::tooltip::show`: after the
/// pointer has rested half a second, placed once). Until 2026-11-25 these tips were drawn at once in a frame of this
/// client's that followed the pointer.
pub fn tip(item: &GearItem, stats: &std::collections::BTreeMap<u32, i64>) -> (String, String) {
    crate::net::item_db().and_then(|db| crate::gui::iteminfo::item_tip(&db, item.item_id, item.high_id, item.quality, stats)).unwrap_or_else(|| (item.name.clone(), String::new()))
}

thread_local! {
    /// The character's stats as last shown ([`set_reader`]).
    static READER: std::cell::RefCell<std::collections::BTreeMap<u32, i64>> = Default::default();
}

/// Keeps the character's stats for the tips of the windows that are not handed them (a backpack's, the nano programs',
/// the shortcut bars'): told once a frame.
pub fn set_reader(stats: &std::collections::BTreeMap<u32, i64>) {
    READER.with(|r| {
        let mut r = r.borrow_mut();
        if *r != *stats {
            *r = stats.clone();
        }
    });
}

thread_local! {
    /// The perks the character owns, once the perk list has come ([`set_reader_perks`]).
    static READER_PERKS: std::cell::RefCell<Option<Vec<u32>>> = const { std::cell::RefCell::new(None) };
}

/// Keeps the character's perks beside its stats, for what an item's tip says is missing (`missing::Reader`): told
/// once a frame.
pub fn set_reader_perks(perks: &[u32]) {
    READER_PERKS.with(|r| {
        let mut r = r.borrow_mut();
        if r.as_deref() != Some(perks) {
            *r = Some(perks.to_vec());
        }
    });
}

/// Something done with the character's perks ([`set_reader_perks`]); `None` while they have not been told.
pub fn with_reader_perks<R>(f: impl FnOnce(Option<&[u32]>) -> R) -> R {
    READER_PERKS.with(|r| f(r.borrow().as_deref()))
}

/// Something done with the character's stats ([`set_reader`]).
pub fn with_reader<R>(f: impl FnOnce(&std::collections::BTreeMap<u32, i64>) -> R) -> R {
    READER.with(|r| f(&r.borrow()))
}

/// A placement's name, with its tab ("Weap: Right Hand").
pub fn slot_name(slot: u32) -> Option<String> {
    TABS.iter().find_map(|(tab, cells)| cells.iter().find(|c| c.1 == Some(slot)).map(|c| format!("{tab}: {}", c.0)))
}

/// An item's rarity: its template's stat 688, nought without it or past a byte.
pub fn rarity(template: Option<&Item>) -> u8 {
    template.and_then(|t| t.stat(688)).and_then(|r| u8::try_from(r).ok()).unwrap_or(0)
}

/// The items of a world-entry message with their names and icons.
pub fn from_entries(db: &ResourceDatabase, textures: &crate::Textures, entries: &[Entry], level: i64) -> Vec<GearItem> {
    let mut icons: HashMap<u32, Option<Arc<Icon>>> = HashMap::new();
    let lookup = |id: u32| db.get(Id { kind: item::TEMPLATE, instance: id }).ok().flatten().and_then(|d| Item::parse(&d));
    entries
        .iter()
        .map(|e| {
            // (as it is at its quality: the high template itself at that one's level, `derived::item_at`)
            let template = crate::derived::item_at(db, e.low_id, e.high_id, e.quality).map(|t| t.1).or_else(|| lookup(e.high_id));
            let icon = template.as_ref().and_then(|t| t.icon()).and_then(|id| {
                icons
                    .entry(id)
                    .or_insert_with(|| textures.get(item::ICON_TYPE, id).map(|t| Arc::new(Icon { id, width: t.width as usize, height: t.height as usize, rgba: t.rgba })))
                    .clone()
            });
            // (a nano crystal: an item whose use uploads a program, spell 0xcf1b in its use list)
            let crystal = !e.is_bag() && crate::derived::lists_at(db, e.low_id, e.high_id, e.quality).iter().filter(|(l, _)| *l == 0).flat_map(|(_, spells)| spells).any(|s| s.kind == 0xcf1b);
            let kind = crate::tidy::kind(template.as_ref().and_then(|t| t.stat(76)).unwrap_or(0) as i32, template.as_ref().and_then(|t| t.stat(298)).unwrap_or(0), e.is_bag(), crystal);
            GearItem {
                kind,
                rarity: rarity(template.as_ref()),
                slot: e.slot,
                item_id: e.low_id,
                high_id: e.high_id,
                count: e.count,
                quality: e.quality,
                bag: e.is_bag(),
                container: if e.is_bag() { e.container } else { (0, 0) },
                flags: template.as_ref().and_then(|t| t.stat(0)).unwrap_or(0),
                can: template.as_ref().and_then(|t| t.stat(30)).unwrap_or(0),
                name: template.as_ref().map_or_else(|| format!("Item #{:x}", e.low_id), |t| t.name.clone()),
                icon,
                effects: if e.is_bag() { Vec::new() } else { crate::derived::effects(db, e, level) },
                actions: if e.is_bag() { Vec::new() } else { crate::derived::actions(db, e) },
            }
        })
        .collect()
}

/// A criteria list as lines of text, each with whether the character meets it (`None` when that cannot be told): the list is a
/// postfix expression, so it is evaluated with a stack; the top-level AND chain gives one line per condition, anything under an OR
/// is shown as one line. Whether a condition is met is the criteria evaluator's answer for it alone (`requirements`, FUN_100065d8
/// on the client's own character: the below / above and the flag operators, and those that always pass or fail on the client);
/// a condition on a perk, or after an "apply on" operator that moves it off the character (On Target, On User, On Caster ...),
/// cannot be told here.
pub fn requirement_lines(criteria: &[(u32, i32, u32)], stats: &std::collections::BTreeMap<u32, i64>) -> Vec<(String, Option<bool>)> {
    // (the character's stats only: its perks are not given here)
    struct Stats<'a>(&'a std::collections::BTreeMap<u32, i64>);
    impl crate::requirements::Context for Stats<'_> {
        fn stat(&self, holder: crate::requirements::Holder, stat: u32) -> Option<i64> {
            (holder == ME).then(|| self.0.get(&stat).copied()).flatten()
        }
        fn is_own(&self, holder: crate::requirements::Holder) -> bool {
            holder == ME
        }
    }
    const ME: crate::requirements::Holder = (crate::requirements::CHARACTER, 0);
    let ctx = Stats(stats);
    // each stack entry: its lines, and whether the whole holds
    let mut stack: Vec<(Vec<(String, Option<bool>)>, Option<bool>)> = Vec::new();
    // (whether the conditions are about the character: the apply-on operators move them, "On Self" (19) back)
    let mut on_self = true;
    for &(stat, value, op) in criteria {
        match op {
            4 | 3 => {
                let (Some(b), Some(a)) = (stack.pop(), stack.pop()) else { return Vec::new() };
                let holds = match (a.1, b.1, op) {
                    (Some(x), Some(y), 4) => Some(x && y),
                    (Some(x), Some(y), _) => Some(x || y),
                    _ => None,
                };
                if op == 4 {
                    let mut lines = a.0;
                    lines.extend(b.0);
                    stack.push((lines, holds));
                } else {
                    let join = |l: &[(String, Option<bool>)]| l.iter().map(|(t, _)| t.clone()).collect::<Vec<_>>().join(" and ");
                    stack.push((vec![(format!("{} or {}", join(&a.0), join(&b.0)), holds)], holds));
                }
            }
            // (not: the one before it turned over)
            0x2a => {
                let Some(a) = stack.pop() else { return Vec::new() };
                let holds = a.1.map(|h| !h);
                let text = a.0.iter().map(|(t, _)| t.clone()).collect::<Vec<_>>().join(" and ");
                stack.push((vec![(format!("not: {text}"), holds)], holds));
            }
            0x12 | 0x13 | 0x15 | 0x1a | 0x64 | 0x6e => on_self = op == 0x13,
            _ => {
                let name = crate::skills::stat_name(stat);
                let met = if on_self { crate::requirements::evaluate(&[(stat, value, op)], ME, &ctx).ok() } else { None };
                let text = match op {
                    0 => format!("{name} = {value}"),
                    1 => format!("{name} below {value}"),
                    // a "greater than" criterion is strict: "level above 214" is a requirement of level 215
                    2 => format!("{name} {}", value as i64 + 1),
                    24 => format!("{name} not {value}"),
                    22 => format!("{name} has flag {value}"),
                    107 => format!("{name} has none of flags {value}"),
                    93 => format!("Perk {value}"),
                    _ => format!("condition {op} on {name} {value}"),
                };
                stack.push((vec![(text, met)], met));
            }
        }
    }
    stack.into_iter().flat_map(|(lines, _)| lines).collect()
}

/// The window's own state: the icons already handed to the interface, and the inventory and wear windows (`invwindows.rs`).
#[derive(Default)]
pub struct GearWindow {
    textures: HashMap<u32, egui::TextureHandle>,
    windows: crate::invwindows::ItemWindows,
    inspect: crate::invwindows::InspectWindow,
}

impl GearWindow {
    /// Shows the wear tab with this name ("Weap", "Cloth", "Impl", "Social"), when there is one (the previews use it).
    pub fn select_tab(&mut self, name: &str) {
        if let Some(i) = TABS.iter().position(|(tab, _)| tab.eq_ignore_ascii_case(name)) {
            self.windows.tab = i;
        }
    }

    /// Whether the wear window is open (a window of its own, beside the inventory).
    pub fn wear_open(&self) -> bool {
        self.windows.wear_open
    }

    pub fn set_wear_open(&mut self, open: bool) {
        self.windows.wear_open = open;
    }

    pub fn texture(&mut self, ctx: &egui::Context, icon: &Icon) -> egui::TextureId {
        self.textures
            .entry(icon.id)
            .or_insert_with(|| ctx.load_texture(format!("item-icon-{}", icon.id), egui::ColorImage::from_rgba_unmultiplied([icon.width, icon.height], &icon.rgba), egui::TextureOptions::LINEAR))
            .id()
    }

    /// The inventory and wear windows; what was done with the items.
    pub fn show(&mut self, ctx: &egui::Context, open: &mut bool, items: &[GearItem], stats: &std::collections::BTreeMap<u32, i64>, palette: &Palette) -> GearEvents {
        let e = self.windows.show(ctx, open, items, stats, palette, &mut self.textures);
        GearEvents { moves: e.moves, uses: e.uses, deletes: e.deletes, infos: e.infos, trade_adds: e.trade_adds, combines: e.combines, use_ons: e.use_ons, references: e.references, joins: e.joins, splits: e.splits, feedback: e.feedback, told: e.told }
    }

    /// The inspect window (opened by each new inspection); the info pages and chat links asked for.
    pub fn show_inspect(&mut self, ctx: &egui::Context, inspected: &(u32, String, Vec<GearItem>), stats: &std::collections::BTreeMap<u32, i64>, palette: &Palette) -> crate::invwindows::InspectEvents {
        self.inspect.show(ctx, inspected, stats, palette, &mut self.textures)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// FUN_10041ca4's count (0x10041cfb..0x10041d53): the mouse's whole pixels sideways are added, then the count is
    /// held to one and to one fewer than the stack.
    #[test]
    fn a_split_counts_by_the_mouses_way_sideways() {
        assert_eq!(count_step(1, 0.0, 200), 1);
        assert_eq!(count_step(1, 7.0, 200), 8);
        assert_eq!(count_step(8, -3.9, 200), 5);
        assert_eq!(count_step(5, -40.0, 200), 1);
        assert_eq!(count_step(150, 400.0, 200), 199);
        // (a stack of two has only the one to give)
        assert_eq!(count_step(1, 50.0, 2), 1);
    }

    /// A right click over the world lets the item in hand go as a left click does (`WindowController_c::HandleMouseUp`);
    /// not the click that took it up, not a split, not with nothing in hand.
    #[test]
    fn either_button_lets_an_item_go_over_the_world() {
        assert!(world_release(true, false, 0, false, true) && world_release(true, false, 0, true, false));
        assert!(!world_release(true, true, 0, false, true) && !world_release(true, false, 3, false, true) && !world_release(false, false, 0, true, true));
        assert!(!world_release(true, false, 0, false, false));
    }

    #[test]
    fn requirements_read_as_conditions_met_or_not() {
        // Dustbrigade Notum Gloves: intelligence above 900 and level above 215 (so "Intelligence 901", "Level 216"), AND.
        let criteria = [(19, 900, 2), (54, 215, 2), (0, 0, 4)];
        let stats: std::collections::BTreeMap<u32, i64> = [(19, 1097), (54, 215)].into();
        assert_eq!(requirement_lines(&criteria, &stats), vec![("Intelligence 901".to_string(), Some(true)), ("Level 216".to_string(), Some(false))]);
        // an unknown stat cannot be judged
        assert_eq!(requirement_lines(&[(19, 5, 2)], &Default::default()), vec![("Intelligence 6".to_string(), None)]);
        // OR: one line, met when either is
        let either = [(54, 10, 2), (16, 50, 2), (0, 0, 3)];
        let met: std::collections::BTreeMap<u32, i64> = [(54, 5), (16, 100)].into();
        assert_eq!(requirement_lines(&either, &met), vec![("Level 11 or Strength 51".to_string(), Some(true))]);
        // a condition after "On Target" is about someone else; "On Self" brings them back; a perk cannot be told here
        let target = [(0, 0, 18), (204, 30, 2), (0, 0, 19), (54, 10, 2), (0, 0, 4), (0, 100, 93), (0, 0, 4)];
        let lines = requirement_lines(&target, &met);
        assert_eq!(lines.iter().map(|l| l.1).collect::<Vec<_>>(), vec![None, Some(false), None]);
        // (none of these flags)
        assert_eq!(requirement_lines(&[(389, 2, 107)], &[(389, 4)].into()), vec![("Stat 389 has none of flags 2".to_string(), Some(true))]);
        // (not: the one before it turned over; the list goes on with what stands under it. A vehicle skill of 60 where
        // above 80 is asked: not met)
        let lines = requirement_lines(&[(54, 20, 24), (0, 0, 42), (139, 80, 2), (0, 0, 4)], &[(54, 20), (139, 60)].into());
        assert_eq!(lines, vec![("not: Level not 20".to_string(), Some(true)), (format!("{} 81", crate::skills::stat_name(139)), Some(false))]);
    }
}
