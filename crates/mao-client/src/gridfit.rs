//! Windows of a grid held to its cells. This client's own: the original's grids follow their windows, which size
//! freely (`docs/INVENTORY_ORIGINAL.md`: no `SetViewCellCounts` for the containers), so a window dragged past its
//! slots shows bare room, and one between two widths has part of a cell's room beside its columns. The user,
//! 2026-12-12: "inventory and bank windows can extend past the max number of slots and padding still seems can we
//! clean that up? ... NCU should have a set default amount with another row added if need be. Nano window too."
//!
//! * [`Rule::Slots`], the containers (the inventory, the bank, bags, what is looted): the window is no wider than
//!   its slots' columns and no taller than their rows; let go, it comes to whole columns and whole rows, with a
//!   bar's room beside them while rows are left out. The columns and rows are the original's own
//!   (`multilist::virtual_cells`, `MultiListView_c::RecalcVirtualSize`): where items stand in cells of their own the
//!   columns come from the rows those reach, so the slots the grid draws and the window round them agree.
//! * [`Rule::Rows`], the NCU: the window is as tall as its rows, `least` of them to start with and one more for each
//!   the items need, up to what the screen (or the rollup column) holds; its width comes to whole columns.
//! * [`Rule::Scrolled`], the nano programs: the window is as tall as it is made, in whole rows, from one to all of
//!   them, with a bar's room beside them while rows are left out; its width comes to whole columns. (Until
//!   2027-01-02 it was a [`Rule::Rows`] window. The user that day: "nano program should scrollable and not have
//!   programs keeping the window": a character with some hundreds of programs had a window as tall as the screen
//!   that could not be made smaller.)
//!
//! A window asks for its [`Limits`] before it is shown ([`limits`]), from what it measured the frame before
//! ([`note`]); they are egui's least and most sizes of the whole window. List mode has none.

use crate::gui::multilist::{GridMeasure, virtual_cells};

/// How a window follows its grid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rule {
    /// Held to its slots, `cells` of them, in no fewer than `least` columns and rows (one by one for a container
    /// with a number of places; three by three for what is looted, which has none: the user, 2026-12-21).
    Slots { cells: usize, least: (usize, usize) },
    /// As tall as its rows, no fewer than `least`.
    Rows { least: usize },
    /// As tall as it is made, in whole rows; its grid has no fewer than `least` rows of slots.
    Scrolled { least: usize },
}

/// The least and most sizes of the whole window, its frame included.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    pub min: egui::Vec2,
    pub max: egui::Vec2,
}

/// The rows a grid's cells make in `cols` columns. A container's are the original's ([`virtual_cells`]: what its
/// slots take in the columns the view shows of its own, no fewer than its items' cells reach); a rows window's its
/// cells along the columns, no fewer than its least.
fn rows_in(m: &GridMeasure, rule: Rule, cols: usize) -> usize {
    match rule {
        Rule::Slots { least, .. } => virtual_cells(m.held, cols, m.used).1.max(least.1).max(1),
        Rule::Rows { least } | Rule::Scrolled { least } => m.held.div_ceil(cols.max(m.used.0).max(1)).max(m.used.1).max(least).max(1),
    }
}

