//! The nano programs window: the programs the character has (the world-entry message's `UploadedNanoIds`), each with its icon and
//! name. A click casts the program at the target (or at oneself without one: the captured casts, `n3::cast_nano`);
//! a program can be dragged onto a hotbar. Pointing at one shows its description and what it changes.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use mao_formats::item::{self, Item};
use mao_formats::resource::{Id, ResourceDatabase};

use crate::gear::Icon;
use crate::hotbar;
use crate::theme::Palette;

/// The database type of nano programs.
const NANO: u32 = 0xfde85;

pub struct Program {
    pub id: u32,
    pub name: String,
    pub icon: Option<Arc<Icon>>,
    /// Its school's grid ([`school`]).
    pub school: usize,
    /// What the list mode's columns show: the costs, range and delays (`ncu::Columns`), the nano's whole time in
    /// milliseconds (stat 8), and its stacking line: the nano strain (stat 75) and its place in it (stat 551).
    pub columns: crate::ncu::Columns,
    pub time_ms: u32,
    pub strain: u32,
    pub stacking: u32,
    /// What it heals, for the healer window (`healer::heal_in`).
    pub heal: Option<crate::healer::Heal>,
}

/// The list's columns as `NanoView_c` adds them to each school's list (FUN_100d5328): the id, its label's name in
/// text.mdb 10000 with this client's word, the width and the flags.
pub const COLUMNS: &[(i32, &str, &str, f32, u32)] = &[
    (0, "Tab_Icon", "", 16.0, 8),
    (1, "Tab_Name", "Name", 200.0, 0xe),
    (9, "Tab_NanoCost", "Nano", 60.0, 0xe),
    (10, "Tab_NCUcost", "NCU", 60.0, 0xe),
    (13, "Tab_Time", "Time", 55.0, 0xe),
    (11, "Tab_Radius", "Radius", 60.0, 0xe),
    (5, "Tab_AtkRange", "Range", 60.0, 0xe),
    (6, "Tab_AtkDelay", "Attack", 55.0, 0xe),
    (7, "Tab_RcgDelay", "Recharge", 55.0, 0xe),
    (16, "Tab_StackingLine", "Stacking line", 200.0, 0xe),
];

/// The list of hidden programs: the school the original keeps them in (`HideNano` moves a program to list 6, "Show
/// Hidden" shows that list).
pub const HIDDEN: usize = 6;

/// A stacking line's name: the nano strain's in text.mdb 2009 (FUN_1003dee6), nothing for no strain.
fn strain_name(strain: u32) -> String {
    if strain == 0 {
        return String::new();
    }
    let name = crate::gui::xml::ldb_text(&format!("#2009:{strain}"));
    if name == format!("2009:{strain}") { String::new() } else { name }
}

/// A window's "Auto Arrange" sub-menu (FUN_10041637): with `own` (the nano programs window asks for it with 1, the NCU
/// window with 0) "Don't Auto Arrange", marked while the grid is not arranged (`+0x318` clear), and a separator; then
/// "By <label>" for each column, marked when the grid is arranged by it (the icon's column is "Unsorted" with `own` and
/// not there without); a separator; then "Sort Ascending", marked when the order is ascending and dead while the grid
/// is not arranged or unsorted. The entries' keys (none for a separator, read by `loot::arrange_choice`) and what the
/// menu shows.
pub fn arrange_menu(labels: &[(i32, String)], sort: Option<(i32, i32)>, own: bool) -> (Vec<String>, Vec<crate::gui::popup::Entry>) {
    use crate::gui::popup::Entry;
    let (mut keys, mut entries) = (Vec::new(), Vec::new());
    if own {
        keys.extend(["none".to_string(), String::new()]);
        entries.extend([Entry::marked("Don't Auto Arrange", true, sort.is_none()), Entry::separator()]);
    }
    for (id, label) in labels {
        if *id == 0 && !own {
            continue;
        }
        keys.push(format!("by:{id}"));
        entries.push(Entry::marked(if *id == 0 { "Unsorted".to_string() } else { format!("By {label}") }, true, sort.is_some_and(|s| s.0 == *id)));
    }
    keys.extend([String::new(), "ascending".to_string()]);
    entries.extend([Entry::separator(), Entry::marked("Sort Ascending", sort.is_some_and(|s| s.0 != 0), sort.is_none_or(|s| s.1 == 0))]);
    (keys, entries)
}

/// The programs a school's list shows: its own that are not hidden; the hidden list, every hidden one.
pub fn shown(program: &Program, school: usize, hidden: &BTreeSet<u32>) -> bool {
    let is_hidden = hidden.contains(&program.id) || program.school == HIDDEN;
    if school == HIDDEN { is_hidden } else { program.school == school && !is_hidden }
}

fn hidden_path() -> std::path::PathBuf {
    crate::charprefs::file("hiddennanos.ini")
}

/// Whether the hidden programs are kept on disk (not in tests and previews).
fn kept() -> bool {
    !cfg!(test) && std::env::var_os("MAO_NO_LAYOUT").is_none() && std::env::var_os("MAO_UI_PREVIEW").is_none()
}

fn load_hidden() -> BTreeSet<u32> {
    if !kept() {
        return BTreeSet::new();
    }
    std::fs::read_to_string(hidden_path()).map(|t| t.lines().filter_map(|l| l.trim().parse().ok()).collect()).unwrap_or_default()
}

