//! `MultiListView_c` in its list mode (`SetLayoutMode(1)`), as the mail window and the other list windows build it: a
//! column header (`ColumnHeaderView_c`) over a `ScrollView_c` of the rows.
//!
//! The columns (`AddColumn` 0x10137983: an id, a label, a width and flags; 1 hidden, 2 resizable, 4 movable, 8 sortable)
//! sit side by side, each `width + 1 + 5` after the last (the spacing `+0x1a0` is `Point(5, 3)`), so the rows are
//! `sum - 6` wide (`+0x260`). The header (`FUN_1013a6bd`) has a `ColumnHeaderButton_c` per shown column (FUN_10139c17: a
//! `BorderView_c` of `GFX_GUI_PROGRESS01_*` round a font-5 label 3 in), `width + 5` wide, and an empty one after them.
//! Pressing a label and letting go on it selects its column (`ColumnHeaderView_c` FUN_1013b23f / FUN_1013abef:
//! `SlotColumnSelected` 0x10137548 sorts by it, again the other way round); pressing within 2 of a resizable label's
//! right edge (or of the next one's left) drags its width (FUN_1013ad6a: `SetColumnWidth` 0x101359b6, no less than 5),
//! and a double click there fits it (`ResizeColumnToFit`). Dragging a label to swap columns is not done here.
//!
//! The rows (`UpdateItemPositions` 0x10136434) are the item's height (`MailListItem_c`: 15) plus 1 plus the spacing's 3
//! apart; each is a `StringListColView_c` (FUN_100f21bb) of its cells at the columns' places (FUN_100f2097): a picture,
//! or font-5 text 2 in (FUN_100f2271). A selected row is filled with 0x88aadd behind its cells (FUN_100f1f68). A click on
//! a row (`MouseDown` 0x10133c3f / `MouseUp` 0x10133d04) is told to the window with its click count, which selects it
//! (single selection, flag 0x40: `ItemSelectionStateChanged` 0x10134846 drops the others).

use std::cell::Cell as Shared;
use std::time::Instant;

use super::font::{FontId, Measure};
use super::geom::Point;
use super::host::{Mouse, Paint, Signal};
use super::scroll::{ScrollChild, ScrollView};
use super::view::{Control, Id, Layout, Node, Tree};

/// The spacing between columns and between rows (`+0x1a0`).
const SPACE: Point = Point { x: 5.0, y: 3.0 };
/// A row's height (`MailListItem_c`'s FUN_101041c8).
pub const ROW_HEIGHT: f32 = 15.0;
/// How near a label's edge a press resizes (`_DAT_101a8b98`).
const EDGE: f32 = 2.0;
/// The selected row's fill (FUN_100f1f68).
const SELECTED: u32 = 0x88aadd;

pub const HIDDEN: u32 = 1;
pub const RESIZABLE: u32 = 2;
pub const MOVABLE: u32 = 4;
pub const SORTABLE: u32 = 8;

#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    pub id: i32,
    pub label: String,
    pub width: f32,
    pub flags: u32,
}

/// What a row shows in a column.
#[derive(Clone, Debug, PartialEq)]
pub enum CellView {
    Text(String),
    /// A skin picture, centred.
    Picture(String),
    /// Text in a colour of its own (0xrrggbb): a cell whose text the original writes with a `<font color>`.
    Tinted(String, u32),
}

/// A row (`MultiListViewItem_c`): its id (`GetID`), its cells by column id and what it sorts by in each; in a grid, its
/// icon and stack count (`InventoryListViewItem_c`'s `ItemIconView_c`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    pub id: i64,
    pub cells: Vec<(i32, CellView)>,
    pub keys: Vec<(i32, String)>,
    pub icon: Option<egui::TextureId>,
    pub count: u32,
    /// In a grid that is not auto arranged, the item's cell (column, row): `AddItem`'s grid position.
    pub pos: Option<(usize, usize)>,
    /// A running nano's time left as a share of its whole: the icon's part past it is faded (`ItemIconView_c`
    /// FUN_1003f9ea, `+0x174`).
    pub left: Option<f32>,
    /// The icon is a running nano's effect picture, its own colours in the left half and greyed in the right (an
    /// NCU list's item, kind 5: FUN_1004043d clones the surface into `+0x134`). FUN_1003f9ea then draws the left half
    /// over the share of time left and the right half's matching part over the rest, never the whole picture.
    pub halves: bool,
    /// The time left written over the icon (`IconTimerText`, GUI FUN_1003f8c2: "%2ds" up to a minute, else "%2dm"),
    /// empty when there is none; the icon view writes it centred in yellow (FUN_1003f9ea).
    pub timer: String,
    /// The row's text colour (`MultiListViewItem_c` +0x68, 0xrrggbb) when it is not the default.
    pub colour: Option<u32>,
    /// An item's rarity (stat 688; nought for an item without the stat): the row's text is in the rarity's colour,
    /// by its name in the skin's `TextColors.xml` (an item list's row, `InventoryListViewItem_c` FUN_1003dee6, sets
    /// `+0x68` from `N3Msg_GetRarityColor`: quest items blue, ordinary ones white, those without the stat yellow).
    /// None for a row that is not an item's.
    pub rarity: Option<u8>,
}

impl Item {
    fn cell(&self, column: i32) -> Option<&CellView> {
        self.cells.iter().find(|(c, _)| *c == column).map(|(_, v)| v)
    }
    fn key(&self, column: i32) -> &str {
        self.keys.iter().find(|(c, _)| *c == column).map_or("", |(_, k)| k.as_str())
    }
}

/// Where an effect picture's two parts go in `at` and what of the picture each shows (FUN_1003f9ea with `+0x134`):
/// the coloured left half squeezed into the share of time left, then the grey right half from the matching point on.
/// The time gone is the grey part's width; a full share is the coloured half alone.
pub fn halves(at: egui::Rect, left: f32) -> [(egui::Rect, egui::Rect); 2] {
    let left = left.clamp(0.0, 1.0);
    let split = at.left() + at.width() * left;
    [
        (egui::Rect::from_min_max(at.min, egui::pos2(split, at.bottom())), egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(left * 0.5, 1.0))),
        (egui::Rect::from_min_max(egui::pos2(split, at.top()), at.max), egui::Rect::from_min_max(egui::pos2(0.5 + left * 0.5, 0.0), egui::pos2(1.0, 1.0))),
    ]
}

fn shown(columns: &[Column]) -> impl Iterator<Item = &Column> {
    columns.iter().filter(|c| c.flags & HIDDEN == 0)
}

/// Where each shown column starts (`FUN_100f2097`), and the rows' width (`+0x260`).
fn places(columns: &[Column]) -> (Vec<(i32, f32, f32)>, f32) {
    let mut x = 0.0;
    let mut out = Vec::new();
    for c in shown(columns) {
        out.push((c.id, x, c.width));
        x += c.width + 1.0 + SPACE.x;
    }
    (out, x - 1.0 - SPACE.x)
}

/// The grid mode's cells (`LayoutMode_e` 0, the `IconSize_e` 1 of the item windows): 47 by 47 (`+0x180`), 10 apart
/// (`+0x188`, kept as it is with feature flag 0x10), 6 in from the edges (`+0x170`), so one every 58 (`+0x198`: the cell, the
/// spacing and 1). With feature flag 4 (auto arrange) the items fill the cells in their order, as many columns as the width
/// holds (`RecalcCellCount` 0x10134ad2: `width / 58`, at least 1). Each cell up to the most the container holds
/// (`SetMaxItemCount`: the inventory 30, a backpack 21, the bank 102) shows its slot picture (`UpdateBackgroundSurfaces`
/// 0x101340ff: `GFX_GUI_MULTILISTVIEW_SLOT_48_CLOSED`, centred on the cell), and an item its icon over the cell, its stack
/// count in yellow small text at the top right when above 1 (`ItemIconView_c` FUN_10040574: `<font color=yellow>%u</font>`,
/// font 7) and, selected, `GFX_GUI_SELECTED_ICON` over it (FUN_10040d0b).
pub mod grid {
    pub const CELL: f32 = 47.0;
    pub const SPACING: f32 = 10.0;
    pub const BORDER: f32 = 6.0;
    pub const STEP: f32 = CELL + SPACING + 1.0;
    pub const SLOT: &str = "GFX_GUI_MULTILISTVIEW_SLOT_48_CLOSED";
    /// A labelled cell's slot (`UpdateBackgroundSurfaces` with grid labels: 0x11e).
    pub const SLOT_OPEN: &str = "GFX_GUI_MULTILISTVIEW_SLOT_48_OPEN";
    pub const SELECTED: &str = "GFX_GUI_SELECTED_ICON";

    /// The columns a width holds.
    #[cfg(test)]
    pub fn columns(width: f32) -> usize {
        ((width / STEP).floor() as usize).max(1)
    }

    /// A cell's top left (`GridPosToViewPos` 0x101330b7, auto arranged).
    #[cfg(test)]
    pub fn place(k: usize, columns: usize) -> (f32, f32) {
        (BORDER + (k % columns) as f32 * STEP, BORDER + (k / columns) as f32 * STEP)
    }

    /// The size of `cells` cells in `columns` columns (`CellCountToPreferredSize` 0x101332b8).
    pub fn size(cells: usize, columns: usize) -> (f32, f32) {
        let rows = cells.max(1).div_ceil(columns);
        (2.0 * BORDER + columns as f32 * STEP - 1.0 - SPACING, 2.0 * BORDER + rows as f32 * STEP - 1.0 - SPACING)
    }
}

/// Grid mode: the width the cells are laid out in (the scroll view's, set by [`update`]), the most items it holds (`+0x234`,
/// -1 for no limit), and what the wear view sets: the spacing (`SetGridIconSpacing`, 10 by 10 by default), a fixed number
/// of columns (`SetViewCellCounts`), the cells' labels (`SetGridLabel` 0x101361d9: font-5 text centred on the cell, white
/// over the icons while `labels_on_top`, else 0xc0c0c0 under them), whether items fill the cells in order (feature flag 4)
/// or sit at their own cells, and a picture under the cells (`SetBackgroundBitmap` 0x1013313a, at the top left).
#[derive(Clone, Debug, PartialEq)]
pub struct GridMode {
    pub width: f32,
    pub max_items: i32,
    pub spacing: (f32, f32),
    pub columns: Option<usize>,
    pub labels: Vec<((usize, usize), String)>,
    pub labels_on_top: bool,
    pub auto_arrange: bool,
    pub background: Option<String>,
    /// The cells' size and slot picture (`SetGridIconSize`: 0 31x31 `SLOT_32`, 1 47x47 `SLOT_48`, 2 39x23 `SLOT_40X24`,
    /// 3 19x11 `SLOT_20X12`).
    pub cell: (f32, f32),
    pub slot: String,
    /// How much larger than their own size the cells, the room between them and the pictures are drawn (1 as the
    /// original has them). This client's own, for the wear view: the original's cells keep their size and its wear
    /// window is exactly as wide as three of them, while here the window is as wide as its tabs or its rollup page, and
    /// the user asked for the squares to fill it (2026-11-11).
    pub scale: f32,
    /// The columns the items' own cells reach (`RecalcUsedSlotExtents` 0x10134009, `+0x2c8`): without auto arrange the
    /// grid is no narrower (`RecalcVirtualSize` 0x10134944), so a cell keeps its column in a narrower window.
    pub used_columns: usize,
    /// The rows they reach (`+0x2cc`): with a most number of items they decide how many columns the slots may stand
    /// in ([`virtual_cells`]).
    pub used_rows: usize,
    /// The rows of the view whose every cell shows its slot, items in them or not. A grid without a most
    /// (`max_items` -1) has a slot in every cell its view shows (`UpdateBackgroundSurfaces` 0x101340ff: the rows in
    /// view times the columns); only the pet window's lists ask for it here so far (one row), the other grids
    /// show their items' cells only.
    pub fill_rows: usize,
    /// The first column the border in from the left, as the original has it (`GridPosToViewPos`), where this
    /// client stands the columns in the middle of the width ([`GridMode::left`]).
    pub left_edge: bool,
}