/// The limits of a window whose grid measured `m`, with `around` between the window's size and the grid's scroll
/// view (the frame and whatever else the window holds). `settled`: nothing is held by the pointer, so the window
/// comes to whole cells; else it follows the pointer within its bounds. `room` is the height the window may take.
///
/// All of it is reckoned from the view's size alone: the columns its width holds, the rows they make, and from
/// those whether a bar stands beside the cells (rows left out) or under them (items placed past the columns), so
/// that the size it comes to is one it stays at.
pub fn limits_of(m: &GridMeasure, around: egui::Vec2, rule: Rule, settled: bool, room: f32) -> Limits {
    let across = |cols: usize, bar: bool| around.x + m.pad.x + m.edge.x + cols as f32 * m.step.x + if bar { m.bar } else { 0.0 };
    let down = |rows: usize, bar: bool| around.y + m.pad.y + m.edge.y + rows as f32 * m.step.y + if bar { m.bar } else { 0.0 };
    // (the view's room for cells with no bar)
    let (wide, high) = (m.view.x - m.pad.x, m.view.y - m.pad.y);
    // (the most columns: a container's slots stand in no more than the original gives them, all of them in a row
    // while its items are arranged, and `held / the rows its items reach` where they stand in cells of their own)
    let most_cols = match rule {
        Rule::Slots { cells, least } => virtual_cells(m.held, 1, m.used).0.min(cells.max(m.used.0)).max(least.0).max(1),
        Rule::Rows { .. } | Rule::Scrolled { .. } => usize::MAX,
    };
    // (the fewest columns and rows the window shows)
    let fewest = match rule {
        Rule::Slots { least, .. } => (least.0.max(1), least.1.max(1)),
        Rule::Rows { .. } | Rule::Scrolled { .. } => (1, 1),
    };
    // (the columns the width holds, and whether those are more than the slots stand in: a window left wider than
    // its slots, by items moved into more rows or by an older layout, is brought in to them)
    let held_across = ((wide / m.step.x).floor() as usize).max(1);
    let brought_in = held_across > most_cols;
    let all = |rows: usize, under: bool| rows.min((((room - down(0, under)) / m.step.y).floor() as usize).max(1));
    // (in so many columns: the rows the cells make, the rows shown, and whether a bar stands under them)
    let fit = |cols: usize| {
        let rows = rows_in(m, rule, cols);
        let under = m.used.0 > cols;
        let shown = match rule {
            // (a window brought in to its slots' columns shows all their rows, as far as the room holds them: the
            // height it had was for other columns)
            Rule::Slots { .. } if brought_in => all(rows, under),
            // (the rows in view, to the nearest whole one)
            Rule::Slots { .. } => (((high - if under { m.bar } else { 0.0 } - m.edge.y) / m.step.y).round() as usize).clamp(fewest.1.min(rows), rows),
            // (every row, as far as the room holds them: past that the grid's own bar)
            Rule::Rows { .. } => all(rows, under),
            // (the rows in view, to the nearest whole one, as far as the room holds them)
            Rule::Scrolled { .. } => all((((high - if under { m.bar } else { 0.0 } - m.edge.y) / m.step.y).round() as usize).clamp(1, rows), under),
        };
        (rows, shown, under)
    };
    // (the columns the width holds; with rows left out the bar's room is added beside them: a window made shorter by
    // its lower edge keeps its columns and grows by the bar, it does not lose a column to it)
    let cols = held_across.min(most_cols).max(fewest.0);
    let (rows, shown, under) = fit(cols);
    let beside = shown < rows;
    let size = egui::vec2(across(cols, beside), down(shown, under));
    if settled {
        return Limits { min: size, max: size };
    }
    match rule {
        Rule::Slots { .. } => {
            let most = egui::vec2(across(most_cols, false), down(rows, under));
            Limits { min: egui::vec2(across(fewest.0, true), down(fewest.1, false)).min(most), max: most }
        }
        Rule::Rows { .. } => Limits { min: egui::vec2(across(1, true), size.y), max: egui::vec2(f32::INFINITY, size.y) },
        Rule::Scrolled { .. } => Limits { min: egui::vec2(across(1, true), down(1, false)), max: egui::vec2(f32::INFINITY, down(all(rows, under), under)) },
    }
}

/// What a window measured when it was last shown: its whole size and its grid.
#[derive(Clone, Copy)]
struct Noted {
    size: egui::Vec2,
    grid: GridMeasure,
    /// What stands around the grid's view (the frame, a row of buttons) measured the same as the time before.
    steady: bool,
}

/// Whether a window measured the same room around its grid's view twice running. A window's first layout can
/// measure less than the next (the nano programs' school buttons stand in one row until their widths are known,
/// then in two), and a height reckoned in rows from that view is a row off: a window that is as tall as it is made
/// ([`Rule::Scrolled`]) waits for the measure to hold.
fn steady(before: Option<(egui::Vec2, egui::Vec2)>, size: egui::Vec2, view: egui::Vec2) -> bool {
    before.is_some_and(|(s, v)| s - v == size - view)
}