fn save_hidden(hidden: &BTreeSet<u32>) {
    if kept() {
        let _ = std::fs::write(hidden_path(), hidden.iter().map(|id| format!("{id}\n")).collect::<String>());
    }
}

/// The programs with their names and icons from the database, in the order of the list given (the original's
/// `N3Msg_GetNanoSpellList`, which `NanoView_c` FUN_100d513f adds them in).
pub fn describe(db: &ResourceDatabase, textures: &crate::Textures, ids: &[u32]) -> Vec<Program> {
    let mut icons: HashMap<u32, Option<Arc<Icon>>> = HashMap::new();
    ids
        .iter()
        .map(|&id| {
            let data = db.get(Id { kind: NANO, instance: id }).ok().flatten();
            let template = data.as_deref().and_then(Item::parse);
            let icon = template.as_ref().and_then(|t| t.icon()).and_then(|icon_id| {
                icons
                    .entry(icon_id)
                    .or_insert_with(|| textures.get(item::ICON_TYPE, icon_id).map(|t| Arc::new(Icon { id: icon_id, width: t.width as usize, height: t.height as usize, rgba: t.rgba })))
                    .clone()
            });
            Program {
                id,
                name: template.as_ref().map_or_else(|| format!("Nano #{id}"), |t| t.name.clone()),
                icon,
                school: school(template.as_ref().and_then(|t| t.stat(405))),
                columns: template.as_ref().map(|t| crate::ncu::Columns::of(|n| t.stat(n), false, false)).unwrap_or_default(),
                // (the stat is in hundredths of a second)
                time_ms: template.as_ref().and_then(|t| t.stat(8)).unwrap_or(0).saturating_mul(10),
                strain: template.as_ref().and_then(|t| t.stat(75)).filter(|s| *s != 1_234_567_890).unwrap_or(0),
                stacking: template.as_ref().and_then(|t| t.stat(551)).filter(|s| *s != 1_234_567_890).unwrap_or(0),
                heal: data.as_deref().and_then(|d| crate::healer::heal_in(db, d)),
            }
        })
        .collect()
}

/// A program's school's grid (`NanoView_c` FUN_100d48a9: the template's stat 405 less one, 0 to 6, else 5).
pub fn school(stat: Option<u32>) -> usize {
    match stat.map(|s| s as i64 - 1) {
        Some(s) if (0..=6).contains(&s) => s as usize,
        _ => 5,
    }
}

/// The school buttons in their order (`SchoolSelector_c` FUN_100d6f3d): the button's school and its text.mdb 10000 label
/// (Misc, Combat, Medical, Prot, Psi, Space).
const SCHOOLS: [(usize, &str); 6] = [(5, "#10000:344211"), (0, "#10000:175102436"), (1, "#10000:251981772"), (2, "#10000:23966852"), (3, "#10000:236378921"), (4, "#10000:114743685")];

/// The nano programs window, GUI.dll's `NanoView_c` (FUN_100d5328): the `SchoolSelector_c` (a toggle button per school, in
/// rows as wide as the window: FUN_100d6051) over a tab of item grids, one per school, in the smallest square icon size
/// (`SetGridIconSize(0)`: 31 by 31 on `SLOT_32_CLOSED`); the school shown at first is Misc (5: `selected_school`'s
/// default). A click casts the program at the target (FUN_100d44cd: `N3Msg_CastNanoSpell`; with `UseNewMouseFunc` on, a
/// left click on a list that does not select is the use signal); a program dragged out goes onto a hotbar.
///
/// The grids are not arranged to start with (`ItemListViewBase_c` FUN_100423fc clears `+0x318` and the window never sets
/// it but from a kept `grid_sort_column`): each program stands in its own cell, the one kept for it (`item_position_map`,
/// FUN_100d4d44 / FUN_100d5328), else the first free one of its school's grid in the order of the program list
/// (FUN_100d48a9: `GetFirstFreePos`). A program dragged onto another cell of its grid goes there (FUN_100d4514:
/// `MultiListView_c::MoveItem`); onto another program, the two change cells and the other is in hand next (FUN_100d41c3);
/// onto itself, nothing. Here the cells are kept in `places.ini` (`places::arrange_listed`) under the nano identity
/// type and the school, counted along the rows of the grid as wide as it is. Each school's grid has its own arranging
/// (`listview_config<n>`'s `grid_sort_column`, kept here as `NanoViewArrange<n>`).
///
/// The right button over a program opens its menu (FUN_100d49a0): "Look at" (its page) and "Hide", or "Unhide" in the
/// hidden list. Elsewhere in the window it opens the window's (FUN_100d4f90): "List Mode" (every school's list under a
/// column header with the columns of [`COLUMNS`], sorted by name until a label is pressed; kept, the original's
/// `listview_mode`), "Show Hidden" (the list of hidden programs, FUN_100d4b49(6); a school's button leads back) and
/// "Auto Arrange" (the grid's order, [`arrange_menu`]; dead in list mode). The school shown is kept
/// (`selected_school`), and the hidden programs in `hiddennanos.ini` beside `mao.ini`. The radius column is the
/// original's `---`: `N3Msg_GetFormularRadius` (Gamecode 0x1001655a) reads the nano item's `+0xb8`, which only
/// FUN_10086142 sets, to 0. Not ported: a program moved to another school's grid (FUN_100d4514's other branch: how a drag
/// reaches another school's grid was not found), and the swap a drop makes in an arranged, unsorted grid
/// (`MoveItem`'s auto-arranged branch).
#[derive(Default)]
pub struct ProgramsWindow {
    pub open: bool,
    textures: HashMap<u32, egui::TextureHandle>,
    /// The info view pages asked for.
    pub infos: Vec<String>,
    school: Option<usize>,
    views: Option<(crate::gui::view::Tree, crate::gui::view::Id, crate::gui::view::Id, Vec<(crate::gui::view::Id, usize)>)>,
    /// The columns' widths and the list's sort, kept (`listview_config`; one for this client's one list, where the
    /// original has one for each school's).
    keeper: crate::gui::multilist::Keeper,
    /// The school selector (its buttons laid by [`flow`]).
    selector: Option<crate::gui::view::Id>,
    /// The menu up (what each entry stands for and where it opened) and its picture.
    menu: Option<Vec<Vec<String>>>,
    popup: Option<crate::gui::popup::PopupMenu>,
    /// List mode, each school's grid's arranging (none: placed by hand; else the column and order it is sorted by)
    /// and the hidden programs; not set until the kept ones are read.
    pub list: Option<bool>,
    pub arranged: HashMap<usize, Option<(i32, i32)>>,
    pub hidden: Option<BTreeSet<u32>>,
    /// The program being dragged out of the grid (a drop on the grid moves it), and the one to take in hand next (the
    /// one a drop changed cells with).
    dragging: Option<u32>,
    in_hand: Option<u32>,
    /// A preview's: where the window starts and its size.
    pub start: Option<(egui::Pos2, egui::Vec2)>,
}