/// The columns and rows of a grid that holds at most `most` items standing in cells of their own, in a view
/// `view_cols` wide, its items' cells reaching `used` columns and rows: `MultiListView_c::RecalcVirtualSize`
/// 0x10134944 as `FrameSized` 0x101363c5 calls it (`+0x2d0`, `+0x2d4`).
///
/// The columns come from the rows in use, not from the view: `most / used rows` (all of them in a row while no
/// item stands anywhere), and no fewer than the items' columns. A bag of 21 whose items go down six rows is three
/// columns of slots however wide its window; with items in its first two rows only it may be ten. The rows are
/// what `most` takes in the columns the view shows of those, and no fewer than the items' rows.
///
/// (The original reckons this a second way when an item is added, moved or taken out: the view's columns then
/// count even past `most / used rows`, until the window is next sized; that leaves items in a last row with no
/// slots under them, and is not followed here.)
pub fn virtual_cells(most: usize, view_cols: usize, used: (usize, usize)) -> (usize, usize) {
    let fit = most.checked_div(used.1).unwrap_or(most);
    let across = fit.min(view_cols.max(1)).max(used.0).max(1);
    (fit.max(used.0).max(1), most.div_ceil(across).max(used.1))
}

impl GridMode {
    pub fn new(max_items: i32, columns: usize) -> GridMode {
        GridMode { width: columns as f32 * grid::STEP + 2.0 * grid::BORDER, max_items, spacing: (grid::SPACING, grid::SPACING), columns: None, labels: Vec::new(), labels_on_top: true, auto_arrange: true, background: None, cell: (grid::CELL, grid::CELL), slot: grid::SLOT.to_string(), scale: 1.0, used_columns: 0, used_rows: 0, fill_rows: 0, left_edge: false }
    }

    /// `SetGridIconSize`.
    pub fn set_icon_size(&mut self, size: u8) {
        let (cell, slot) = match size {
            0 => ((31.0, 31.0), "GFX_GUI_MULTILISTVIEW_SLOT_32_CLOSED"),
            2 => ((39.0, 23.0), "GFX_GUI_MULTILISTVIEW_SLOT_40X24"),
            3 => ((19.0, 11.0), "GFX_GUI_MULTILISTVIEW_SLOT_20X12"),
            _ => ((grid::CELL, grid::CELL), grid::SLOT),
        };
        self.cell = cell;
        self.slot = slot.to_string();
    }
    /// One cell to the next (`+0x198`: the cell, the spacing and 1).
    fn step(&self) -> (f32, f32) {
        (((self.cell.0 + self.spacing.0 + 1.0) * self.scale).floor(), ((self.cell.1 + self.spacing.1 + 1.0) * self.scale).floor())
    }
    /// The edge round the cells, and a cell's size, as drawn: whole pixels (grown cells would else stand between
    /// pixels, and a size a hair over its room brings the scroll bars out).
    fn border(&self) -> f32 {
        (grid::BORDER * self.scale).floor()
    }
    fn cell_px(&self) -> (f32, f32) {
        ((self.cell.0 * self.scale).floor(), (self.cell.1 * self.scale).floor())
    }
    /// The columns the view's width holds (`RecalcCellCount` 0x10134ad2, `+0x23c`), or the fixed number.
    fn view_cols(&self) -> usize {
        self.columns.unwrap_or_else(|| ((self.width / self.step().0).floor() as usize).max(1))
    }
    /// The grid's columns: the view's, and without auto arrange no fewer than the items' own cells reach, nor (with
    /// a most number of items) more than the slots stand in ([`virtual_cells`]): `UpdateBackgroundSurfaces`
    /// 0x101340ff lays the slots along the columns in view, up to the grid's own (`+0x2d0`).
    fn cols(&self) -> usize {
        if self.columns.is_some() || self.auto_arrange {
            return self.view_cols();
        }
        let wide = self.view_cols().max(self.used_columns);
        self.placed_cells().map_or(wide, |(cols, _)| wide.min(cols))
    }
    /// The columns and rows of a grid whose items stand in cells of their own and which holds no more than so many
    /// ([`virtual_cells`]); none for a grid that arranges its items, has a fixed number of columns or no most.
    fn placed_cells(&self) -> Option<(usize, usize)> {
        if self.columns.is_some() || self.auto_arrange {
            return None;
        }
        let most = usize::try_from(self.max_items).ok()?;
        Some(virtual_cells(most, self.view_cols(), (self.used_columns, self.used_rows)))
    }
    /// Where the first column starts. The original puts it `BORDER` in from the left whatever the width
    /// (`GridPosToViewPos`), which leaves what the width holds beyond whole columns at the right: up to a cell's worth of
    /// empty edge on one side only (the user, 2026-11-11: too much padding at the right of the inventory and the bags).
    /// Here the columns that fill a width by themselves stand in its middle; this client's own.
    fn left(&self) -> f32 {
        if self.columns.is_some() || self.left_edge {
            return self.border();
        }
        let across = self.cols() as f32 * self.step().0 - (self.step().0 - self.cell_px().0);
        ((self.width - across) * 0.5).floor().max(self.border())
    }
    /// The size of so many cells across and down, the edge round them included (`CellCountToPreferredSize`
    /// 0x101332b8).
    pub fn cells_size(&self, (x, y): (usize, usize)) -> Point {
        let (sx, sy) = self.step();
        let (cw, ch) = self.cell_px();
        Point::new(2.0 * self.border() + x as f32 * sx - (sx - cw), 2.0 * self.border() + y as f32 * sy - (sy - ch))
    }
    /// A cell's top left.
    fn place(&self, (x, y): (usize, usize)) -> (f32, f32) {
        let (sx, sy) = self.step();
        (self.left() + x as f32 * sx, self.border() + y as f32 * sy)
    }
    /// The cell under a point (`ViewPosToGridPos`): not the spacing beside it.
    fn cell_at(&self, p: Point) -> Option<(usize, usize)> {
        let (sx, sy) = self.step();
        let (cx, cy) = (((p.x - self.left()) / sx).floor(), ((p.y - self.border()) / sy).floor());
        if cx < 0.0 || cy < 0.0 || cx as usize >= self.cols() {
            return None;
        }
        let cell = (cx as usize, cy as usize);
        let (x, y) = self.place(cell);
        (p.x - x < self.cell_px().0 && p.y - y < self.cell_px().1).then_some(cell)
    }
}

/// The rows (the scroll view's client): the items, their order and the selection.
pub struct Rows {
    pub columns: Vec<Column>,
    pub items: Vec<Item>,
    pub selected: Option<i64>,
    /// Grid mode instead of the list.
    pub grid: Option<GridMode>,
    /// The grid's settings while the view is in list mode (`SetLayoutMode`).
    stash: Option<GridMode>,
    last_click: Option<(i64, Instant)>,
    pressed: Option<(usize, Point)>,
    dragged: bool,
    /// The list tells of clicks only ([`click_only`]): a press that moves is no drag, and let go on the cell it went
    /// down on it is still a click.
    click_only: bool,
    /// The list takes an item up when the button is held on it for [`HOLD`], not when the press moves
    /// ([`hold_to_pick`]); and when the button went down.
    hold_to_pick: bool,
    pressed_when: Option<Instant>,
    /// The grid's picture's size, once drawn.
    picture: Shared<Option<egui::Vec2>>,
    /// The items that are locked (`InventoryListViewItem_c` +0xf0): the lock's picture in the cell's bottom right
    /// corner (FUN_10040bda: picture 0xfc, `GFX_GUI_INV_ITEM_LOCK`).
    pub locked: Vec<i64>,
    /// The items' prices, which a grid's cells show at their bottom right ([`set_prices`]).
    pub prices: Vec<(i64, i64)>,
    /// What this client's "Find" marks ([`set_find`], `itemfind.rs`); none while nothing is looked for.
    pub find: Option<FindMarks>,
}

/// The marks of this client's "Find" in an item window (`itemfind.rs`; the original has no such thing): the items
/// found, the bags that hold something found (and how many), and the bags not looked into. While they are set the
/// found items come first in the list, then the bags that hold some, then the bags not looked into, and a grid lays
/// its items out in that order whatever cells they were put in; the found items and those bags are framed and the
/// rest is drawn faint.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FindMarks {
    pub found: Vec<i64>,
    pub holding: Vec<(i64, u32)>,
    pub blind: Vec<i64>,
}

impl FindMarks {
    /// An item's place in the order: found, holding, not looked into, the rest.
    pub fn rank(&self, id: i64) -> u8 {
        if self.found.contains(&id) {
            0
        } else if self.holding.iter().any(|h| h.0 == id) {
            1
        } else if self.blind.contains(&id) {
            2
        } else {
            3
        }
    }
}

impl Rows {
    fn new(grid: Option<GridMode>) -> Rows {
        Rows { columns: Vec::new(), items: Vec::new(), selected: None, grid, stash: None, last_click: None, pressed: None, dragged: false, click_only: false, hold_to_pick: false, pressed_when: None, picture: Shared::new(None), locked: Vec::new(), prices: Vec::new(), find: None }
    }
    fn step() -> f32 {
        ROW_HEIGHT + 1.0 + SPACE.y
    }
    /// The cells a grid shows (a slot each).
    fn cells(&self, g: &GridMode) -> usize {
        let held = if g.max_items >= 0 { (g.max_items as usize).max(self.items.len()) } else { self.items.len() };
        // (a grid with rows to fill shows whole rows of slots: the least of them, and past those every cell of the
        // rows its items begin, whatever its columns)
        let cols = g.cols().max(1);
        if g.fill_rows > 0 { (held.div_ceil(cols) * cols).max(g.fill_rows * cols) } else { held }
    }
    /// The rows of cells that show a slot, and how many of the last row's do.
    ///
    /// A grid whose items stand in cells of their own and which has a most: every cell of its columns and rows
    /// ([`virtual_cells`]), the last row cut to what `most` leaves over in those columns (`UpdateBackgroundSurfaces`
    /// 0x101340ff: `most % columns` when that is not nought). The others: their cells counted along the rows.
    fn slot_rows(&self, g: &GridMode) -> (usize, usize) {
        let cols = g.cols().max(1);
        let whole = |n: usize| (n.div_ceil(cols), if !n.is_multiple_of(cols) { n % cols } else { cols.min(n) });
        match g.placed_cells() {
            Some((_, rows)) if g.fill_rows == 0 && self.find.is_none() => (rows, whole(g.max_items.max(0) as usize).1),
            _ => whole(self.cells(g)),
        }
    }
    /// Whether a cell shows a slot ([`Rows::slot_rows`]).
    fn has_slot(&self, g: &GridMode, (x, y): (usize, usize)) -> bool {
        let (rows, last) = self.slot_rows(g);
        y < rows && x < if y + 1 == rows { last } else { g.cols() }
    }
    /// An item's cell.
    fn item_cell(&self, g: &GridMode, k: usize) -> (usize, usize) {
        let cols = g.cols();
        match self.items[k].pos {
            // (while something is looked for the items stand in the find's order, not in their cells)
            Some(pos) if !g.auto_arrange && self.find.is_none() => pos,
            _ => (k % cols, k / cols),
        }
    }
    /// The grid's size: its cells' (the rows its items, labels or slots reach) and its picture's.
    fn grid_size(&self, g: &GridMode, picture: Option<egui::Vec2>) -> Point {
        let cols = g.cols();
        let mut rows = self.slot_rows(g).0;
        for k in 0..self.items.len() {
            rows = rows.max(self.item_cell(g, k).1 + 1);
        }
        for ((_, y), _) in &g.labels {
            rows = rows.max(y + 1);
        }
        let (sx, sy) = g.step();
        let (cw, ch) = g.cell_px();
        let (w, h) = (2.0 * g.border() + cols as f32 * sx - (sx - cw), 2.0 * g.border() + rows.max(1) as f32 * sy - (sy - ch));
        let pic = (picture.unwrap_or(egui::Vec2::ZERO) * g.scale).floor();
        Point::new(w.max(pic.x), h.max(pic.y))
    }
    fn at(&self, p: Point) -> Option<usize> {
        if let Some(g) = &self.grid {
            let cell = g.cell_at(p)?;
            return (0..self.items.len()).find(|&k| self.item_cell(g, k) == cell);
        }
        if p.y < 0.0 {
            return None;
        }
        let k = (p.y / Self::step()) as usize;
        (k < self.items.len() && p.y - k as f32 * Self::step() < ROW_HEIGHT).then_some(k)
    }