fn key(name: &str) -> egui::Id {
    egui::Id::unique(("gridfit", name))
}

/// The limits of the window `name` this frame, from what it measured last frame; none before it has been shown.
/// `room` is the height it may take (the screen's, or its rollup column's).
pub fn limits(ctx: &egui::Context, name: &str, rule: Rule, room: f32) -> Option<Limits> {
    let noted = ctx.data(|d| d.get_temp::<Noted>(key(name)))?;
    if matches!(rule, Rule::Scrolled { .. }) && !noted.steady {
        return None;
    }
    // (whole pixels: a size the mouse left between two keeps its fraction, the view does not)
    let around = (noted.size - noted.grid.view).max(egui::Vec2::ZERO).floor();
    let limits = limits_of(&noted.grid, around, rule, !ctx.input(|i| i.pointer.any_down()), room);
    // (`MAO_FIT_TRACE=1`: what each window measured and is held to, each frame)
    if std::env::var_os("MAO_FIT_TRACE").is_some() {
        eprintln!("gridfit: {name}: size {:?} grid {:?} -> {limits:?}", noted.size, noted.grid);
        // (`MAO_FIT_TRACE=off`: traced only, the windows sized as egui sizes them, to tell the two apart)
        if std::env::var("MAO_FIT_TRACE").is_ok_and(|v| v == "off") {
            return None;
        }
    }
    Some(limits)
}

/// Notes what the window `name` measured this frame: its whole size as shown (none: not shown) and its grid (none: in
/// list mode). Without both the window has no limits next frame.
///
/// A pass egui has asked to throw away is not noted: when the mouse takes a window's edge, egui lays the window out
/// once at its least width to learn what its content needs (`Resize`'s sizing pass), and the grid measured in that
/// pass is one column wide; noted, it had the window a row per item tall for a frame.
pub fn note(ctx: &egui::Context, name: &str, size: Option<egui::Vec2>, grid: Option<GridMeasure>) {
    if ctx.output(|o| o.requested_discard()) {
        return;
    }
    ctx.data_mut(|d| match size.zip(grid) {
        Some((size, grid)) => {
            let before = d.get_temp::<Noted>(key(name)).map(|n| (n.size, n.grid.view));
            d.insert_temp(key(name), Noted { size, grid, steady: steady(before, size, grid.view) });
        }
        None => {
            d.remove::<Noted>(key(name));
        }
    });
}