/// `SchoolSelector_c`'s rows (FUN_100d6051): the buttons (their sizes) left to right, 6 apart; one that would reach
/// within 3 of the `width` starts a new row, lower by its own height and 5; each row, once full, is spread over the width: the room left over it (the width less where the row ended, one past its
/// last button) shared out, each button moved right by half a share and a share for each before it. The places, and
/// the extent the rows reach (unspread).
pub fn flow(sizes: &[(f32, f32)], width: f32) -> (Vec<(f32, f32)>, (f32, f32)) {
    let mut places: Vec<(f32, f32)> = Vec::with_capacity(sizes.len());
    let (mut x, mut y, mut count) = (0.0f32, 0.0f32, 0usize);
    let mut extent = (-1.0f32, -1.0f32);
    let spread = |places: &mut Vec<(f32, f32)>, x: f32, count: usize| {
        let share = (width - x) / count as f32;
        if share != 0.0 {
            let mut at = share * 0.5;
            let first = places.len() - count;
            for p in &mut places[first..] {
                p.0 += at.floor();
                at += share;
            }
        }
    };
    for &(w, h) in sizes {
        if count != 0 {
            if width <= w + x + 3.0 {
                spread(&mut places, x, count);
                count = 0;
                x = 0.0;
                y += h + 1.0 + 4.0;
            }
            if count != 0 {
                x += 5.0;
            }
        }
        places.push((x, y));
        extent.0 = extent.0.max(w + x);
        extent.1 = extent.1.max(y + h);
        count += 1;
        x += w + 1.0;
    }
    if count != 0 {
        spread(&mut places, x, count);
    }
    (places, extent)
}

thread_local! {
    /// The selector view `build` made last (handed to `arrange`, which runs after it).
    static SELECTOR: std::cell::Cell<Option<crate::gui::view::Id>> = const { std::cell::Cell::new(None) };
}

/// The rows of slots a school's grid shows with fewer programs than fill them (this client's own; the user,
/// 2026-12-12: the NCU "should have a set default amount with another row added if need be. Nano window too").
const ROWS: usize = 3;

impl ProgramsWindow {
    fn build(ctx: &egui::Context) -> (crate::gui::view::Tree, crate::gui::view::Id, crate::gui::view::Id, Vec<(crate::gui::view::Id, usize)>) {
        use crate::gui::view::{Layout, Node, Tree};
        let mut tree = Tree::default();
        tree.measure = crate::gui::font::Measure { ctx: Some(ctx.clone()) };
        let root = tree.add(Node::new("", Box::new(crate::gui::view::Plain)));
        tree.get_mut(root).layout = Layout::Vertical;
        // (the school buttons, 3 in from the edges)
        let selector = tree.add(Node::new("SchoolSelector", Box::new(crate::gui::view::Plain)));
        tree.get_mut(selector).layout = Layout::None;
        tree.get_mut(selector).borders = crate::gui::geom::Rect::new(3.0, 3.0, 3.0, 3.0);
        // (as wide as the window, as the original's selector is: its buttons then flow in rows across it (FUN_100d6051).
        // Without it the selector was held at its widest button, its least width, and each button stood in a row of
        // its own)
        tree.get_mut(selector).max_extend.x = 16000.0;
        let mut buttons = Vec::new();
        for (school, label) in SCHOOLS {
            let mut b = crate::gui::controls::Button::new(&crate::gui::xml::ldb_text(label));
            b.toggle = true;
            let id = tree.add(Node::new(&format!("school{school}"), Box::new(b)));
            tree.add_child(selector, id);
            buttons.push((id, school));
        }
        tree.add_child(root, selector);
        SELECTOR.with(|c| c.set(Some(selector)));
        let list = crate::gui::multilist::create_grid(&mut tree, "NanoListView", -1, 6);
        crate::gui::multilist::set_grid(&mut tree, list, |g| g.set_icon_size(0));
        tree.get_mut(list).borders = crate::gui::geom::Rect::new(3.0, 3.0, 3.0, 3.0);
        // (the list mode's columns, sorted by name: `SetListSortColumn(1, 0)`)
        for &(id, label, own, width, flags) in COLUMNS {
            crate::gui::multilist::add_column(&mut tree, list, id, &crate::gui::xml::ldb_named(10000, label, own), width, flags);
        }
        crate::gui::multilist::set_sort(&mut tree, list, 1, 0);
        tree.add_child(root, list);
        (tree, root, list, buttons)
    }