    fn paint_grid(&self, p: &Paint, g: &GridMode) {
        let cols = g.cols();
        let clip = p.painter.clip_rect();
        let uv = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
        let skin = p.env.skin;
        let rect_of = |cell: (usize, usize)| {
            let (x, y) = g.place(cell);
            egui::Rect::from_min_size(p.rect.min + egui::vec2(x, y), egui::vec2(g.cell_px().0, g.cell_px().1))
        };
        let slot = |name: &str, cell: egui::Rect| {
            if let Some(slot) = skin.and_then(|s| s.get(name)) {
                p.painter.image(slot.texture.id(), egui::Rect::from_center_size(cell.center(), slot.size * g.scale), uv, egui::Color32::WHITE);
            }
            // (this client's own, WIN-181: a light layer under the icon on a skin whose slots are dark)
            if let Some(lift) = skin.and_then(|s| s.slot_lift()) {
                p.painter.rect_filled(cell.shrink(1.0), 3.0, lift);
            }
        };
        // (the picture under the cells, at its own size, grown as the cells are)
        if let Some(bg) = g.background.as_deref().and_then(|n| skin.and_then(|s| s.get(n))) {
            self.picture.set(Some(bg.size));
            p.painter.image(bg.texture.id(), egui::Rect::from_min_size(p.rect.min, bg.size * g.scale), uv, egui::Color32::WHITE);
        }
        // (labelled cells show the open slot; else every cell up to the most the container holds the closed one)
        if g.labels.is_empty() {
            let (rows, last) = self.slot_rows(g);
            for at in (0..rows).flat_map(|y| (0..if y + 1 == rows { last } else { cols }).map(move |x| (x, y))) {
                let cell = rect_of(at);
                if cell.intersects(clip) {
                    slot(&g.slot, cell);
                }
            }
            // (this client's own: an item whose cell is past those still stands on a slot. The original leaves it on
            // the bare background: a last row cut short with an item further along it)
            for k in 0..self.items.len() {
                let at = self.item_cell(g, k);
                if !self.has_slot(g, at) {
                    slot(&g.slot, rect_of(at));
                }
            }
        } else {
            for (at, _) in &g.labels {
                slot(grid::SLOT_OPEN, rect_of(*at));
            }
        }
        let labels = |colour: egui::Color32| {
            for (at, text) in &g.labels {
                let cell = rect_of(*at);
                // (the label's markup: `<center>Right<br>Hand</center>`, a line each, centred)
                let plain = text.replace("<center>", "").replace("</center>", "").replace("<br>", "\n");
                let lines: Vec<&str> = plain.split('\n').collect();
                let h = p.env.measure.height(FontId::NORMAL);
                let top = cell.center().y - h * lines.len() as f32 / 2.0;
                for (i, line) in lines.iter().enumerate() {
                    let w = p.env.measure.width(FontId::NORMAL, line);
                    super::controls::text(p, FontId::NORMAL, egui::pos2(cell.center().x - w / 2.0, top + i as f32 * h), line, colour);
                }
            }
        };
        if !g.labels_on_top {
            labels(egui::Color32::from_rgb(0xc0, 0xc0, 0xc0));
        }
        for (k, item) in self.items.iter().enumerate() {
            let cell = rect_of(self.item_cell(g, k));
            if !cell.intersects(clip) {
                continue;
            }
            // (this client's "Find": what is neither found nor a bag to look in is faint)
            let rank = self.find.as_ref().map(|f| f.rank(item.id));
            let lit = if rank == Some(3) { egui::Color32::from_gray(60) } else { egui::Color32::WHITE };
            if let Some(icon) = item.icon {
                match item.left {
                    // (an effect picture: its coloured half up to the time left, the grey half's rest after it)
                    _ if item.halves => {
                        for (at, from) in halves(cell, item.left.unwrap_or(1.0)) {
                            p.painter.image(icon, at, from, lit);
                        }
                    }
                    // (the part of the time gone faded)
                    Some(left) => {
                        let left = left.clamp(0.0, 1.0);
                        let split = cell.left() + cell.width() * left;
                        p.painter.image(icon, egui::Rect::from_min_max(cell.min, egui::pos2(split, cell.bottom())), egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(left, 1.0)), lit);
                        p.painter.image(icon, egui::Rect::from_min_max(egui::pos2(split, cell.top()), cell.max), egui::Rect::from_min_max(egui::pos2(left, 0.0), egui::pos2(1.0, 1.0)), if rank == Some(3) { egui::Color32::from_gray(40) } else { egui::Color32::from_gray(70) });
                    }
                    None => {
                        p.painter.image(icon, cell, uv, lit);
                    }
                }
            }
            // (a found item framed bright; a bag that holds something found framed in gold with how many; a bag not
            // looked into framed faint with a question mark)
            if let (Some(rank @ 0..=2), Some(find)) = (rank, self.find.as_ref()) {
                let colour = [egui::Color32::from_rgb(120, 255, 170), egui::Color32::from_rgb(255, 200, 80), egui::Color32::from_gray(150)][rank as usize];
                p.painter.rect_stroke(cell.shrink(1.0), 2.0, egui::Stroke::new(if rank == 2 { 1.0 } else { 2.0 }, colour), egui::StrokeKind::Inside);
                let badge = match rank {
                    1 => find.holding.iter().find(|h| h.0 == item.id).map(|h| h.1.to_string()),
                    2 => Some("?".to_string()),
                    _ => None,
                };
                if let Some(badge) = badge {
                    let font = FontId(7);
                    let (w, h) = (p.env.measure.width(font, &badge), p.env.measure.height(font));
                    let at = egui::Rect::from_min_size(egui::pos2(cell.left() + 2.0, cell.bottom() - h - 2.0), egui::vec2(w + 4.0, h + 1.0));
                    p.painter.rect_filled(at, 2.0, egui::Color32::from_black_alpha(190));
                    super::controls::text(p, font, at.min + egui::vec2(2.0, 0.0), &badge, colour);
                }
            }
            if item.count > 1 {
                let font = FontId(7);
                let text = item.count.to_string();
                let w = p.env.measure.width(font, &text);
                super::controls::text(p, font, egui::pos2(cell.right() - w, cell.top()), &text, egui::Color32::YELLOW);
            }
            // (the price at the bottom right, yellow small text: FUN_100406a4, placed by FUN_1003fcee)
            if let Some(&(_, price)) = self.prices.iter().find(|(id, _)| *id == item.id)
                && price >= 1
            {
                let font = FontId(7);
                let text = price_text(price);
                let (w, h) = (p.env.measure.width(font, &text), p.env.measure.height(font));
                super::controls::text(p, font, egui::pos2(cell.right() - w, cell.bottom() - h), &text, egui::Color32::YELLOW);
            }
            if !item.timer.is_empty() {
                let w = p.env.measure.width(FontId::NORMAL, &item.timer);
                let h = p.env.measure.height(FontId::NORMAL);
                super::controls::text(p, FontId::NORMAL, egui::pos2(cell.center().x - w / 2.0, cell.center().y - h / 2.0), &item.timer, egui::Color32::YELLOW);
            }
            if self.selected == Some(item.id)
                && let Some(s) = skin.and_then(|s| s.get(grid::SELECTED))
            {
                p.painter.image(s.texture.id(), cell, uv, egui::Color32::WHITE);
            }
            if self.locked.contains(&item.id)
                && let Some(s) = skin.and_then(|s| s.get("GFX_GUI_INV_ITEM_LOCK"))
            {
                p.painter.image(s.texture.id(), egui::Rect::from_min_size(cell.max - s.size, s.size), uv, egui::Color32::WHITE);
            }
        }
        if g.labels_on_top {
            labels(egui::Color32::WHITE);
        }
    }
}