/// The limits put on an egui window.
pub fn apply(w: egui::Window<'static>, limits: Option<Limits>) -> egui::Window<'static> {
    // (`MAO_FIT_START=<wide>x<high>`: the size every such window starts at, for a picture of one let go at an odd size)
    let w = match std::env::var("MAO_FIT_START").ok().and_then(|v| v.split_once('x').and_then(|(x, y)| Some(egui::vec2(x.trim().parse().ok()?, y.trim().parse().ok()?)))) {
        Some(size) => w.default_size(size),
        None => w,
    };
    match limits {
        Some(l) => w.min_size(l.min).max_size(l.max),
        None => w,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A grid of 47 by 47 cells, 58 apart, in a scroll view `view` in size with nothing round its cells and bars 17
    /// wide: `held` cells, its items' own cells reaching `used`.
    fn grid(view: (f32, f32), held: usize, used: (usize, usize)) -> GridMeasure {
        GridMeasure { view: view.into(), pad: egui::Vec2::ZERO, bar: 17.0, step: egui::vec2(58.0, 58.0), edge: egui::vec2(1.0, 1.0), held, used }
    }

    const FRAME: egui::Vec2 = egui::vec2(20.0, 34.0);
    const SLOTS: Rule = Rule::Slots { cells: 30, least: (1, 1) };

    fn size(cols: f32, rows: f32) -> egui::Vec2 {
        egui::vec2(20.0 + 1.0 + cols * 58.0, 34.0 + 1.0 + rows * 58.0)
    }

    /// The inventory's 30 slots: no taller than the rows they make in its columns, no wider than 30 in a row.
    #[test]
    fn a_container_is_no_larger_than_its_slots() {
        let l = limits_of(&grid((300.0, 500.0), 30, (0, 0)), FRAME, SLOTS, false, 2000.0);
        assert_eq!(l.max, size(30.0, 6.0));
        // (let go taller than its six rows: just the cells, no bar's room)
        let l = limits_of(&grid((300.0, 500.0), 30, (0, 0)), FRAME, SLOTS, true, 2000.0);
        assert_eq!((l.min, l.max), (size(5.0, 6.0), size(5.0, 6.0)));
        // (wider than all of them in a row: 30 columns, one row)
        let l = limits_of(&grid((2500.0, 200.0), 30, (0, 0)), FRAME, SLOTS, true, 2000.0);
        assert_eq!(l.min, size(30.0, 1.0));
    }

    /// Let go between rows, the window comes to the nearest whole row, and keeps a bar's room while rows are left out.
    #[test]
    fn a_container_comes_to_whole_rows() {
        let bar = egui::vec2(17.0, 0.0);
        let l = limits_of(&grid((1.0 + 5.0 * 58.0 + 17.0, 1.0 + 3.4 * 58.0), 30, (0, 0)), FRAME, SLOTS, true, 2000.0);
        assert_eq!(l.min, size(5.0, 3.0) + bar);
        let l = limits_of(&grid((1.0 + 5.0 * 58.0 + 17.0, 1.0 + 3.6 * 58.0), 30, (0, 0)), FRAME, SLOTS, true, 2000.0);
        assert_eq!(l.min, size(5.0, 4.0) + bar);
        // (never less than a row; made shorter by its lower edge it keeps its columns and grows by the bar's room)
        let l = limits_of(&grid((1.0 + 5.0 * 58.0, 10.0), 30, (0, 0)), FRAME, SLOTS, true, 2000.0);
        assert_eq!(l.min, size(5.0, 1.0) + bar);
    }

    /// The size a window comes to is one it stays at: measured again there, it comes to the same.
    #[test]
    fn the_size_it_comes_to_holds() {
        for view in [(300.0, 500.0), (292.0, 345.0), (200.0, 90.0), (640.0, 130.0), (75.0, 400.0)] {
            for used in [(0, 0), (5, 6), (8, 2)] {
                let m = grid(view, 30, used);
                let first = limits_of(&m, FRAME, SLOTS, true, 2000.0).min;
                let again = limits_of(&GridMeasure { view: first - FRAME, ..m }, FRAME, SLOTS, true, 2000.0).min;
                assert_eq!(first, again, "{view:?} {used:?}");
            }
        }
    }

    /// Items placed by hand past the view's columns keep their cells: a bar under them, and their rows counted.
    #[test]
    fn a_container_keeps_room_for_placed_items() {
        let l = limits_of(&grid((1.0 + 4.0 * 58.0, 1.0 + 6.0 * 58.0 + 17.0), 30, (5, 6)), FRAME, SLOTS, true, 2000.0);
        assert_eq!(l.min, size(4.0, 6.0) + egui::vec2(0.0, 17.0));
    }

    /// Items in cells of their own decide the slots' columns, as in the original: 30 slots with items down six rows
    /// stand five to a row however wide the window is let go.
    #[test]
    fn a_container_is_no_wider_than_its_slots_columns() {
        let l = limits_of(&grid((700.0, 700.0), 30, (5, 6)), FRAME, SLOTS, true, 2000.0);
        assert_eq!(l.min, size(5.0, 6.0));
        // (in three rows of five: up to ten columns, whose 30 slots make three rows)
        let l = limits_of(&grid((2500.0, 700.0), 30, (5, 3)), FRAME, SLOTS, true, 2000.0);
        assert_eq!(l.min, size(10.0, 3.0));
        // (in one row: as an arranged grid, every slot in a row)
        let l = limits_of(&grid((2500.0, 700.0), 30, (4, 1)), FRAME, SLOTS, true, 2000.0);
        assert_eq!(l.min, size(30.0, 1.0));
    }

    /// The bag the user showed (2026-12-12): 21 slots, its items three to a row down six rows, its window let go
    /// four columns wide. It comes to three columns and seven rows, the original's slots for it.
    #[test]
    fn a_bag_with_items_down_six_rows_is_three_columns() {
        let bag = Rule::Slots { cells: 21, least: (1, 1) };
        let l = limits_of(&grid((1.0 + 4.0 * 58.0, 1.0 + 6.0 * 58.0), 21, (3, 6)), FRAME, bag, true, 2000.0);
        assert_eq!((l.min, l.max), (size(3.0, 7.0), size(3.0, 7.0)));
        // (its items in the first five rows: four columns hold them, 21 slots in six rows)
        let l = limits_of(&grid((1.0 + 4.0 * 58.0, 1.0 + 6.0 * 58.0), 21, (3, 5)), FRAME, bag, true, 2000.0);
        assert_eq!(l.min, size(4.0, 6.0));
    }

    /// What is looted (a corpse's remains, another's bag) has no number of places, and its window is no smaller than
    /// three columns and three rows however little is in it (the user, 2026-12-21: until then a corpse with one
    /// thing in it came to a window one cell wide, too narrow for its title).
    #[test]
    fn what_is_looted_is_no_smaller_than_three_by_three() {
        let looted = |cells| Rule::Slots { cells, least: (3, 3) };
        // (one item, the window let go one cell in size: three by three)
        let l = limits_of(&grid((1.0 + 58.0, 1.0 + 58.0), 1, (0, 0)), FRAME, looted(9), true, 2000.0);
        assert_eq!((l.min, l.max), (size(3.0, 3.0), size(3.0, 3.0)));
        // (nor is it dragged smaller, or larger while that holds all of it)
        let l = limits_of(&grid((1.0 + 3.0 * 58.0, 1.0 + 3.0 * 58.0), 1, (0, 0)), FRAME, looted(9), false, 2000.0);
        assert_eq!((l.min, l.max), (size(3.0, 3.0), size(3.0, 3.0)));
        // (twelve items three to a row: four rows, or let go shorter three with a bar's room beside them)
        let l = limits_of(&grid((1.0 + 3.0 * 58.0, 1.0 + 4.0 * 58.0), 12, (0, 0)), FRAME, looted(12), true, 2000.0);
        assert_eq!(l.min, size(3.0, 4.0));
        let l = limits_of(&grid((1.0 + 3.0 * 58.0 + 17.0, 1.0 + 58.0), 12, (0, 0)), FRAME, looted(12), true, 2000.0);
        assert_eq!(l.min, size(3.0, 3.0) + egui::vec2(17.0, 0.0));
        // (wider: six to a row is two rows of items, shown in three)
        let l = limits_of(&grid((1.0 + 6.0 * 58.0, 1.0 + 2.0 * 58.0), 12, (0, 0)), FRAME, looted(12), true, 2000.0);
        assert_eq!(l.min, size(6.0, 3.0));
        // (and the size it comes to holds)
        for view in [(59.0, 59.0), (300.0, 500.0), (200.0, 90.0), (75.0, 400.0)] {
            for held in [0, 1, 9, 10, 12] {
                let m = grid(view, held, (0, 0));
                let first = limits_of(&m, FRAME, looted(held.max(9)), true, 2000.0).min;
                let again = limits_of(&GridMeasure { view: first - FRAME, ..m }, FRAME, looted(held.max(9)), true, 2000.0).min;
                assert_eq!(first, again, "{view:?} {held}");
                assert!(first.x >= size(3.0, 3.0).x && first.y >= size(3.0, 3.0).y, "{view:?} {held}: {first:?}");
            }
        }
    }

    /// The NCU: two rows to start with, another for each its nanos need, and no more than the room holds.
    #[test]
    fn a_rows_window_is_as_tall_as_its_rows() {
        let rule = Rule::Rows { least: 2 };
        let l = limits_of(&grid((233.0, 300.0), 3, (0, 0)), FRAME, rule, true, 2000.0);
        assert_eq!((l.min, l.max), (size(4.0, 2.0), size(4.0, 2.0)));
        let l = limits_of(&grid((233.0, 10.0), 10, (0, 0)), FRAME, rule, true, 2000.0);
        assert_eq!(l.min, size(4.0, 3.0));
        // (the height is held while the width is dragged)
        let l = limits_of(&grid((233.0, 10.0), 10, (0, 0)), FRAME, rule, false, 2000.0);
        assert_eq!((l.min.y, l.max.y, l.max.x), (size(4.0, 3.0).y, size(4.0, 3.0).y, f32::INFINITY));
        // (room for five rows only: five, and the bar's room beside them)
        let l = limits_of(&grid((233.0, 10.0), 33, (0, 0)), FRAME, rule, true, size(4.0, 5.0).y + 20.0);
        assert_eq!(l.min, size(4.0, 5.0) + egui::vec2(17.0, 0.0));
    }

    /// The room around the view has to measure the same twice before a scrolled window is held to rows: the nano
    /// programs' first layout has its view 24 taller than the second, which took a row off the docked page.
    #[test]
    fn a_measure_holds_when_it_comes_twice() {
        let (size, first, second) = (egui::vec2(240.0, 178.0), egui::vec2(233.0, 145.0), egui::vec2(233.0, 121.0));
        assert!(!steady(None, size, first));
        assert!(!steady(Some((size, first)), size, second));
        assert!(steady(Some((size, second)), size, second));
        // (a window sized by the mouse keeps its surroundings: still steady)
        assert!(steady(Some((size, second)), egui::vec2(240.0, 220.0), egui::vec2(233.0, 163.0)));
    }

    /// The nano programs: the window keeps the height it is given, in whole rows, however many programs there are,
    /// with a bar's room beside them while rows are left out; it is dragged down to one row and up to all of them.
    #[test]
    fn a_scrolled_window_is_as_tall_as_it_is_made() {
        let rule = Rule::Scrolled { least: 3 };
        let bar = egui::vec2(17.0, 0.0);
        // (200 programs four to a row are 50 rows: let go at three and a bit, it is three rows and a bar)
        let l = limits_of(&grid((1.0 + 4.0 * 58.0 + 17.0, 1.0 + 3.3 * 58.0), 200, (0, 0)), FRAME, rule, true, 2000.0);
        assert_eq!((l.min, l.max), (size(4.0, 3.0) + bar, size(4.0, 3.0) + bar));
        // (dragged: from one row to all fifty, as far as the room holds them)
        let l = limits_of(&grid((1.0 + 4.0 * 58.0 + 17.0, 1.0 + 3.3 * 58.0), 200, (0, 0)), FRAME, rule, false, 20000.0);
        assert_eq!((l.min.y, l.max.y, l.max.x), (size(4.0, 1.0).y, size(4.0, 50.0).y, f32::INFINITY));
        let l = limits_of(&grid((1.0 + 4.0 * 58.0 + 17.0, 1.0 + 3.3 * 58.0), 200, (0, 0)), FRAME, rule, false, size(4.0, 9.0).y + 20.0);
        assert_eq!(l.max.y, size(4.0, 9.0).y);
        // (few programs: the three rows of slots its grid has are all it grows to, with no bar; shorter, a bar)
        let l = limits_of(&grid((1.0 + 4.0 * 58.0, 600.0), 5, (0, 0)), FRAME, rule, true, 2000.0);
        assert_eq!(l.min, size(4.0, 3.0));
        let l = limits_of(&grid((1.0 + 4.0 * 58.0, 1.0 + 58.0), 5, (0, 0)), FRAME, rule, true, 2000.0);
        assert_eq!(l.min, size(4.0, 1.0) + bar);
        // (and the size it comes to holds)
        for view in [(300.0, 500.0), (292.0, 345.0), (200.0, 90.0), (640.0, 130.0), (75.0, 400.0)] {
            for held in [0, 5, 40, 200] {
                let m = grid(view, held, (0, 0));
                let first = limits_of(&m, FRAME, rule, true, 2000.0).min;
                let again = limits_of(&GridMeasure { view: first - FRAME, ..m }, FRAME, rule, true, 2000.0).min;
                assert_eq!(first, again, "{view:?} {held}");
            }
        }
    }
}