    /// Lays the school buttons out as `SchoolSelector_c` does (FUN_100d6051, run on its resize FUN_100d7244), at the
    /// selector's width as last laid out: each button the size it was given (its preferred size less 8 by 2, FUN_100d6df0)
    /// at its place from [`flow`], and the selector as tall as the rows. (Its width asked is the widest button's, not
    /// the widest row's as the original's preferred size: the rows would then hold the window from ever narrowing.)
    fn arrange(&mut self) {
        if self.selector.is_none() {
            self.selector = SELECTOR.with(|c| c.get());
        }
        let Some(selector) = self.selector else { return };
        let Some((tree, _, _, buttons)) = self.views.as_mut() else { return };
        let sizes: Vec<(f32, f32)> = buttons
            .iter()
            .map(|&(b, _)| {
                let p = tree.preferred(b, false);
                (p.x - 8.0, p.y - 2.0)
            })
            .collect();
        let width = tree.get(selector).frame.width();
        // (not laid out yet: one row)
        let width = if width > 0.0 { width } else { sizes.iter().map(|s| s.0 + 6.0).sum::<f32>() + 3.0 };
        let (places, extent) = flow(&sizes, width);
        for (k, &(b, _)) in buttons.iter().enumerate() {
            let ((x, y), (w, h)) = (places[k], sizes[k]);
            tree.get_mut(b).frame = crate::gui::geom::Rect::new(x, y, x + w, y + h);
        }
        let widest = sizes.iter().fold(-1.0f32, |m, s| m.max(s.0));
        let min = crate::gui::geom::Point::new(widest, extent.1);
        if tree.get(selector).min_size != min {
            tree.get_mut(selector).min_size = min;
            tree.relayout = true;
        }
    }

    /// Shows a school's list (a preview's choice; the hidden list is [`HIDDEN`]).
    pub fn select(&mut self, school: usize) {
        self.school = Some(school.min(HIDDEN));
    }