impl Control for Rows {
    fn class(&self) -> &'static str {
        "MultiListViewRows"
    }
    fn preferred(&self, _m: &Measure, max: bool) -> Option<Point> {
        if max {
            return Some(Point::new(16000.0, 16000.0));
        }
        if let Some(g) = &self.grid {
            return Some(self.grid_size(g, self.picture.get()));
        }
        let height = if self.items.is_empty() { 0.0 } else { self.items.len() as f32 * Self::step() - 1.0 - SPACE.y };
        Some(Point::new(places(&self.columns).1.max(0.0), height))
    }
    fn paint(&self, p: &Paint) {
        if let Some(g) = &self.grid {
            self.paint_grid(p, g);
            return;
        }
        let (places, width) = places(&self.columns);
        let colour = super::controls::Colour::DEFAULT.rgb(p.env.palette);
        let font = FontId::NORMAL;
        let clip = p.painter.clip_rect();
        for (k, item) in self.items.iter().enumerate() {
            let top = p.rect.min.y + k as f32 * Self::step();
            if top > clip.bottom() || top + ROW_HEIGHT < clip.top() {
                continue;
            }
            if self.selected == Some(item.id) {
                // (a surface of the colour alone, solid: `ViewSurface_c::_Render` 0x10152beb draws its areas at the view's
                // alpha, and a `ViewArea_c`'s own starts at 1.0, 0x10151d76)
                let fill = egui::Color32::from_rgb((SELECTED >> 16) as u8, (SELECTED >> 8) as u8, SELECTED as u8);
                p.painter.rect_filled(egui::Rect::from_min_size(egui::pos2(p.rect.min.x, top), egui::vec2(width.max(p.rect.width()), ROW_HEIGHT)), 0.0, fill);
            }
            for &(column, x, w) in &places {
                let cell = egui::Rect::from_min_size(egui::pos2(p.rect.min.x + x, top), egui::vec2(w, ROW_HEIGHT));
                let painter = p.painter.with_clip_rect(cell.intersect(clip));
                match item.cell(column) {
                    Some(view @ (CellView::Text(t) | CellView::Tinted(t, _))) => {
                        let q = Paint { painter: &painter, env: p.env, rect: cell, hovered: false, pressed: false, enabled: p.enabled };
                        let rgb = |c: u32| egui::Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8);
                        let colour = match view {
                            CellView::Tinted(_, c) => rgb(*c),
                            _ => item.colour.or_else(|| item.rarity.and_then(|r| rarity_colour(p.env.palette, r))).map_or(colour, rgb),
                        };
                        // (this client's "Find": the rows in the marks' colours, the rest faint)
                        let colour = match self.find.as_ref().map(|f| f.rank(item.id)) {
                            Some(0) => egui::Color32::from_rgb(120, 255, 170),
                            Some(1) => egui::Color32::from_rgb(255, 200, 80),
                            Some(2) => egui::Color32::from_gray(150),
                            Some(_) => colour.gamma_multiply(0.35),
                            None => colour,
                        };
                        super::controls::text(&q, font, cell.min + egui::vec2(2.0, 2.0), t, colour);
                    }
                    Some(CellView::Picture(name)) => {
                        if let Some(sprite) = p.env.skin.and_then(|s| s.get(name)) {
                            let at = egui::Rect::from_center_size(cell.center(), sprite.size);
                            painter.image(sprite.texture.id(), at, egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
                        }
                    }
                    // (an `InventoryListViewItem_c` row, FUN_1003edf2: the item's icon at the icon column's left, a square
                    // as tall as the row, `Rect(0, 0, 15, 15)`)
                    None if column == 0 => {
                        if let Some(icon) = item.icon {
                            let at = egui::Rect::from_min_size(cell.min, egui::vec2(ROW_HEIGHT + 1.0, ROW_HEIGHT + 1.0));
                            let painter = p.painter.with_clip_rect(at.intersect(clip));
                            if item.halves {
                                for (part, from) in halves(at, item.left.unwrap_or(1.0)) {
                                    painter.image(icon, part, from, egui::Color32::WHITE);
                                }
                            } else {
                                painter.image(icon, at, egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
                            }
                        }
                    }
                    None => {}
                }
            }
        }
    }
    fn takes_mouse(&self) -> bool {
        true
    }
    fn mouse(&mut self, m: Mouse, at: Point) -> Option<Signal> {
        match m {
            Mouse::Down => {
                self.pressed = self.at(at).map(|k| (k, at));
                self.pressed_when = Some(Instant::now());
                self.dragged = false;
                None
            }
            Mouse::Up { inside } => {
                let (pressed, _) = self.pressed.take()?;
                if !inside || self.dragged || self.at(at) != Some(pressed) {
                    return None;
                }
                let id = self.items[pressed].id;
                // (the click count: a second click on the same row soon after is a double click)
                let now = Instant::now();
                let clicks = match self.last_click {
                    Some((last, when)) if last == id && now.duration_since(when).as_millis() < 400 => 2,
                    _ => 1,
                };
                self.last_click = (clicks == 1).then_some((id, now));
                Some(Signal::ItemClicked(id, clicks))
            }
            // (a press moved more than 3 away drags the item: `MultiListView_c`'s drag signal)
            Mouse::Move => match self.pressed {
                _ if self.click_only || self.hold_to_pick => None,
                Some((k, from)) if !self.dragged && ((at.x - from.x).abs() > 3.0 || (at.y - from.y).abs() > 3.0) => {
                    self.dragged = true;
                    Some(Signal::ItemDragged(self.items.get(k)?.id))
                }
                _ => None,
            },
            // (the button held on an item for `MouseButtonHoldDelay` takes it up, moved or not, and its release
            // is then no click: `ItemListViewBase_c`'s timer `+0x340`, FUN_1004213e, in the lists of the new
            // mouse ([`hold_to_pick`]). A press let go sooner is a click, whatever the pointer did between.)
            Mouse::Held => match (self.pressed, self.pressed_when) {
                (Some((k, _)), Some(when)) if self.hold_to_pick && !self.dragged && held_long_enough(when.elapsed()) => {
                    self.dragged = true;
                    Some(Signal::ItemDragged(self.items.get(k)?.id))
                }
                _ => None,
            },
        }
    }
    fn wants_held(&self) -> bool {
        self.hold_to_pick && self.pressed.is_some() && !self.dragged
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}

/// What a press on the header is doing (`ColumnHeaderView_c` +0x148).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Press {
    None,
    /// Resizing a column: its id and where the pointer was.
    Resize(i32, f32),
    /// A label pressed.
    Label(i32),
}

/// `ColumnHeaderView_c`.
pub struct Header {
    pub columns: Vec<Column>,
    press: Press,
    last_edge: Option<(i32, Instant)>,
    height: Shared<f32>,
}

impl Header {
    /// The labels: each shown column's id and its rect's left and right, then the empty one's.
    fn labels(&self) -> Vec<(i32, f32, f32)> {
        let mut x = 0.0;
        let mut out = Vec::new();
        for c in shown(&self.columns) {
            out.push((c.id, x, x + c.width + SPACE.x));
            x += c.width + 1.0 + SPACE.x;
        }
        out.push((-1, x, x + 100000.0));
        out
    }

    fn flags(&self, id: i32) -> u32 {
        self.columns.iter().find(|c| c.id == id).map_or(0, |c| c.flags)
    }
}

impl Control for Header {
    fn class(&self) -> &'static str {
        "ColumnHeaderView"
    }
    fn preferred(&self, m: &Measure, max: bool) -> Option<Point> {
        let h = m.height(FontId::NORMAL) + 6.0;
        self.height.set(h);
        Some(Point::new(if max { 16000.0 } else { 0.0 }, h))
    }
    fn paint(&self, p: &Paint) {
        let tint = egui::Color32::WHITE;
        let colour = super::controls::Colour::DEFAULT.rgb(p.env.palette);
        let h = p.rect.height();
        for (id, l, r) in self.labels() {
            let rect = egui::Rect::from_min_max(egui::pos2(p.rect.min.x + l, p.rect.min.y), egui::pos2(p.rect.min.x + r.min(p.rect.width() + 1.0), p.rect.min.y + h));
            if rect.width() <= 0.0 {
                continue;
            }
            if let Some(skin) = p.env.skin {
                if let Some(bg) = skin.get("GFX_GUI_PROGRESS01_BACKGROUND") {
                    p.painter.image(bg.texture.id(), rect, egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)), tint);
                }
                skin.nine_slice(p.painter, "GFX_GUI_PROGRESS01_BORDER", rect, tint, false);
            }
            if let Some(c) = self.columns.iter().find(|c| c.id == id) {
                let painter = p.painter.with_clip_rect(rect.shrink(1.0).intersect(p.painter.clip_rect()));
                let q = Paint { painter: &painter, env: p.env, rect, hovered: false, pressed: false, enabled: p.enabled };
                super::controls::text(&q, FontId::NORMAL, rect.min + egui::vec2(3.0, 3.0), &c.label, colour);
            }
        }
    }
    fn takes_mouse(&self) -> bool {
        true
    }
    fn mouse(&mut self, m: Mouse, at: Point) -> Option<Signal> {
        match m {
            Mouse::Down => {
                // (FUN_1013b23f: the label under the pointer; within 2 of its right edge, or of the next one's left, a resize)
                let labels = self.labels();
                let k = labels.iter().position(|&(_, l, r)| at.x >= l && at.x < r)?;
                let (id, l, r) = labels[k];
                let edge = if at.x >= r - EDGE && id != -1 {
                    Some(id)
                } else if at.x < l + EDGE && k > 0 {
                    Some(labels[k - 1].0)
                } else {
                    None
                };
                match edge {
                    Some(col) if self.flags(col) & RESIZABLE != 0 => {
                        let now = Instant::now();
                        if self.last_edge.is_some_and(|(c, t)| c == col && now.duration_since(t).as_millis() < 400) {
                            self.last_edge = None;
                            return Some(Signal::ColumnFit(col));
                        }
                        self.last_edge = Some((col, now));
                        self.press = Press::Resize(col, at.x);
                    }
                    Some(_) => {}
                    None if id != -1 => self.press = Press::Label(id),
                    None => {}
                }
                None
            }
            Mouse::Move => {
                if let Press::Resize(col, from) = self.press {
                    let width = self.columns.iter().find(|c| c.id == col)?.width;
                    let to = (width + at.x - from).max(5.0);
                    self.press = Press::Resize(col, from + (to - width));
                    return Some(Signal::ColumnResized(col, to));
                }
                None
            }
            Mouse::Held => None,
            Mouse::Up { inside } => {
                let press = std::mem::replace(&mut self.press, Press::None);
                match press {
                    Press::Label(id) if inside && self.labels().iter().any(|&(c, l, r)| c == id && at.x >= l && at.x < r) => Some(Signal::ColumnSelected(id)),
                    _ => None,
                }
            }
        }
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}

/// The list's own node: the sort it keeps (`+0x15c` the column, `+0x160` the order, 0 ascending).
pub struct MultiList {
    pub sort_column: i32,
    pub sort_order: i32,
    pub header: Id,
    pub scroll: Id,
    pub rows: Id,
    /// The fewest and most cells a grid asks room for ([`set_view_cells`]).
    pub view_cells: Option<((usize, usize), (usize, usize))>,
}

impl Control for MultiList {
    fn class(&self) -> &'static str {
        "MultiListView"
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}

/// A list-mode `MultiListView_c` (no columns yet), to be added to a view.
pub fn create(tree: &mut Tree, name: &str) -> Id {
    let header = tree.add(Node::new("", Box::new(Header { columns: Vec::new(), press: Press::None, last_edge: None, height: Shared::new(0.0) })));
    // (the scroll view: bars when needed, `SetVScrollBarMode(2)` / `SetHScrollBarMode(2)`)
    // (the wheel moves a row at a time and lands on one: `UpdateScrollWheelStep` and `SetSnapToScrollWheelStep(true)`)
    let mut view = ScrollView::new(2, 2);
    view.step = Rows::step();
    view.snap = true;
    let scroll = tree.add(Node::new("", Box::new(view)));
    tree.get_mut(scroll).layout = Layout::Scroll;
    let child = tree.add(Node::new("", Box::new(ScrollChild)));
    tree.get_mut(child).layout = Layout::ScrollChild;
    tree.get_mut(child).resize_mask = 0xf;
    let rows = tree.add(Node::new("", Box::new(Rows::new(None))));
    tree.add_child(child, rows);
    tree.add_child(scroll, child);
    let id = tree.add(Node::new(name, Box::new(MultiList { sort_column: -1, sort_order: 0, header, scroll, rows, view_cells: None })));
    tree.add_child(id, header);
    tree.add_child(id, scroll);
    tree.get_mut(id).layout = Layout::Vertical;
    // (the header no taller than its labels, the rows taking the rest)
    tree.get_mut(header).weight = 0.0;
    tree.get_mut(scroll).weight = 1.0;
    id
}

/// A grid-mode `MultiListView_c` (`SetLayoutMode(0)`, feature flags 0x15) holding at most `max_items` (-1: no limit): no
/// header, the cells in a scroll view, `columns` of them until it is laid out.
pub fn create_grid(tree: &mut Tree, name: &str, max_items: i32, columns: usize) -> Id {
    let id = create(tree, name);
    let (header, _, rows) = parts(tree, id).expect("a list");
    tree.get_mut(header).flags |= super::view::FLAG_COLLAPSE;
    tree.get_mut(header).hidden = 1;
    if let Some(r) = tree.control_mut::<Rows>(rows) {
        r.grid = Some(GridMode::new(max_items, columns));
    }
    id
}