    /// Shows the window; returns the program to cast (a click).
    pub fn show(&mut self, ctx: &egui::Context, programs: &[Program], palette: &Palette) -> Option<hotbar::Action> {
        let mut cast = None;
        if self.views.is_none() {
            self.views = Some(Self::build(ctx));
        }
        let school = *self.school.get_or_insert_with(|| crate::layout::tab("NanoViewSchool").filter(|s| *s <= HIDDEN).unwrap_or(5));
        // (the kept choices as numbers: list mode; the school's grid's arranging, 0 for none, else one more than twice its
        // column and the order)
        let in_list = *self.list.get_or_insert_with(|| crate::layout::tab("NanoViewConfig") == Some(1));
        let arranged = *self.arranged.entry(school).or_insert_with(|| crate::layout::tab(&format!("NanoViewArrange{school}")).and_then(|v| v.checked_sub(1)).map(|v| ((v / 2) as i32, (v % 2) as i32)));
        let hand = arranged.is_none() && !in_list;
        // (the program in hand gone, dropped elsewhere or let go; the one a drop changed cells with taken in hand now)
        if !egui::DragAndDrop::has_payload_of_type::<hotbar::Action>(ctx) {
            self.dragging = None;
        }
        if let Some(id) = self.in_hand.take()
            && let Some(p) = programs.iter().find(|p| p.id == id)
        {
            egui::DragAndDrop::set_payload(ctx, hotbar::Action::Nano { id: p.id, name: p.name.clone(), icon: p.icon.as_ref().map(|i| i.id) });
            self.dragging = Some(id);
        }
        let holding = self.dragging.is_some();
        let hidden = self.hidden.get_or_insert_with(load_hidden).clone();
        // (the school buttons in rows as wide as the selector; the grid takes as many columns as its width holds)
        self.arrange();
        let textures = &mut self.textures;
        let (tree, root, list, buttons) = self.views.as_mut()?;
        let (root, list) = (*root, *list);
        // (the school's button down, the others up; the school's programs in its grid)
        for &(b, s) in buttons.iter() {
            if let Some(button) = tree.control_mut::<crate::gui::controls::Button>(b) {
                button.on = s == school;
            }
        }
        crate::gui::multilist::set_list_mode(tree, list, in_list);
        if !in_list {
            crate::gui::multilist::set_grid(tree, list, |g| g.auto_arrange = !hand);
        }
        // (the grid in its own order; the list in the one its header was last pressed for, kept with the widths)
        self.keeper.before("NanoViewConfig", tree, list, (!in_list).then(|| arranged.unwrap_or((0, 0))));
        // (placed by hand: each program at its kept cell, counted along the rows the grid is as wide as; before the
        // programs have come nothing is forgotten)
        let key = (crate::gui::iteminfo::NANO_IDENTITY, school as u32);
        // (new programs wait for the grid's first layout in its window, and the grid takes that layout's width first:
        // until 2027-01-02 the programs there at the window's first frame were placed along the eight columns the
        // grid is made with, and stood eight to a row in a docked window five wide, a bar under them)
        let laid = crate::gui::multilist::grid_measure(tree, list).is_some();
        if laid {
            crate::gui::multilist::update(tree, list);
        }
        let columns = crate::gui::multilist::grid_columns(tree, list).unwrap_or(6).max(1);
        let listed: Vec<u32> = programs.iter().filter(|p| shown(p, school, &hidden)).map(|p| p.id).collect();
        let placed = if programs.is_empty() || !laid { crate::places::remembered(key) } else { crate::places::arrange_listed(key, &listed, columns) };
        let rows: Vec<crate::gui::multilist::Item> = programs
            .iter()
            .filter(|p| shown(p, school, &hidden))
            .map(|p| {
                use crate::gui::multilist::CellView;
                let c = p.columns;
                // (the whole time in hundredths of a second, as the column writes it)
                let values: [(i32, i64); 7] = [(9, c.nano_cost.into()), (10, c.ncu.into()), (13, (p.time_ms / 10).into()), (11, 0), (5, c.range.into()), (6, c.attack_delay.into()), (7, c.recharge_delay.into())];
                let mut cells = vec![(1, CellView::Text(p.name.clone())), (16, CellView::Text(strain_name(p.strain)))];
                // (FUN_1003dee6: the stacking line sorts by the strain, then the place in it)
                let mut keys = vec![(1, p.name.to_lowercase()), (16, format!("{:010}{:05}", p.strain, p.stacking & 0xffff))];
                for (column, value) in values {
                    cells.push((column, CellView::Text(crate::ncu::column_text(column, value))));
                    keys.push((column, format!("{value:012}")));
                }
                (p, cells, keys)
            })
            .map(|(p, cells, keys)| crate::gui::multilist::Item {
                id: p.id as i64,
                icon: p.icon.as_ref().map(|icon| textures.entry(icon.id).or_insert_with(|| ctx.load_texture(format!("program-icon-{}", icon.id), egui::ColorImage::from_rgba_unmultiplied([icon.width, icon.height], &icon.rgba), egui::TextureOptions::LINEAR)).id()),
                cells,
                keys,
                // (no program runs while one is cast or recharges: faded for the time left)
                left: crate::actions::lock_share(crate::actions::nano_lock_left(p.id)),
                timer: crate::actions::timer_text(crate::actions::nano_lock_left(p.id)),
                pos: placed.get(&p.id).copied(),
                ..Default::default()
            })
            .collect();
        // (the same programs at the same cells, in whatever order the view has sorted them: nothing to do)
        let ids = |items: &[crate::gui::multilist::Item]| {
            let mut ids: Vec<(i64, Option<(usize, usize)>)> = items.iter().map(|i| (i.id, i.pos)).collect();
            ids.sort_unstable();
            ids
        };
        if ids(crate::gui::multilist::items(tree, list)) != ids(&rows) {
            crate::gui::multilist::set_items(tree, list, rows);
        } else {
            // (the same programs: their locks as they stand this frame)
            let states: std::collections::HashMap<i64, (Option<f32>, String)> = rows.into_iter().map(|r| (r.id, (r.left, r.timer))).collect();
            if crate::gui::multilist::set_lock_states(tree, list, |id| states.get(&id).cloned().unwrap_or((None, String::new()))) {
                ctx.request_repaint_after(std::time::Duration::from_millis(250));
            }
        }
        crate::gui::multilist::update(tree, list);
        // (the window as tall as it is made, in whole rows, its grid scrolled (`gridfit.rs`, `Rule::Scrolled`): `ROWS`
        // of slots at least, another for each the school's programs need, where they stand; docked, its rollup page
        // is sized by its grip, as the original's. Until 2027-01-02 the window and the page were as tall as all the
        // programs' rows.)
        let docked = crate::rollup::docked("Nano programs");
        let limits = if in_list {
            None
        } else {
            let reached = listed.iter().filter_map(|id| placed.get(id)).map(|cell| cell.1 + 1).max().unwrap_or(0);
            crate::gui::multilist::set_fill_rows(tree, list, ROWS.max(if hand { reached } else { 0 }));
            let room = if docked { crate::rollup::page_room(ctx) } else { ctx.content_rect().height() };
            let limits = crate::gridfit::limits(ctx, "Nano programs", crate::gridfit::Rule::Scrolled { least: ROWS }, room);
            // (docked: the page let go comes to whole rows too)
            if docked && let Some(l) = limits.filter(|l| l.min.y == l.max.y) {
                crate::rollup::snap("Nano programs", l.min.y);
            }
            limits.filter(|_| !docked)
        };
        let skin = crate::skin::skin(ctx);
        let mut open = self.open;
        let mut hovered = None;
        let mut over = None;
        let mut dropped_on = None;
        let title = crate::gui::xml::ldb_text("#10000:346191");
        let (start_at, start_size) = self.start.unwrap_or((egui::pos2(220.0, 90.0), egui::vec2(300.0, 300.0)));
        let shown = crate::chrome::window(ctx, palette, "Nano programs", &title, &mut open, |w| crate::gridfit::apply(w.default_pos(crate::layout::pos("Nano programs", start_at)).default_size(start_size).resizable(true), limits), |ui| {
            let area = ui.max_rect();
            let response = crate::gui::host::show(ui, tree, root, skin.as_deref(), palette);
            if let Some(at) = ui.input(|i| i.pointer.hover_pos()) {
                hovered = crate::gui::multilist::item_at(tree, list, response.rect.min, at).map(|id| id as u32);
                over = area.contains(at).then_some(at);
            }
            // (the cell a program in hand is let go on)
            if holding
                && ui.input(|i| i.pointer.any_released())
                && let Some(at) = ui.input(|i| i.pointer.interact_pos()).filter(|at| area.contains(*at))
            {
                dropped_on = crate::gui::multilist::cell_at(tree, list, response.rect.min, at);
            }
        });
        crate::gridfit::note(ctx, "Nano programs", shown.as_ref().map(|s| s.response.rect.size()), crate::gui::multilist::grid_measure(tree, list));
        // (FUN_100d4514: a program of this grid let go on one of its cells, in a grid placed by hand: into an empty cell;
        // on another program the two change cells and the other is in hand next; on itself nothing)
        if hand
            && let (Some(from), Some(cell)) = (self.dragging, dropped_on)
            && placed.contains_key(&from)
        {
            match crate::places::at(&placed, cell) {
                Some(other) if other == from => {}
                Some(other) => {
                    crate::places::exchange(key, from, other);
                    self.in_hand = Some(other);
                }
                None => crate::places::put(key, from, cell),
            }
        }
        if ctx.input(|i| i.pointer.any_released()) {
            self.dragging = None;
        }
        let program = |id: i64| programs.iter().find(|p| p.id as i64 == id);
        let action = |p: &Program| hotbar::Action::Nano { id: p.id, name: p.name.clone(), icon: p.icon.as_ref().map(|i| i.id) };
        // (a program is taken up by the button held on it, not by a press that moves: `multilist::hold_to_pick`)
        crate::gui::multilist::hold_to_pick(tree, list);
        let events = crate::gui::multilist::take_events(tree);
        self.keeper.after("NanoViewConfig", tree, list, in_list);
        for (_, event) in events {
            match event {
                crate::gui::multilist::ItemEvent::Clicked(id, clicks) => {
                    // (a click casts: the list is not selectable, so FUN_1004141b's left click is the use signal -> FUN_100d44cd;
                    // not the click that lets a program in hand go)
                    // (with Shift it is the qualifier signal instead, FUN_100d42ab: the program's info, and no cast)
                    let _ = clicks;
                    if !holding
                        && let Some(p) = program(id)
                    {
                        if ctx.input(|i| i.modifiers.shift) {
                            self.infos.extend(hotbar::info_url(&action(p), |_| None));
                        } else {
                            cast = Some(action(p));
                        }
                    }
                }
                // (dragged out: onto a hotbar)
                crate::gui::multilist::ItemEvent::Dragged(id) => {
                    if let Some(p) = program(id) {
                        self.dragging = Some(p.id);
                        egui::DragAndDrop::set_payload(ctx, action(p));
                    }
                }
            }
        }
        // (a school's button pressed shows its grid)
        for (id, signal) in std::mem::take(&mut tree.signals) {
            if matches!(signal, crate::gui::host::Signal::Clicked | crate::gui::host::Signal::Toggled(_))
                && let Some(&(_, s)) = buttons.iter().find(|b| b.0 == id)
            {
                self.school = Some(s);
                crate::layout::set_tab("NanoViewSchool", s);
            }
        }
        // the right button: over a program its menu (FUN_100d49a0), elsewhere nothing (the list's FUN_10041aa4; until
        // 2026-11-25 the window's menu, FUN_100d4f90, opened there). The window's menu is the frame's menu button's
        // (WndBorder's `SlotIconMenuOpening` 0x1015b34f), with "Close Window" after it, as the inventory's
        let text = |name: &str, own: &str| crate::gui::xml::ldb_named(10000, name, own);
        let labels: Vec<(i32, String)> = crate::gui::multilist::columns(tree, list).into_iter().map(|c| (c.id, c.label)).collect();
        let right = over.filter(|_| hovered.is_some() && ctx.input(|i| i.pointer.secondary_clicked()));
        let framed = crate::chrome::frame_menu("Nano programs").filter(|_| right.is_none());
        if let Some(at) = right.or(framed) {
            use crate::gui::popup::Entry;
            // (the keys of the menu's entries, a sub-menu's under its entry's place)
            let (mut keys, mut entries): (Vec<Vec<String>>, Vec<Entry>) = match hovered.filter(|_| framed.is_none()) {
                Some(id) => (
                    vec![vec![format!("look:{id}")], vec![format!("{}:{id}", if school == HIDDEN { "unhide" } else { "hide" })]],
                    vec![Entry::text(text("LookAtNano", "Look at"), true), Entry::text(if school == HIDDEN { text("UnHideNano", "Show again") } else { text("HideNano", "Hide") }, true)],
                ),
                None => {
                    // (FUN_100d4f90: List Mode, Show Hidden, and Auto Arrange with its sub-menu (FUN_10041637(1)), dead in
                    // list mode)
                    let (arrange_keys, arrange) = arrange_menu(&labels, arranged, true);
                    (
                        vec![vec!["list".to_string()], vec!["hidden".to_string()], arrange_keys],
                        vec![Entry::marked(text("ListMode", "As a list"), true, in_list), Entry::text(text("ShowHidden", "Show the hidden ones"), true), Entry::submenu(text("AutoArrange", "Order"), !in_list, arrange)],
                    )
                }
            };
            if framed.is_some() {
                keys.push(vec!["close".to_string()]);
                entries.push(Entry::text(crate::chrome::close_entry(), true));
            }
            self.popup = Some(crate::chrome::menu_of(ctx, at, entries));
            self.menu = Some(keys);
        }
        if let Some(crate::chrome::Picked::Entry(path)) = crate::chrome::menu_path(ctx, palette, "program-menu", &mut self.popup)
            && let Some(keys) = self.menu.take()
            && let Some(key) = keys.get(path[0]).and_then(|k| k.get(path.get(1).copied().unwrap_or(0)))
        {
            let (word, value) = key.split_once(':').unwrap_or((key.as_str(), ""));
            let number = value.parse::<u32>().unwrap_or(0);
            match word {
                "look" => self.infos.push(format!("itemid://{}/{}", crate::gui::iteminfo::NANO_IDENTITY, number)),
                "hide" | "unhide" => {
                    let hidden = self.hidden.get_or_insert_with(BTreeSet::new);
                    if word == "hide" {
                        hidden.insert(number);
                    } else {
                        hidden.remove(&number);
                    }
                    save_hidden(hidden);
                }
                "list" => {
                    self.list = Some(!in_list);
                    crate::layout::set_tab("NanoViewConfig", usize::from(!in_list));
                }
                "hidden" => self.school = Some(HIDDEN),
                "close" => crate::chrome::close_next("Nano programs"),
                "none" | "by" | "ascending" => {
                    if let Some(new) = crate::loot::arrange_choice(key, arranged) {
                        // (`SetAutoArrange(false)`: each program stays in the cell the arranging had it in)
                        if new.is_none() {
                            let order = crate::gui::multilist::order(tree, list);
                            crate::places::replace((crate::gui::iteminfo::NANO_IDENTITY, school as u32), order.into_iter().enumerate().map(|(k, id)| (id as u32, (k % columns, k / columns))).collect());
                        }
                        self.arranged.insert(school, new);
                        crate::layout::set_tab(&format!("NanoViewArrange{school}"), new.map_or(0, |s| 1 + (s.0 * 2 + s.1) as usize));
                    }
                }
                _ => {}
            }
        }
        if self.popup.is_none() {
            self.menu = None;
        }
        // (a program's tip: the item lists' own, FUN_10042193 over a nano's identity: its name in its rarity's colour
        // and its page as a tip has it, `iteminfo::nano_tip`. Until 2026-11-25 a tip of this client's layout: the
        // name, "NCU n", 420 characters of the description and a list of what it changes (NAN-059).)
        {
            let tipped = hovered.filter(|_| self.popup.is_none()).and_then(|id| program(id as i64));
            let (title, text) = tipped.map_or_else(Default::default, |p| {
                crate::net::item_db().and_then(|db| crate::gear::with_reader(|stats| crate::gui::iteminfo::nano_tip(&db, p.id, stats))).unwrap_or_else(|| (p.name.clone(), String::new()))
            });
            let source = egui::Id::unique("program-tip");
            crate::gui::tooltip::show(ctx, palette, source, tipped.map(|p| source.with(p.id)), &title, &text);
        }
        self.open = open;
        cast
    }
}

#[cfg(test)]
mod tests {
    /// WIN-016: `SchoolSelector_c` (FUN_100d6051) wraps a button that would come within 3 of the width and spreads each
    /// row over the width.
    #[test]
    fn school_buttons_flow_in_rows_as_wide_as_the_selector() {
        let sizes = [(50.0, 20.0), (50.0, 20.0), (50.0, 20.0)];
        // (two fit in 120: 0..50, 56..106; the third would reach 162+3)
        let (places, extent) = super::flow(&sizes, 120.0);
        // (the first row ends at 107: 13 left, 6.5 a button: moved by 3 and 9)
        assert_eq!(places[0], (3.0, 0.0));
        assert_eq!(places[1], (65.0, 0.0));
        // (the second row: 25 down; 120 less 51 is 69 for one button: moved by 34)
        assert_eq!(places[2], (34.0, 25.0));
        assert_eq!(extent, (106.0, 45.0));
        // (wide enough for all three in a row)
        let (places, _) = super::flow(&sizes, 200.0);
        assert!(places.iter().all(|p| p.1 == 0.0));
    }

    use super::*;

    fn program(id: u32, school: usize) -> Program {
        Program { id, name: String::new(), icon: None, school, columns: Default::default(), time_ms: 0, strain: 0, stacking: 0, heal: None }
    }