/// `SetLayoutMode`: the list (1: the column header over a row an item) or the grid (0), for a view made as a grid.
pub fn set_list_mode(tree: &mut Tree, id: Id, list: bool) {
    let Some((header, _, rows)) = parts(tree, id) else { return };
    let Some(r) = tree.control_mut::<Rows>(rows) else { return };
    if list == r.grid.is_none() || (!list && r.stash.is_none()) {
        return;
    }
    if list {
        r.stash = r.grid.take();
    } else {
        r.grid = r.stash.take();
    }
    let node = tree.get_mut(header);
    if list {
        node.flags &= !super::view::FLAG_COLLAPSE;
        node.hidden = 0;
    } else {
        node.flags |= super::view::FLAG_COLLAPSE;
        node.hidden = 1;
    }
    tree.relayout = true;
}

/// Changes a grid's settings (the wear view's spacing, cells, labels and picture).
pub fn set_grid(tree: &mut Tree, id: Id, f: impl FnOnce(&mut GridMode)) {
    let Some((_, _, rows)) = parts(tree, id) else { return };
    if let Some(g) = tree.control_mut::<Rows>(rows).and_then(|r| r.grid.as_mut()) {
        f(g);
        tree.relayout = true;
    }
}

/// The grid cell under a point on screen (the window's content at `origin`), item or not: where a drop lands.
pub fn cell_at(tree: &Tree, id: Id, origin: egui::Pos2, at: egui::Pos2) -> Option<(usize, usize)> {
    let (_, scroll, rows) = parts(tree, id)?;
    if !super::host::screen_rect(tree, scroll, origin).contains(at) {
        return None;
    }
    let r = super::host::screen_rect(tree, rows, origin);
    tree.control::<Rows>(rows)?.grid.as_ref()?.cell_at(Point::new(at.x - r.min.x, at.y - r.min.y))
}

/// The columns a grid's cells stand in now: the view's width's (`RecalcCellCount`), and without auto arrange no fewer
/// than its items' cells reach (`RecalcVirtualSize`); the slots are counted along their rows.
pub fn grid_columns(tree: &Tree, id: Id) -> Option<usize> {
    let (_, _, rows) = parts(tree, id)?;
    Some(tree.control::<Rows>(rows)?.grid.as_ref()?.cols())
}

/// The colour an item row's text is in for its rarity (0xrrggbb), when the theme names it (`Item::rarity`).
pub fn rarity_colour(palette: &crate::theme::Palette, rarity: u8) -> Option<u32> {
    palette.text(super::iteminfo::rarity_name(i64::from(rarity))).map(|[r, g, b]| u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b))
}

/// A grid without a most shows a slot in every cell of its view, items in them or not (`UpdateBackgroundSurfaces`
/// 0x101340ff: with `+0x234` at -1 the view's rows by its columns): the rows to fill are the whole rows the scroll
/// view was last laid out with, one at least. Whole rows only, so that empty slots never ask for a scroll bar.
pub fn fill_view_rows(tree: &mut Tree, id: Id) {
    let rows = grid_measure(tree, id).map_or(1, |m| view_rows(&m));
    set_fill_rows(tree, id, rows);
}

/// The whole rows of cells a grid's scroll view shows, one at least ([`fill_view_rows`]).
fn view_rows(m: &GridMeasure) -> usize {
    (((m.view.y - m.pad.y - m.edge.y) / m.step.y) + 0.005).floor().max(1.0) as usize
}

/// The rows of a grid whose every cell shows its slot, items in them or not ([`GridMode::fill_rows`]); laid out again
/// only when the number changes.
pub fn set_fill_rows(tree: &mut Tree, id: Id, rows: usize) {
    let Some((_, _, list)) = parts(tree, id) else { return };
    if let Some(g) = tree.control_mut::<Rows>(list).and_then(|r| r.grid.as_mut())
        && g.fill_rows != rows
    {
        g.fill_rows = rows;
        tree.relayout = true;
    }
}

/// A grid as it was last laid out, for a window that holds itself to whole cells (`gridfit.rs`): nothing here
/// depends on the columns the grid stands in, which follow its width a frame late.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridMeasure {
    /// The scroll view's size, what it has round the cells' room besides its bars (the client's borders), and a
    /// bar's room.
    pub view: egui::Vec2,
    pub pad: egui::Vec2,
    pub bar: f32,
    /// One cell to the next, and what no cells at all measure (the edge round them less the room after the last).
    pub step: egui::Vec2,
    pub edge: egui::Vec2,
    /// The cells the grid holds whatever its columns: its most items, or its items past that or without a most.
    pub held: usize,
    /// The columns and rows the items' own cells reach, in a grid that is not arranged; none in one that is.
    pub used: (usize, usize),
}

/// A grid's measures after a layout; none in list mode or before the first layout.
pub fn grid_measure(tree: &Tree, id: Id) -> Option<GridMeasure> {
    let (_, scroll, rows) = parts(tree, id)?;
    let v = tree.control::<ScrollView>(scroll)?;
    let r = tree.control::<Rows>(rows)?;
    let g = r.grid.as_ref()?;
    let (size, visible) = (v.size.get(), v.visible.get());
    if size.x <= 0.0 || size.y <= 0.0 {
        return None;
    }
    let bar = v.bar_width.get() + 1.0;
    let edge = g.cells_size((0, 0));
    let step = g.step();
    let placed = !g.auto_arrange && r.find.is_none();
    let used = r.items.iter().filter_map(|i| i.pos.filter(|_| placed)).fold((0, 0), |m, (x, y)| (m.0.max(x + 1), m.1.max(y + 1)));
    Some(GridMeasure {
        view: egui::vec2(size.x, size.y),
        pad: egui::vec2(size.x - visible.x - if v.v_bar.get() { bar } else { 0.0 }, size.y - visible.y - if v.h_bar.get() { bar } else { 0.0 }),
        bar,
        step: egui::vec2(step.0, step.1),
        edge: egui::vec2(edge.x, edge.y),
        held: if g.max_items >= 0 { (g.max_items as usize).max(r.items.len()) } else { r.items.len() },
        used,
    })
}

/// The columns a grid's view is wide (`RecalcCellCount`, `+0x23c`): where `GetFirstFreePos` counts.
pub fn grid_view_columns(tree: &Tree, id: Id) -> Option<usize> {
    let (_, _, rows) = parts(tree, id)?;
    Some(tree.control::<Rows>(rows)?.grid.as_ref()?.view_cols())
}

/// A grid cell's rectangle on screen (the window's content at `origin`): `GridPosToViewPos`.
pub fn cell_rect(tree: &Tree, id: Id, origin: egui::Pos2, cell: (usize, usize)) -> Option<egui::Rect> {
    let (_, _, rows) = parts(tree, id)?;
    let r = super::host::screen_rect(tree, rows, origin);
    let g = tree.control::<Rows>(rows)?.grid.as_ref()?;
    let (x, y) = g.place(cell);
    Some(egui::Rect::from_min_size(r.min + egui::vec2(x, y), egui::vec2(g.cell_px().0, g.cell_px().1)))
}

/// `SetMaxItemCount`.
pub fn set_max_items(tree: &mut Tree, id: Id, max_items: i32) {
    let Some((_, _, rows)) = parts(tree, id) else { return };
    if let Some(g) = tree.control_mut::<Rows>(rows).and_then(|r| r.grid.as_mut())
        && g.max_items != max_items
    {
        g.max_items = max_items;
        tree.relayout = true;
    }
}

/// A grid's own size: its cells' (the rows its items, labels or slots reach) and its picture's, with a pixel to spare
/// each way so that its scroll view shows no bar. None for a list that is no grid.
pub fn grid_pixels(tree: &Tree, id: Id) -> Option<egui::Vec2> {
    let (_, _, rows) = parts(tree, id)?;
    let r = tree.control::<Rows>(rows)?;
    let size = r.grid_size(r.grid.as_ref()?, r.picture.get());
    Some(egui::vec2(size.x + 1.0, size.y + 1.0))
}

/// A grid's size with its cells at their own size ([`GridMode::scale`] 1), and the way to grow them: the wear view
/// fills its page's width with its three columns.
pub fn grid_natural(tree: &Tree, id: Id) -> Option<egui::Vec2> {
    let (_, _, rows) = parts(tree, id)?;
    let r = tree.control::<Rows>(rows)?;
    let mut plain = r.grid.clone()?;
    plain.scale = 1.0;
    let size = r.grid_size(&plain, r.picture.get());
    Some(egui::vec2(size.x + 1.0, size.y + 1.0))
}

pub fn set_grid_scale(tree: &mut Tree, id: Id, scale: f32) {
    let Some((_, _, rows)) = parts(tree, id) else { return };
    if let Some(g) = tree.control_mut::<Rows>(rows).and_then(|r| r.grid.as_mut())
        && (g.scale - scale).abs() > 0.001
    {
        g.scale = scale;
        tree.relayout = true;
    }
}

/// Before showing: a grid lays its cells out in the width its scroll view gives it (`FrameSized` 0x101363c5 ->
/// `RecalcCellCount`).
pub fn update(tree: &mut Tree, id: Id) {
    apply_view_cells(tree, id);
    let Some((_, scroll, rows)) = parts(tree, id) else { return };
    let (mut width, room) = tree.control::<ScrollView>(scroll).map_or((0.0, None), |v| {
        let bar = v.bar_width.get() + 1.0;
        let visible = v.visible.get();
        // (the room with no bar beside the cells, where the bar comes and goes as needed)
        (visible.x, (v.v_mode == 2 && v.v_bar.get()).then_some((visible.x + bar, visible.y)))
    });
    if width <= 0.0 {
        return;
    }
    // (a grid with a bar beside it whose cells would all be in view in the columns the whole width holds: laid out in
    // that width, so the bar goes. The original keeps the bar's width out for as long as the bar is shown, and a view
    // just wide enough for its columns then stays a column short with a bar it has no need of; this client's own.)
    if let Some((whole, high)) = room
        && let Some(r) = tree.control::<Rows>(rows)
        && let Some(g) = r.grid.as_ref().filter(|g| g.columns.is_none())
    {
        let mut wider = g.clone();
        wider.width = whole;
        let size = r.grid_size(&wider, None);
        if size.y <= high && size.x <= whole {
            width = whole;
        }
    }
    if let Some(g) = tree.control_mut::<Rows>(rows).and_then(|r| r.grid.as_mut())
        && g.columns.is_none()
        && g.width != width
    {
        g.width = width;
        tree.relayout = true;
    }
}

/// `SetViewCellCounts` (0x10132e44): the fewest and most cells (across, down) a grid asks room for, the most no more
/// than 50 each way. In grid mode the list is then no smaller than its fewest cells and no larger than its most
/// (`GetClientPreferredSize` 0x10133331 with no most items, `+0x234` -1), with the room of a vertical bar shown always;
/// in list mode it asks for nothing (-1, at most 16000).
pub fn set_view_cells(tree: &mut Tree, id: Id, min: (usize, usize), max: (usize, usize)) {
    if let Some(l) = tree.control_mut::<MultiList>(id) {
        l.view_cells = Some((min, (max.0.min(50), max.1.min(50))));
        tree.relayout = true;
    }
}

/// `SetHScrollBarMode` and `SetVScrollBarMode` of the list's scroll view (`ScrollBarMode_e`: never 0, always 1, when
/// needed 2, room kept 3).
pub fn set_scroll_modes(tree: &mut Tree, id: Id, h: u8, v: u8) {
    let Some((_, scroll, _)) = parts(tree, id) else { return };
    if let Some(s) = tree.control_mut::<ScrollView>(scroll) {
        s.h_mode = h;
        s.v_mode = v;
        tree.relayout = true;
    }
}