    #[test]
    fn a_hidden_program_is_in_the_hidden_list_only() {
        let hidden: BTreeSet<u32> = [7].into_iter().collect();
        assert!(shown(&program(5, 2), 2, &hidden) && !shown(&program(5, 2), 3, &hidden) && !shown(&program(5, 2), HIDDEN, &hidden));
        assert!(!shown(&program(7, 2), 2, &hidden) && shown(&program(7, 2), HIDDEN, &hidden));
        // (a program whose own school is the seventh list is there too)
        assert!(shown(&program(9, HIDDEN), HIDDEN, &hidden));
    }

    #[test]
    fn the_arrange_menu_marks_the_grids_order() {
        let labels = vec![(0, String::new()), (1, "Name".to_string()), (10, "NCU Cost".to_string())];
        let (keys, entries) = arrange_menu(&labels, Some((10, 1)), true);
        assert_eq!(keys, ["none", "", "by:0", "by:1", "by:10", "", "ascending"]);
        assert_eq!(entries.iter().map(|e| e.label.as_str()).collect::<Vec<_>>(), ["Don't Auto Arrange", "", "Unsorted", "By Name", "By NCU Cost", "", "Sort Ascending"]);
        // (a separator after the first and before the last, as the original's sub-menu has them)
        assert_eq!(entries.iter().map(|e| e.is_static()).collect::<Vec<_>>(), [false, true, false, false, false, true, false]);
        // (the sort column marked; descending: "Sort Ascending" unmarked)
        assert_eq!(entries.iter().map(|e| e.mark).collect::<Vec<_>>(), [Some(false), None, Some(false), Some(false), Some(true), None, Some(false)]);
        assert!(entries[0].enabled && entries[6].enabled);
        // (unsorted: nothing to turn round)
        assert!(!arrange_menu(&labels, Some((0, 0)), true).1[6].enabled);
        // (NAN-039: placed by hand, "Don't Auto Arrange" marked and no column; "Sort Ascending" dead)
        let (_, hand) = arrange_menu(&labels, None, true);
        assert_eq!(hand.iter().map(|e| e.mark).collect::<Vec<_>>(), [Some(true), None, Some(false), Some(false), Some(false), None, Some(true)]);
        assert!(!hand[6].enabled);
        // (NAN-040: the NCU window's, FUN_10041637(0): no "Don't Auto Arrange", no "Unsorted")
        let (keys, entries) = arrange_menu(&labels, Some((12, 0)), false);
        assert_eq!(keys, ["by:1", "by:10", "", "ascending"]);
        assert_eq!(entries.iter().map(|e| e.label.as_str()).collect::<Vec<_>>(), ["By Name", "By NCU Cost", "", "Sort Ascending"]);
        assert_eq!(entries.iter().map(|e| e.mark).collect::<Vec<_>>(), [Some(false), Some(false), None, Some(true)]);
        // (what the entries make of the order: a column keeps the order, "Don't Auto Arrange" places by hand)
        assert_eq!(crate::loot::arrange_choice("by:1", Some((12, 1))), Some(Some((1, 1))));
        assert_eq!(crate::loot::arrange_choice("ascending", Some((12, 0))), Some(Some((12, 1))));
        assert_eq!(crate::loot::arrange_choice("none", Some((1, 0))), Some(None));
        assert_eq!(crate::loot::arrange_choice("by:0", None), Some(Some((0, 0))));
        // (the columns as the original adds them, the name the one the list starts sorted by)
        assert_eq!(COLUMNS.iter().map(|c| c.0).collect::<Vec<_>>(), [0, 1, 9, 10, 13, 11, 5, 6, 7, 16]);
    }