/// The prices a grid's cells show (`InventoryListViewItem_c`'s column 3, `+0x7c`): an item with one above 0 gets its
/// icon view with flag 4 (`CreateItemView` FUN_1003da33), which writes it at the cell's bottom right in yellow small text
/// (FUN_100406a4, [`price_text`]).
pub fn set_prices(tree: &mut Tree, id: Id, prices: Vec<(i64, i64)>) {
    let Some((_, _, rows)) = parts(tree, id) else { return };
    if let Some(r) = tree.control_mut::<Rows>(rows) {
        r.prices = prices;
    }
}

/// An icon's price (FUN_100406a4): `%u`, or from ten million on the millions with an M (`%uM`).
pub fn price_text(price: i64) -> String {
    if price < 10_000_000 { format!("{}", price as u32) } else { format!("{}M", price / 1_000_000) }
}

/// The list's room from its view cells ([`set_view_cells`]), as its own least and most size.
fn apply_view_cells(tree: &mut Tree, id: Id) {
    let Some(((min, max), (_, scroll, rows))) = tree.control::<MultiList>(id).and_then(|l| l.view_cells).zip(parts(tree, id)) else { return };
    // (the vertical bar's room where it is always shown or kept: `ScrollView_c::CalculatePreferredSize`)
    let bar = tree.control::<ScrollView>(scroll).map_or(0.0, |s| if s.v_mode == 1 || s.v_mode == 3 { s.bar_width.get() + 1.0 } else { 0.0 });
    let (lo, hi) = match tree.control::<Rows>(rows).and_then(|r| r.grid.as_ref()) {
        Some(g) => {
            let (a, b) = (g.cells_size(min), g.cells_size(max));
            (Point::new(a.x + bar, a.y), Point::new(b.x + bar, b.y))
        }
        None => (Point::new(-1.0, -1.0), Point::new(16000.0, 16000.0)),
    };
    let node = tree.get_mut(id);
    if node.min_size != lo || node.max_limit != hi {
        node.min_size = lo;
        node.max_limit = hi;
        tree.relayout = true;
    }
}

fn parts(tree: &Tree, id: Id) -> Option<(Id, Id, Id)> {
    tree.control::<MultiList>(id).map(|l| (l.header, l.scroll, l.rows))
}

fn set_columns(tree: &mut Tree, id: Id, columns: Vec<Column>) {
    let Some((header, _, rows)) = parts(tree, id) else { return };
    if let Some(h) = tree.control_mut::<Header>(header) {
        h.columns = columns.clone();
    }
    if let Some(r) = tree.control_mut::<Rows>(rows) {
        r.columns = columns;
    }
    tree.relayout = true;
}

pub fn columns(tree: &Tree, id: Id) -> Vec<Column> {
    parts(tree, id).and_then(|(_, _, rows)| tree.control::<Rows>(rows)).map(|r| r.columns.clone()).unwrap_or_default()
}

/// `AddColumn`: the first sortable column becomes the sort column.
pub fn add_column(tree: &mut Tree, id: Id, column: i32, label: &str, width: f32, flags: u32) {
    let mut cols = columns(tree, id);
    cols.push(Column { id: column, label: label.to_string(), width, flags });
    set_columns(tree, id, cols);
    if tree.control::<MultiList>(id).is_some_and(|l| l.sort_column == -1) && flags & SORTABLE != 0 {
        set_sort(tree, id, column, 0);
    }
}

/// `SetColumnWidth`: no less than 5.
pub fn set_column_width(tree: &mut Tree, id: Id, column: i32, width: f32) {
    let mut cols = columns(tree, id);
    if let Some(c) = cols.iter_mut().find(|c| c.id == column) {
        c.width = width.max(5.0);
    }
    set_columns(tree, id, cols);
}

/// `ResizeColumnToFit`: as wide as its widest text (2 in on each side) or its label.
pub fn fit_column(tree: &mut Tree, id: Id, column: i32) {
    let Some((_, _, rows)) = parts(tree, id) else { return };
    let measure = &tree.measure;
    let width = tree.control::<Rows>(rows).map_or(0.0, |r| {
        r.items
            .iter()
            .filter_map(|i| match i.cell(column) {
                Some(CellView::Text(t) | CellView::Tinted(t, _)) => Some(measure.width(FontId::NORMAL, t) + 4.0),
                _ => None,
            })
            .fold(0.0, f32::max)
    });
    if width > 0.0 {
        set_column_width(tree, id, column, width);
    }
}

/// From this number on a sort "column" is a key of the rows alone, with no column of the list (this client's own
/// orders: `tidy::KIND_COLUMN`).
pub const KEY_ONLY: i32 = 100;

/// `SetListSortColumn`: only a sortable column (or a key of the rows alone, [`KEY_ONLY`]); the rows sorted at once.
pub fn set_sort(tree: &mut Tree, id: Id, column: i32, order: i32) {
    let cols = columns(tree, id);
    if column < KEY_ONLY && !cols.iter().any(|c| c.id == column && c.flags & SORTABLE != 0) {
        return;
    }
    if let Some(l) = tree.control_mut::<MultiList>(id) {
        l.sort_column = column;
        l.sort_order = order;
    }
    sort(tree, id);
}

pub fn sort_state(tree: &Tree, id: Id) -> (i32, i32) {
    tree.control::<MultiList>(id).map_or((-1, 0), |l| (l.sort_column, l.sort_order))
}

/// The list's widths and sort as they are now (`StoreColumnInfo` and the sort FUN_100411b8 adds).
pub fn config(tree: &Tree, id: Id) -> crate::layout::ListConfig {
    crate::layout::ListConfig { sort: sort_state(tree, id), columns: columns(tree, id).iter().map(|c| (c.id, c.width)).collect() }
}

/// A list's kept widths and sort (`layout::ListConfig`, by the window's config name), held by the window that owns
/// the list. [`Keeper::before`] is called each frame before the list is shown and [`Keeper::after`] once its events
/// were taken.
///
/// The original has two sorts, the list's and the grid's (`list_sort_*`, `grid_sort_*`), where this list view has
/// one field for both modes: the kept sort is the list's, a grid is held to the sort the window gives.
#[derive(Default)]
pub struct Keeper(Option<crate::layout::ListConfig>);

impl Keeper {
    /// The first time: the kept widths are set (`LoadColumnInfo`: a column the store does not name keeps the width it
    /// was built with, one the list does not have is passed over) and the kept sort taken when its column can be
    /// sorted by (`SetListSortColumn` refuses another). Each time: the list is held to its mode's sort, `grid` in a
    /// grid, the kept one in a list.
    pub fn before(&mut self, name: &str, tree: &mut Tree, id: Id, grid: Option<(i32, i32)>) {
        let kept = self.0.get_or_insert_with(|| {
            let built = config(tree, id);
            let Some(stored) = crate::layout::list(name) else { return built };
            for &(column, width) in &stored.columns {
                if built.columns.iter().any(|c| c.0 == column) {
                    set_column_width(tree, id, column, width);
                }
            }
            let sortable = columns(tree, id).iter().any(|c| c.id == stored.sort.0 && c.flags & SORTABLE != 0) && matches!(stored.sort.1, 0 | 1);
            crate::layout::ListConfig { sort: if sortable { stored.sort } else { built.sort }, columns: config(tree, id).columns }
        });
        let want = grid.unwrap_or(kept.sort);
        if sort_state(tree, id) != want {
            set_sort(tree, id, want.0, want.1);
        }
    }

    /// What the player changed is kept: the widths in either mode, the sort in list mode.
    pub fn after(&mut self, name: &str, tree: &Tree, id: Id, in_list: bool) {
        let Some(kept) = self.0.as_mut() else { return };
        let now = config(tree, id);
        let new = crate::layout::ListConfig { sort: if in_list { now.sort } else { kept.sort }, columns: now.columns };
        if new != *kept {
            crate::layout::set_list(name, &new);
            *kept = new;
        }
    }

    /// The sort kept for the list mode.
    #[cfg(test)]
    pub fn list_sort(&self) -> Option<(i32, i32)> {
        self.0.as_ref().map(|k| k.sort)
    }
}

/// `Sort`: by the sort column's keys, descending when the order is 1.
fn sort(tree: &mut Tree, id: Id) {
    let Some((_, _, rows)) = parts(tree, id) else { return };
    let (column, order) = sort_state(tree, id);
    if let Some(r) = tree.control_mut::<Rows>(rows) {
        if column != -1 {
            r.items.sort_by(|a, b| {
                let o = a.key(column).cmp(b.key(column));
                if order == 1 { o.reverse() } else { o }
            });
        }
        // (this client's "Find": what is found first, each part in the order it had)
        if let Some(find) = r.find.clone() {
            r.items.sort_by_key(|i| find.rank(i.id));
        }
    }
}

/// Sets or takes away this client's "Find" marks ([`FindMarks`]); true when they changed. The rows are put in the
/// marks' order at once; taken away, the rows stay as they are until they are set anew ([`set_items`]), which the
/// caller does.
pub fn set_find(tree: &mut Tree, id: Id, marks: Option<FindMarks>) -> bool {
    let Some((_, _, rows)) = parts(tree, id) else { return false };
    let Some(r) = tree.control_mut::<Rows>(rows) else { return false };
    if r.find == marks {
        return false;
    }
    r.find = marks;
    sort(tree, id);
    tree.relayout = true;
    true
}

/// The rows (`Clear` and `AddItem` for each), sorted.
pub fn set_items(tree: &mut Tree, id: Id, items: Vec<Item>) {
    let Some((_, _, rows)) = parts(tree, id) else { return };
    if let Some(r) = tree.control_mut::<Rows>(rows) {
        if r.selected.is_some_and(|s| !items.iter().any(|i| i.id == s)) {
            r.selected = None;
        }
        r.items = items;
        let used = r.items.iter().filter_map(|i| i.pos).fold((0, 0), |m, (x, y)| (m.0.max(x + 1), m.1.max(y + 1)));
        if let Some(g) = r.grid.as_mut().or(r.stash.as_mut()) {
            (g.used_columns, g.used_rows) = used;
        }
    }
    sort(tree, id);
    tree.relayout = true;
}

/// The item under a point on screen (the window's content at `origin`), for its tip.
pub fn item_at(tree: &Tree, id: Id, origin: egui::Pos2, at: egui::Pos2) -> Option<i64> {
    let (_, scroll, rows) = parts(tree, id)?;
    // (only where the scroll view shows the rows)
    if !super::host::screen_rect(tree, scroll, origin).contains(at) {
        return None;
    }
    let r = super::host::screen_rect(tree, rows, origin);
    let rows = tree.control::<Rows>(rows)?;
    rows.at(Point::new(at.x - r.min.x, at.y - r.min.y)).map(|k| rows.items[k].id)
}

pub fn items(tree: &Tree, id: Id) -> &[Item] {
    parts(tree, id).and_then(|(_, _, rows)| tree.control::<Rows>(rows)).map_or(&[], |r| r.items.as_slice())
}

pub fn selected(tree: &Tree, id: Id) -> Option<i64> {
    parts(tree, id).and_then(|(_, _, rows)| tree.control::<Rows>(rows)).and_then(|r| r.selected)
}

/// `MultiListViewItem_c::Select`: one row at a time.
/// The items' ids in the order they stand in now (sorted, when the view sorts).
pub fn order(tree: &Tree, id: Id) -> Vec<i64> {
    parts(tree, id).and_then(|(_, _, rows)| tree.control::<Rows>(rows)).map_or(Vec::new(), |r| r.items.iter().map(|i| i.id).collect())
}