    /// NAN-039: a program keeps its cell; a new one takes the first free cell in the list's order (FUN_100d48a9,
    /// `GetFirstFreePos`); one no longer listed lets its cell go.
    #[test]
    fn programs_keep_their_cells_and_new_ones_take_the_first_free() {
        let mut cells: crate::places::Cells = [(30, (0, 0)), (10, (2, 0)), (99, (1, 0))].into_iter().collect();
        crate::places::fill_listed(&mut cells, &[50, 10, 30, 40], 3);
        assert_eq!(cells, [(30, (0, 0)), (10, (2, 0)), (50, (1, 0)), (40, (0, 1))].into_iter().collect());
        // (a drop on another program: the two change cells; on an empty cell: moved there)
        crate::places::swap(&mut cells, 50, 40);
        assert_eq!((cells[&50], cells[&40]), ((0, 1), (1, 0)));
        crate::places::move_to(&mut cells, 30, (1, 2));
        assert_eq!(crate::places::at(&cells, (1, 2)), Some(30));
        assert_eq!(crate::places::at(&cells, (0, 0)), None);
    }

    #[test]
    fn schools_are_the_stat_less_one() {
        assert_eq!(school(Some(1)), 0);
        assert_eq!(school(Some(7)), 6);
        assert_eq!(school(Some(0)), 5);
        assert_eq!(school(None), 5);
    }
}