/// The grid's locked items ([`Rows::locked`]).
/// Each item's lock as it stands now, asked by the item's id: the share of it that is gone (`Item::left`, the icon's
/// fade) and the time written over the icon (`Item::timer`). The items themselves stay as they are, in their order.
/// A window calls it every frame: the items are made anew only when they change, and a lock's time set then stood
/// still (the user's inventory, 2026-11-25: "15s" on the rechargers for good). Returns whether any item has a lock.
pub fn set_lock_states(tree: &mut Tree, id: Id, state: impl Fn(i64) -> (Option<f32>, String)) -> bool {
    let Some((_, _, rows)) = parts(tree, id) else { return false };
    let Some(r) = tree.control_mut::<Rows>(rows) else { return false };
    let mut any = false;
    for item in &mut r.items {
        let (left, timer) = state(item.id);
        any |= left.is_some() || !timer.is_empty();
        item.left = left;
        item.timer = timer;
    }
    any
}

pub fn set_locked(tree: &mut Tree, id: Id, locked: Vec<i64>) {
    let Some((_, _, rows)) = parts(tree, id) else { return };
    if let Some(r) = tree.control_mut::<Rows>(rows)
        && r.locked != locked
    {
        r.locked = locked;
    }
}

/// Makes a list one that tells of clicks only, as the original's item lists are: `MultiListView_c::MouseUp` (GUI.dll
/// 0x10133d04) signals when the button comes up on the cell it went down on, however far the pointer went in
/// between, and never for another cell; nothing is taken up by a press that moves (`ItemListViewBase_c`'s
/// FUN_1004141b takes an item up on that click).
/// `MouseButtonHoldDelay`: how long a button is held before the list acts on the hold (0.3 s as shipped,
/// `LoginPrefs.xml`).
pub const HOLD: std::time::Duration = std::time::Duration::from_millis(300);

/// Whether a button down for `held` has been held long enough ([`HOLD`]).
pub fn held_long_enough(held: std::time::Duration) -> bool {
    held >= HOLD
}

/// The list's items are taken up by holding the left button on one for [`HOLD`], and a press let go sooner is a
/// click wherever the pointer went meanwhile: the original's lists of the "new mouse" (`UseNewMouseFunc`, on as
/// shipped, and the list's `+0x319`, which FUN_10041248 sets for the nano programs, the actions, the shortcut bars,
/// the missions and the reference board): the left button going down starts the timer `+0x340`, whose end raises
/// the pick-up signal (FUN_10041aa4 at 0x10041b90, FUN_1004213e), and the button coming up stops it.
pub fn hold_to_pick(tree: &mut Tree, id: Id) {
    let Some((_, _, rows)) = parts(tree, id) else { return };
    if let Some(r) = tree.control_mut::<Rows>(rows) {
        r.hold_to_pick = true;
    }
}

pub fn click_only(tree: &mut Tree, id: Id) {
    let Some((_, _, rows)) = parts(tree, id) else { return };
    if let Some(r) = tree.control_mut::<Rows>(rows) {
        r.click_only = true;
    }
}

pub fn select(tree: &mut Tree, id: Id, item: Option<i64>) {
    let Some((_, _, rows)) = parts(tree, id) else { return };
    if let Some(r) = tree.control_mut::<Rows>(rows) {
        r.selected = item;
    }
}

/// What the rows told: a click (with its count) or a drag of an item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemEvent {
    Clicked(i64, u32),
    Dragged(i64),
}

/// Acts on the header's signals (sorting, resizing) and leaves the rows' clicks, as `(list, item id, clicks)`.
pub fn take_signals(tree: &mut Tree) -> Vec<(Id, i64, u32)> {
    take_events(tree).into_iter().filter_map(|(l, e)| if let ItemEvent::Clicked(i, n) = e { Some((l, i, n)) } else { None }).collect()
}

/// [`take_signals`] with the drags.
pub fn take_events(tree: &mut Tree) -> Vec<(Id, ItemEvent)> {
    let signals = std::mem::take(&mut tree.signals);
    let mut clicks = Vec::new();
    let mut rest = Vec::new();
    let owner = |tree: &Tree, v: Id| -> Option<Id> {
        let mut at = tree.get(v).parent;
        while let Some(p) = at {
            if tree.control::<MultiList>(p).is_some() {
                return Some(p);
            }
            at = tree.get(p).parent;
        }
        None
    };
    for (v, s) in signals {
        let Some(list) = owner(tree, v) else {
            rest.push((v, s));
            continue;
        };
        match s {
            // (`SlotColumnSelected`: the sort column again turns the order round, another sorts ascending)
            Signal::ColumnSelected(c) => {
                let (column, order) = sort_state(tree, list);
                set_sort(tree, list, c, if c == column { i32::from(order == 0) } else { 0 });
            }
            Signal::ColumnResized(c, w) => set_column_width(tree, list, c, w),
            Signal::ColumnFit(c) => fit_column(tree, list, c),
            Signal::ItemClicked(item, n) => clicks.push((list, ItemEvent::Clicked(item, n))),
            Signal::ItemDragged(item) => clicks.push((list, ItemEvent::Dragged(item))),
            other => rest.push((v, other)),
        }
    }
    tree.signals = rest;
    clicks
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A list's keeper: the list's sort and a dragged width are kept; a grid is held to its own sort and does not
    /// change the list's; back in the list the kept sort is set again.
    #[test]
    fn a_list_keeps_its_widths_and_its_own_sort() {
        let mut tree = Tree::default();
        let id = create(&mut tree, "list");
        add_column(&mut tree, id, 0, "Icon", 16.0, SORTABLE);
        add_column(&mut tree, id, 1, "Name", 200.0, RESIZABLE | SORTABLE);
        add_column(&mut tree, id, 12, "Left", 55.0, RESIZABLE | SORTABLE);
        set_sort(&mut tree, id, 12, 0);
        let mut keeper = Keeper::default();
        keeper.before("Test", &mut tree, id, None);
        assert_eq!(keeper.list_sort(), Some((12, 0)));
        // (the header pressed and a width dragged, as `take_events` acts on them)
        set_sort(&mut tree, id, 1, 1);
        set_column_width(&mut tree, id, 1, 150.0);
        keeper.after("Test", &tree, id, true);
        assert_eq!(keeper.0, Some(crate::layout::ListConfig { sort: (1, 1), columns: vec![(0, 16.0), (1, 150.0), (12, 55.0)] }));
        // (the grid: its own sort, and what it is sorted by is not taken for the list's)
        keeper.before("Test", &mut tree, id, Some((12, 0)));
        assert_eq!(sort_state(&tree, id), (12, 0));
        keeper.after("Test", &tree, id, false);
        assert_eq!(keeper.list_sort(), Some((1, 1)));
        // (the list again)
        keeper.before("Test", &mut tree, id, None);
        assert_eq!(sort_state(&tree, id), (1, 1));
    }

    /// An item row's text is in its rarity's colour where the theme names it, and a colour of the row's own comes
    /// first; a row that is not an item's has the list's.
    #[test]
    fn an_item_row_is_in_its_raritys_colour() {
        let palette = crate::theme::Palette { text_colors: vec![("CCItemUnknown".into(), [0xde, 0xde, 0x42]), ("CCItemQuest".into(), [0x21, 0x9c, 0xff])], ..crate::theme::Palette::built_in() };
        assert_eq!(rarity_colour(&palette, 4), Some(0x219cff));
        // (no stat, or a rarity past the table: the unknown one's)
        assert_eq!((rarity_colour(&palette, 0), rarity_colour(&palette, 9)), (Some(0xdede42), Some(0xdede42)));
        // (a theme without the name: the list's own colour)
        assert_eq!((rarity_colour(&palette, 2), rarity_colour(&crate::theme::Palette::built_in(), 4)), (None, None));
        assert_eq!(Item::default().rarity, None);
    }

    /// A grid without a most shows a slot in every cell of the whole rows in its view, one row at least, and its
    /// items' rows whatever the view.
    #[test]
    fn a_grid_fills_its_view_with_slots() {
        let measure = |high: f32| GridMeasure { view: egui::vec2(200.0, high), pad: egui::Vec2::ZERO, bar: 16.0, step: egui::vec2(58.0, 58.0), edge: egui::vec2(1.0, 1.0), held: 0, used: (0, 0) };
        assert_eq!([10.0, 59.0, 116.0, 117.0, 1.0 + 3.6 * 58.0].map(|h| view_rows(&measure(h))), [1, 1, 1, 2, 3]);
        // (three columns, one row to fill and nothing in it: three slots; five items: their two rows)
        let mut g = GridMode::new(-1, 3);
        g.fill_rows = 1;
        let mut r = Rows::new(Some(g.clone()));
        assert_eq!(r.slot_rows(&g), (1, 3));
        assert!(r.has_slot(&g, (2, 0)) && !r.has_slot(&g, (0, 1)));
        r.items = (0..5).map(|id| Item { id, ..Default::default() }).collect();
        assert_eq!(r.slot_rows(&g), (2, 3));
        // (not asked to: slots under its items alone, as before)
        g.fill_rows = 0;
        assert_eq!(r.slot_rows(&g), (2, 2));
    }

    /// `SetViewCellCounts` and `GetClientPreferredSize`: a grid asks room for its fewest cells to its most (each way
    /// no more than 50), its bar's room beside; in list mode for nothing. FUN_100406a4's price on an icon.
    #[test]
    fn view_cells_give_a_grid_its_room() {
        let mut tree = Tree::default();
        let id = create_grid(&mut tree, "list", -1, 1);
        // (one cell: 6 + 47 + 6; a row of 50 across: 12 + 50 * 58 - 11)
        let g = GridMode::new(-1, 1);
        assert_eq!(g.cells_size((1, 1)), Point::new(59.0, 59.0));
        assert_eq!(g.cells_size((50, 1)), Point::new(12.0 + 50.0 * 58.0 - 11.0, 59.0));
        set_scroll_modes(&mut tree, id, 2, 1);
        set_view_cells(&mut tree, id, (1, 1), (1000, 1));
        assert_eq!(tree.control::<MultiList>(id).unwrap().view_cells, Some(((1, 1), (50, 1))));
        let (_, scroll, _) = parts(&tree, id).unwrap();
        tree.control::<ScrollView>(scroll).unwrap().bar_width.set(15.0);
        update(&mut tree, id);
        assert_eq!((tree.get(id).min_size, tree.get(id).max_limit), (Point::new(59.0 + 16.0, 59.0), Point::new(2901.0 + 16.0, 59.0)));
        assert_eq!(tree.preferred(id, true).y, 59.0);
        // (the list mode: no room asked)
        set_list_mode(&mut tree, id, true);
        update(&mut tree, id);
        assert_eq!((tree.get(id).min_size, tree.get(id).max_limit), (Point::new(-1.0, -1.0), Point::new(16000.0, 16000.0)));
        assert_eq!((price_text(1), price_text(9_999_999), price_text(12_345_678)), ("1".to_string(), "9999999".to_string(), "12M".to_string()));
    }

    #[test]
    fn grown_grid_cells_are_whole_pixels() {
        // (the wear view's cells grown to fill a width: 47 with 11 and 9 between, at 1.79 times)
        let mut g = GridMode::new(-1, 3);
        g.columns = Some(3);
        g.spacing = (11.0, 9.0);
        g.scale = 1.79;
        assert_eq!((g.step(), g.cell_px(), g.border()), ((105.0, 102.0), (84.0, 84.0), 10.0));
        assert_eq!(g.place((2, 4)), (10.0 + 210.0, 10.0 + 408.0));
        // (a point in a cell, and one in the room between two)
        assert_eq!((g.cell_at(Point::new(10.0 + 105.0 + 83.0, 12.0)), g.cell_at(Point::new(10.0 + 105.0 + 85.0, 12.0))), (Some((1, 0)), None));
        // (its size: three columns and five labelled rows, the last without the room after it)
        g.labels = vec![((2, 4), String::new())];
        let r = Rows::new(Some(g.clone()));
        assert_eq!(r.grid_size(&g, None), Point::new(20.0 + 3.0 * 105.0 - 21.0, 20.0 + 5.0 * 102.0 - 18.0));
    }

    #[test]
    fn a_grid_not_arranged_keeps_its_items_columns() {
        // (`RecalcVirtualSize`: without auto arrange the grid is as wide as the view, or as the items' cells reach; an
        // item in the fifth column stays there in a view three columns wide)
        let mut g = GridMode::new(21, 3);
        g.auto_arrange = false;
        let mut r = Rows::new(Some(g.clone()));
        r.items = vec![Item { pos: Some((4, 1)), ..item(1, "a") }];
        g.used_columns = 5;
        assert_eq!((g.view_cols(), g.cols()), (3, 5));
        assert_eq!(r.item_cell(&g, 0), (4, 1));
        assert_eq!(r.grid_size(&g, None).x, 12.0 + 5.0 * 58.0 - 11.0);
        assert_eq!(g.cell_at(Point::new(6.0 + 4.0 * 58.0 + 1.0, 6.0 + 58.0 + 1.0)), Some((4, 1)));
        // (arranged, the view's own columns)
        g.auto_arrange = true;
        assert_eq!(g.cols(), 3);
    }

    /// The slots of a grid whose items stand in cells of their own (`RecalcVirtualSize` 0x10134944 from `FrameSized`,
    /// `UpdateBackgroundSurfaces` 0x101340ff): their columns come from the rows the items reach.
    #[test]
    fn a_placed_grids_slots_follow_its_items_rows() {
        // (a bag of 21, its items three to a row down six rows, in a view four columns wide: three by seven)
        assert_eq!(virtual_cells(21, 4, (3, 6)), (3, 7));
        // (down five rows: four columns hold them; in two rows: up to ten columns, six rows in the view's four)
        assert_eq!(virtual_cells(21, 4, (3, 5)), (4, 6));
        assert_eq!(virtual_cells(21, 4, (3, 2)), (10, 6));
        // (nothing in it: every slot may stand in one row)
        assert_eq!(virtual_cells(21, 3, (0, 0)), (21, 7));
        assert_eq!(virtual_cells(30, 5, (5, 6)), (5, 6));
        // (an item past where the slots end keeps its column and its row)
        assert_eq!(virtual_cells(21, 3, (5, 9)), (5, 9));

        let mut g = GridMode::new(21, 4);
        g.auto_arrange = false;
        (g.used_columns, g.used_rows) = (3, 6);
        let r = Rows::new(Some(g.clone()));
        assert_eq!((g.view_cols(), g.cols(), r.slot_rows(&g)), (4, 3, (7, 3)));
        assert_eq!(r.grid_size(&g, None), g.cells_size((3, 7)));
        // (the last row is cut to what the 21 leave over in four columns)
        (g.used_columns, g.used_rows) = (3, 5);
        assert_eq!((g.cols(), r.slot_rows(&g)), (4, (6, 1)));
        assert!(r.has_slot(&g, (3, 4)) && r.has_slot(&g, (0, 5)) && !r.has_slot(&g, (1, 5)));
        // (arranged: the 21 along the view's columns)
        g.auto_arrange = true;
        assert_eq!((g.cols(), r.slot_rows(&g)), (4, (6, 1)));
        // (without a most: no slots but its items' and the rows it fills)
        let mut g = GridMode::new(-1, 4);
        g.auto_arrange = false;
        assert_eq!(Rows::new(Some(g.clone())).slot_rows(&g), (0, 0));
    }

    /// An effect picture is never drawn whole: a full share is its coloured half alone, a quarter left is the coloured
    /// half squeezed into the first quarter and the grey half's last three quarters after it (FUN_1003f9ea).
    #[test]
    fn effect_pictures_draw_as_two_halves() {
        let at = egui::Rect::from_min_size(egui::pos2(10.0, 0.0), egui::vec2(40.0, 24.0));
        let [(a, ua), (b, _)] = halves(at, 1.0);
        assert_eq!((a, ua.max.x, b.width()), (at, 0.5, 0.0));
        let [(a, ua), (b, ub)] = halves(at, 0.25);
        assert_eq!((a.max.x, ua.max.x), (20.0, 0.125));
        assert_eq!((b.min.x, b.max.x, ub.min.x, ub.max.x), (20.0, 50.0, 0.625, 1.0));
    }

    #[test]
    fn grid_cells() {
        // (a 360-wide view holds six 58-apart columns; the bank's 102 slots are 17 rows)
        assert_eq!(grid::columns(360.0), 6);
        assert_eq!(grid::columns(10.0), 1);
        assert_eq!(grid::place(7, 6), (6.0 + 58.0, 6.0 + 58.0));
        // (the columns stand in the middle of a width they do not fill: 5 columns, 279 across, in 320; the cell under a
        // point follows)
        let mut g = GridMode::new(30, 5);
        // (as made, a width of five steps and the two borders: 302, the columns 279 across, so 11 in)
        assert_eq!(g.place((0, 0)), (11.0, 6.0));
        g.width = 320.0;
        assert_eq!((g.cols(), g.left()), (5, 20.0));
        assert_eq!(g.place((1, 0)), (20.0 + 58.0, 6.0));
        assert_eq!(g.cell_at(Point::new(21.0, 7.0)), Some((0, 0)));
        assert_eq!(g.cell_at(Point::new(10.0, 7.0)), None);
        // (a fixed number of columns, the wear view's, starts at the edge as it did)
        g.columns = Some(3);
        assert_eq!(g.left(), 6.0);
        assert_eq!(grid::size(102, 6), (12.0 + 6.0 * 58.0 - 11.0, 12.0 + 17.0 * 58.0 - 11.0));
        let mut g = GridMode::new(102, 6);
        g.width = 360.0;
        let mut r = Rows::new(Some(g));
        r.items = vec![item(1, "a"), item(2, "b")];
        // (six columns, 337 across, in 360: the first starts 11 in)
        assert_eq!(r.at(Point::new(11.0 + 58.0 + 3.0, 10.0)), Some(1));
        assert_eq!(r.at(Point::new(11.0 + 50.0, 10.0)), None);
        assert_eq!(r.at(Point::new(11.0 + 2.0 * 58.0, 10.0)), None);
        r.mouse(Mouse::Down, Point::new(15.0, 10.0));
        assert_eq!(r.mouse(Mouse::Move, Point::new(25.0, 10.0)), Some(Signal::ItemDragged(1)));
        assert_eq!(r.mouse(Mouse::Up { inside: true }, Point::new(25.0, 10.0)), None);
        // (a list of clicks only, an item list: a press that moves is no drag; let go on the cell it went down on
        // it is a click, on another nothing)
        r.click_only = true;
        r.last_click = None;
        r.mouse(Mouse::Down, Point::new(15.0, 10.0));
        assert_eq!(r.mouse(Mouse::Move, Point::new(25.0, 10.0)), None);
        assert_eq!(r.mouse(Mouse::Up { inside: true }, Point::new(25.0, 10.0)), Some(Signal::ItemClicked(1, 1)));
        r.mouse(Mouse::Down, Point::new(15.0, 10.0));
        assert_eq!(r.mouse(Mouse::Move, Point::new(11.0 + 58.0 + 3.0, 10.0)), None);
        assert_eq!(r.mouse(Mouse::Up { inside: true }, Point::new(11.0 + 58.0 + 3.0, 10.0)), None);
    }

    fn item(id: i64, from: &str) -> Item {
        Item { id, cells: vec![(1, CellView::Text(from.into()))], keys: vec![(1, from.into())], ..Default::default() }
    }

    #[test]
    fn columns_and_sorting() {
        let mut tree = Tree::default();
        let id = create(&mut tree, "list");
        add_column(&mut tree, id, 0, "Icon", 16.0, SORTABLE);
        add_column(&mut tree, id, 1, "From", 96.0, 0xe);
        // (the first sortable column is the sort column)
        assert_eq!(sort_state(&tree, id), (0, 0));
        let (places, width) = places(&columns(&tree, id));
        assert_eq!(places, vec![(0, 0.0, 16.0), (1, 22.0, 96.0)]);
        assert_eq!(width, 118.0);
        set_items(&mut tree, id, vec![item(1, "b"), item(2, "c"), item(3, "a")]);
        set_sort(&mut tree, id, 1, 0);
        assert_eq!(items(&tree, id).iter().map(|i| i.id).collect::<Vec<_>>(), [3, 1, 2]);
        // (clicking the sort column's label again turns the order round)
        let header = tree.control::<MultiList>(id).unwrap().header;
        tree.signals.push((header, Signal::ColumnSelected(1)));
        take_signals(&mut tree);
        assert_eq!(sort_state(&tree, id), (1, 1));
        assert_eq!(items(&tree, id).iter().map(|i| i.id).collect::<Vec<_>>(), [2, 1, 3]);
        tree.signals.push((header, Signal::ColumnResized(1, 2.0)));
        take_signals(&mut tree);
        assert_eq!(columns(&tree, id)[1].width, 5.0);
    }

    #[test]
    fn a_key_of_the_rows_alone_orders_them() {
        // (this client's order by kind, `tidy.rs`: a key from `KEY_ONLY` on needs no column; a column's number
        // without a sortable column is still refused)
        let mut tree = Tree::default();
        let id = create(&mut tree, "list");
        add_column(&mut tree, id, 1, "Name", 96.0, 0xe);
        let row = |id: i64, name: &str, kind: u8| Item { keys: vec![(1, name.into()), (crate::tidy::KIND_COLUMN, crate::tidy::kind_key(kind, name, 1))], ..item(id, name) };
        set_items(&mut tree, id, vec![row(1, "rock", crate::tidy::OTHER), row(2, "sword", crate::tidy::WEAPON), row(3, "boots", crate::tidy::ARMOUR), row(4, "axe", crate::tidy::WEAPON)]);
        set_sort(&mut tree, id, 7, 0);
        assert_eq!(sort_state(&tree, id), (1, 0));
        set_sort(&mut tree, id, crate::tidy::KIND_COLUMN, 0);
        assert_eq!(sort_state(&tree, id), (crate::tidy::KIND_COLUMN, 0));
        assert_eq!(items(&tree, id).iter().map(|i| i.id).collect::<Vec<_>>(), [4, 2, 3, 1]);
        set_sort(&mut tree, id, crate::tidy::KIND_COLUMN, 1);
        assert_eq!(items(&tree, id).iter().map(|i| i.id).collect::<Vec<_>>(), [1, 3, 2, 4]);
    }

    #[test]
    fn rows_are_nineteen_apart() {
        let mut r = Rows::new(None);
        r.items = vec![item(1, "a"), item(2, "b")];
        assert_eq!(r.at(Point::new(5.0, 3.0)), Some(0));
        assert_eq!(r.at(Point::new(5.0, 16.0)), None);
        assert_eq!(r.at(Point::new(5.0, 20.0)), Some(1));
        r.mouse(Mouse::Down, Point::new(5.0, 20.0));
        assert_eq!(r.mouse(Mouse::Up { inside: true }, Point::new(5.0, 21.0)), Some(Signal::ItemClicked(2, 1)));
        r.mouse(Mouse::Down, Point::new(5.0, 20.0));
        assert_eq!(r.mouse(Mouse::Up { inside: true }, Point::new(5.0, 21.0)), Some(Signal::ItemClicked(2, 2)));
    }
}
