//! The game across monitors: which monitors are chosen to play on, the span one window takes over them, what a click
//! in the settings' picture of the desk does, and the room a framed window has on them. The client's own (the original
//! draws on one adapter in full screen, and its framed window is the size of the display's setting): `[window]
//! monitors = all` or a list such as `2,3` with the borderless mode puts one window without a frame over the chosen
//! monitors (`viewer::apply_mode`).
//!
//! The game is one window, so the monitors it covers are a row: side by side, each touching the last and standing
//! beside it for at least half its height (they need not be of one height: a laptop's screen beside two others is a
//! row); where there are none, the same one above the other. `span_height = shared` takes the height all of them
//! share, so there is a monitor behind every part of the window and nothing of the interface can stand where no
//! monitor shows it; `fill` takes the rectangle round them all, which fills every monitor and lets the picture's edge
//! fall off the smaller ones.
//!
//! `MAO_MONITORS=x,y,w,h;x,y,w,h` names monitors in place of the system's, to try a span on a machine with one.

use std::sync::atomic::{AtomicU32, Ordering};

use crate::settings::WindowMode;

/// A rectangle of the desktop in pixels: left, top, width, height.
pub type Rect = (i32, i32, u32, u32);

/// The monitors chosen to play on in the borderless and full-screen modes (`[window] monitors`): the one the window
/// is on, every monitor of its row, or the system's monitors by number (from 1, in the system's order).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Chosen {
    #[default]
    Own,
    All,
    List(Vec<u32>),
}

/// `[window] monitors` as the settings' file has it: `own`, `all`, or the numbers with commas between.
pub fn chosen_text(chosen: &Chosen) -> String {
    match chosen {
        Chosen::Own => "own".to_string(),
        Chosen::All => "all".to_string(),
        Chosen::List(numbers) => numbers.iter().map(u32::to_string).collect::<Vec<_>>().join(","),
    }
}

/// `[window] monitors` read: `own` (or nothing, or 0), `all`, or numbers from 1 to 16 with commas between, each
/// taken once; `None` for anything else.
pub fn chosen_from_text(text: &str) -> Option<Chosen> {
    let text = text.trim();
    if text.eq_ignore_ascii_case("own") || text == "0" {
        return Some(Chosen::Own);
    }
    if text.eq_ignore_ascii_case("all") {
        return Some(Chosen::All);
    }
    let mut numbers = Vec::new();
    for part in text.split(',').map(str::trim).filter(|part| !part.is_empty()) {
        let n = part.parse::<u32>().ok().filter(|n| (1..=16).contains(n))?;
        if !numbers.contains(&n) {
            numbers.push(n);
        }
    }
    Some(if numbers.is_empty() { Chosen::Own } else { Chosen::List(numbers) })
}

/// The setting's earlier form, `[window] monitor`: 0 the window's own monitor, n the system's n-th (16 at most),
/// `span` every monitor of the row at the height they share, `span-fill` every one of them filled (which also says
/// the height: the second value).
pub fn chosen_from_old(text: &str) -> Option<(Chosen, Option<bool>)> {
    let text = text.trim();
    if text.eq_ignore_ascii_case("span") {
        return Some((Chosen::All, Some(false)));
    }
    if text.eq_ignore_ascii_case("span-fill") {
        return Some((Chosen::All, Some(true)));
    }
    let n = text.parse::<u32>().ok()?.min(16);
    Some((if n == 0 { Chosen::Own } else { Chosen::List(vec![n]) }, None))
}

/// The monitors a span takes: the rectangle all of them share along the row (`rect`), the rectangle round them all
/// (`bounds`), the monitors by their place in the list given, and whether they stand side by side (false: one above
/// the other). A lone monitor is a row of one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub rect: Rect,
    pub bounds: Rect,
    pub members: Vec<usize>,
    pub row: bool,
}

impl Span {
    /// The rectangle the window takes: round every monitor, or what they share.
    pub fn taken(&self, fill: bool) -> Rect {
        if fill { self.bounds } else { self.rect }
    }
}

fn right(r: Rect) -> i64 {
    r.0 as i64 + r.2 as i64
}

fn bottom(r: Rect) -> i64 {
    r.1 as i64 + r.3 as i64
}

/// Edges of a rectangle across the row's direction (top and bottom for a row), and along it (left and right).
fn across(r: Rect, row: bool) -> (i64, i64) {
    if row { (r.1 as i64, bottom(r)) } else { (r.0 as i64, right(r)) }
}

fn along(r: Rect, row: bool) -> (i64, i64) {
    if row { (r.0 as i64, right(r)) } else { (r.1 as i64, bottom(r)) }
}

fn made(along: (i64, i64), across: (i64, i64), row: bool) -> Rect {
    let (a, b) = ((along.0 as i32, (along.1 - along.0).max(0) as u32), (across.0 as i32, (across.1 - across.0).max(0) as u32));
    if row { (a.0, b.0, a.1, b.1) } else { (b.0, a.0, b.1, a.1) }
}

/// How much of the row's shared band a monitor would leave if it continued the row: `None` when it does not touch
/// the row's end, or stands beside the band for less than half its own height or half the own monitor's.
fn shared(band: Rect, s: Rect, own: Rect, row: bool) -> Option<i64> {
    let ((b0, b1), (s0, s1)) = (along(band, row), along(s, row));
    if s0 != b1 && s1 != b0 {
        return None;
    }
    let ((c0, c1), (t0, t1)) = (across(band, row), across(s, row));
    let left = c1.min(t1) - c0.max(t0);
    let (own_size, size) = (across(own, row).1 - across(own, row).0, t1 - t0);
    (left > 0 && left * 2 >= size && left * 2 >= own_size).then_some(left)
}

fn grown(own: usize, screens: &[Rect], row: bool) -> (Rect, Rect, Vec<usize>) {
    let (mut band, mut bounds) = (screens[own], screens[own]);
    let mut members = vec![own];
    // (of two monitors at the same end, the one that leaves the most of the band; then the first listed)
    while let Some((i, s)) = screens
        .iter()
        .enumerate()
        .filter(|(i, _)| !members.contains(i))
        .filter_map(|(i, &s)| shared(band, s, screens[own], row).map(|left| (left, i, s)))
        .max_by_key(|&(left, i, _)| (left, std::cmp::Reverse(i)))
        .map(|(_, i, s)| (i, s))
    {
        let reach = (along(band, row).0.min(along(s, row).0), along(band, row).1.max(along(s, row).1));
        band = made(reach, (across(band, row).0.max(across(s, row).0), across(band, row).1.min(across(s, row).1)), row);
        bounds = made(reach, (across(bounds, row).0.min(across(s, row).0), across(bounds, row).1.max(across(s, row).1)), row);
        members.push(i);
    }
    members.sort_unstable();
    (band, bounds, members)
}

/// The span of the monitor `own` among `screens`: its neighbours side by side, and with none of those its neighbours
/// above and below. No such monitor: an empty span.
pub fn of(own: usize, screens: &[Rect]) -> Span {
    if own >= screens.len() {
        return Span { rect: (0, 0, 0, 0), bounds: (0, 0, 0, 0), members: Vec::new(), row: true };
    }
    let (rect, bounds, members) = grown(own, screens, true);
    if members.len() > 1 {
        return Span { rect, bounds, members, row: true };
    }
    let (rect, bounds, members) = grown(own, screens, false);
    let row = members.len() < 2;
    Span { rect, bounds, members, row }
}

/// The monitor of `screens` a point is on; the first when it is on none.
pub fn at(point: (i32, i32), screens: &[Rect]) -> usize {
    screens.iter().position(|&s| point.0 >= s.0 && (point.0 as i64) < right(s) && point.1 >= s.1 && (point.1 as i64) < bottom(s)).unwrap_or(0)
}

fn lone(i: usize, screens: &[Rect]) -> Span {
    match screens.get(i) {
        Some(&r) => Span { rect: r, bounds: r, members: vec![i], row: true },
        None => Span { rect: (0, 0, 0, 0), bounds: (0, 0, 0, 0), members: Vec::new(), row: true },
    }
}

/// The monitors of a list that are there, by their place in the system's list, in the list's order.
fn listed(numbers: &[u32], count: usize) -> Vec<usize> {
    let mut there = Vec::new();
    for i in numbers.iter().filter(|&&n| n >= 1 && n as usize <= count).map(|&n| n as usize - 1) {
        if !there.contains(&i) {
            there.push(i);
        }
    }
    there
}

/// The span over the chosen monitors, `own` being the one the window is on: that one alone; its whole row; or, of a
/// list, the first listed that is there and those of the list that are a row with it (a listed monitor that is gone,
/// or does not stand beside the others, is left out; a list with none there is the window's own monitor).
pub fn chosen_span(chosen: &Chosen, own: usize, screens: &[Rect]) -> Span {
    match chosen {
        Chosen::Own => lone(own, screens),
        Chosen::All => of(own, screens),
        Chosen::List(numbers) => {
            let there = listed(numbers, screens.len());
            if there.is_empty() {
                return lone(own, screens);
            }
            let rects: Vec<Rect> = there.iter().map(|&i| screens[i]).collect();
            let mut span = of(0, &rects);
            span.members = span.members.iter().map(|&m| there[m]).collect();
            span.members.sort_unstable();
            span
        }
    }
}

/// The monitor a mode of one monitor takes (full screen, or a borderless window that spans nothing): the first of a
/// list that is there; `None` for the one the window is on.
pub fn one(chosen: &Chosen, count: usize) -> Option<usize> {
    match chosen {
        Chosen::List(numbers) => listed(numbers, count).first().copied(),
        _ => None,
    }
}

fn rects_of(members: &[usize], screens: &[Rect]) -> Vec<Rect> {
    members.iter().map(|&i| screens[i]).collect()
}

/// The monitors along their row: by their left edges side by side, by their tops one above the other.
fn in_order(members: &[usize], screens: &[Rect], row: bool) -> Vec<usize> {
    let mut order = members.to_vec();
    order.sort_by_key(|&i| if row { screens[i].0 } else { screens[i].1 });
    order
}

/// What a click on a monitor in the settings' picture of the desk makes of the monitors lit. The game is one window,
/// so they stay a row: a monitor outside is added with those between it and the lit ones, and one that is in no row
/// with them is taken alone; a lit one is taken off, and from the middle the shorter side goes with it (of two
/// alike, the further one along); the last one stays. `single` (full screen): the monitor clicked alone.
pub fn click(lit: &[usize], clicked: usize, single: bool, screens: &[Rect]) -> Vec<usize> {
    if clicked >= screens.len() {
        return lit.to_vec();
    }
    if single || lit.is_empty() {
        return vec![clicked];
    }
    if lit.contains(&clicked) {
        if lit.len() == 1 {
            return lit.to_vec();
        }
        let order = in_order(lit, screens, of(0, &rects_of(lit, screens)).row);
        let at = order.iter().position(|&i| i == clicked).unwrap_or(0);
        let (before, after) = (&order[..at], &order[at + 1..]);
        let mut kept = if after.len() > before.len() { after.to_vec() } else { before.to_vec() };
        kept.sort_unstable();
        return kept;
    }
    let row = of(clicked, screens);
    if lit.iter().all(|i| row.members.contains(i)) {
        let order = in_order(&row.members, screens, row.row);
        let places: Vec<usize> = order.iter().enumerate().filter(|(_, i)| **i == clicked || lit.contains(i)).map(|(place, _)| place).collect();
        if let (Some(&first), Some(&last)) = (places.first(), places.last()) {
            let mut wider = order[first..=last].to_vec();
            if of(0, &rects_of(&wider, screens)).members.len() == wider.len() {
                wider.sort_unstable();
                return wider;
            }
        }
    }
    vec![clicked]
}

/// The setting for the monitors lit: every monitor of a desk of two or more is `all` (a monitor added to the row
/// later is then played on too), else the list by number.
pub fn chosen_of(lit: &[usize], count: usize) -> Chosen {
    if count >= 2 && lit.len() == count { Chosen::All } else { Chosen::List(lit.iter().map(|&i| i as u32 + 1).collect()) }
}

/// The desk as the settings draw it: the monitors' rectangles and names in the system's order, and the one the game's
/// window is on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Desk {
    pub screens: Vec<Rect>,
    pub names: Vec<String>,
    pub own: usize,
}

/// A rectangle of the desk drawn in a box `width` by `height` that shows all the monitors at one scale, centred:
/// left, top, width, height in the box. `None` with no monitors.
pub fn drawn(rect: Rect, screens: &[Rect], width: f32, height: f32) -> Option<[f32; 4]> {
    let &first = screens.first()?;
    let (mut l, mut t, mut r, mut b) = (first.0 as i64, first.1 as i64, right(first), bottom(first));
    for &s in &screens[1..] {
        (l, t, r, b) = (l.min(s.0 as i64), t.min(s.1 as i64), r.max(right(s)), b.max(bottom(s)));
    }
    let (w, h) = ((r - l).max(1) as f32, (b - t).max(1) as f32);
    let scale = (width / w).min(height / h);
    let (ox, oy) = ((width - w * scale) / 2.0, (height - h * scale) / 2.0);
    Some([ox + (rect.0 as i64 - l) as f32 * scale, oy + (rect.1 as i64 - t) as f32 * scale, rect.2 as f32 * scale, rect.3 as f32 * scale])
}

/// "2", "2 and 3", "1, 2 and 3": monitors by their numbers.
fn numbers(members: &[usize]) -> String {
    let names: Vec<String> = members.iter().map(|&i| (i + 1).to_string()).collect();
    match names.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        Some((last, _)) => last.clone(),
        None => String::new(),
    }
}

/// The line under the settings' picture of the desk: what the game plays on and the window's size, and what stands
/// in the way of what was chosen. `limit`: the largest picture a side the graphics device draws.
pub fn describe(mode: WindowMode, chosen: &Chosen, fill: bool, desk: &Desk, limit: u32) -> String {
    let screens = &desk.screens;
    if screens.is_empty() {
        return String::new();
    }
    let size = |i: usize| screens.get(i).map_or(String::new(), |s| format!("{}x{}", s.2, s.3));
    let own = if matches!(chosen, Chosen::Own) { " (the monitor the window is on)" } else { "" };
    match mode {
        WindowMode::Windowed => "In a window the game stands where its window is put.".to_string(),
        WindowMode::Fullscreen => {
            let i = one(chosen, screens.len()).unwrap_or(desk.own);
            let more = if chosen_span(chosen, desk.own, screens).members.len() > 1 { "; full screen covers one monitor" } else { "" };
            format!("Full screen on {}: {}{own}{more}", i + 1, size(i))
        }
        WindowMode::Borderless => {
            let span = chosen_span(chosen, desk.own, screens);
            let rect = span.taken(fill);
            match verdict(&span, fill, limit) {
                Verdict::Taken => {
                    let cut = if fill && span.bounds != span.rect { "; the picture's edges fall off the smaller monitors" } else { "" };
                    format!("Play on {}: {}x{}{cut}", numbers(&span.members), rect.2, rect.3)
                }
                Verdict::TooLarge => format!("Play on {}: {}x{} is more than this graphics card draws ({limit} a side), so one monitor is covered", numbers(&span.members), rect.2, rect.3),
                Verdict::Lone => {
                    let left = if matches!(chosen, Chosen::List(numbers) if listed(numbers, screens.len()).len() > 1) { "; the others chosen do not stand beside it" } else { "" };
                    format!("Play on {}: {}{own}{left}", numbers(&span.members), span.members.first().map_or(String::new(), |&i| size(i)))
                }
            }
        }
    }
}

/// The room a framed window has on a span, from its monitors' work areas (each monitor less its taskbar): along the
/// span from the first's outer edge to the last's, across it what every one of them has, so a window as large as the
/// room is whole on each monitor it crosses.
pub fn room(row: bool, areas: &[Rect]) -> Rect {
    let Some(&first) = areas.first() else { return (0, 0, 0, 0) };
    let (mut left, mut top, mut right_edge, mut bottom_edge) = (first.0 as i64, first.1 as i64, right(first), bottom(first));
    for &a in &areas[1..] {
        if row {
            left = left.min(a.0 as i64);
            right_edge = right_edge.max(right(a));
            top = top.max(a.1 as i64);
            bottom_edge = bottom_edge.min(bottom(a));
        } else {
            top = top.min(a.1 as i64);
            bottom_edge = bottom_edge.max(bottom(a));
            left = left.max(a.0 as i64);
            right_edge = right_edge.min(right(a));
        }
    }
    (left as i32, top as i32, (right_edge - left).max(0) as u32, (bottom_edge - top).max(0) as u32)
}

/// The area a framed window is kept in: the span's room when the window lies in it where it stands or is larger than
/// its own monitor's work area (`own`), so that it may cross the monitors; else its own monitor's, where a window
/// that ran off the screens is centred as before.
pub fn framed_area(outer: (u32, u32), place: (i32, i32), own: Rect, room: Rect) -> Rect {
    let inside = place.0 >= room.0 && place.1 >= room.1 && place.0 as i64 + outer.0 as i64 <= right(room) && place.1 as i64 + outer.1 as i64 <= bottom(room);
    if !inside && outer.0 <= own.2 && outer.1 <= own.3 { own } else { room }
}

/// Whether a picture of the span's size can be drawn by a device whose largest picture is `limit` a side.
pub fn fits(rect: Rect, limit: u32) -> bool {
    rect.2 <= limit && rect.3 <= limit
}

/// What becomes of a span that was asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The window is put over it.
    Taken,
    /// Only one monitor is in the row: the borderless mode covers it as ever.
    Lone,
    /// It is larger than the device draws: the borderless mode covers one monitor, and the player is told.
    TooLarge,
}

pub fn verdict(span: &Span, fill: bool, limit: u32) -> Verdict {
    if span.members.len() < 2 {
        Verdict::Lone
    } else if fits(span.taken(fill), limit) {
        Verdict::Taken
    } else {
        Verdict::TooLarge
    }
}

/// The line the chat and the log get of a span not taken for its size.
pub fn too_large(span: &Span, fill: bool, limit: u32) -> String {
    let rect = span.taken(fill);
    format!("The monitors' span of {}x{} is larger than this graphics device draws ({limit} a side): the game covers one monitor.", rect.2, rect.3)
}

/// What the settings say of a span under their monitor list: the monitors and the window's size, and of a span that
/// fills monitors of different sizes that the picture's edges are off the smaller ones.
pub fn note(span: &Span, fill: bool) -> String {
    if span.members.len() < 2 {
        return "only one monitor is in the row".to_string();
    }
    let rect = span.taken(fill);
    let cut = if fill && span.bounds != span.rect { "; the picture's edges fall off the smaller monitors" } else { "" };
    format!("{} monitors, {}x{}{cut}", span.members.len(), rect.2, rect.3)
}

/// The largest picture a side the graphics device draws: none known until the device is made and tells its own
/// (`set_limit`: 16384 on most cards, 4096 on a Raspberry Pi 5). The window is made before the device, so a span is
/// taken unjudged first and judged when the mode is applied again with the device's limit.
static LIMIT: AtomicU32 = AtomicU32::new(u32::MAX);

pub fn set_limit(limit: u32) {
    LIMIT.store(limit.max(1), Ordering::Relaxed);
}

pub fn limit() -> u32 {
    LIMIT.load(Ordering::Relaxed)
}

/// What the client has to say of a span it did not take, for the chat window.
static TOLD: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

pub fn tell(text: String) {
    *TOLD.lock().unwrap_or_else(|e| e.into_inner()) = Some(text);
}

/// Takes back what was to be told: the span was taken after all.
pub fn untell() {
    *TOLD.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

pub fn told() -> Option<String> {
    TOLD.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// Monitors from `MAO_MONITORS`' text: `x,y,w,h` for each, `;` between them. `None` unless every one reads and has a
/// size.
pub fn rects(text: &str) -> Option<Vec<Rect>> {
    let rects: Option<Vec<Rect>> = text
        .split(';')
        .filter(|part| !part.trim().is_empty())
        .map(|part| {
            let mut n = part.split(',').map(|v| v.trim().parse::<i64>().ok());
            let (x, y, w, h) = (n.next()??, n.next()??, n.next()??, n.next()??);
            (n.next().is_none() && w > 0 && h > 0).then_some((x as i32, y as i32, w as u32, h as u32))
        })
        .collect();
    rects.filter(|r| !r.is_empty())
}

/// The monitors `MAO_MONITORS` names in place of the system's.
pub fn pretended() -> Option<Vec<Rect>> {
    std::env::var("MAO_MONITORS").ok().as_deref().and_then(rects)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEFT: Rect = (-2560, 0, 2560, 1440);
    const MIDDLE: Rect = (0, 0, 2560, 1440);
    const RIGHT: Rect = (2560, 0, 2560, 1440);

    /// Three monitors side by side are one span of 7680 across, whichever of them the game is on, and in whatever
    /// order the system lists them.
    #[test]
    fn three_in_a_row_span_from_any_of_them() {
        let screens = [MIDDLE, RIGHT, LEFT];
        for own in 0..3 {
            assert_eq!(of(own, &screens), Span { rect: (-2560, 0, 7680, 1440), bounds: (-2560, 0, 7680, 1440), members: vec![0, 1, 2], row: true }, "from {own}");
        }
    }

    /// The report's own desk (2026-12-24): a laptop's screen of 2560x1600, a 5120x1440 and a 1920x1080 side by side with
    /// their tops in line. They are one row from each of them: 9600 across, 1080 high where all three show it, 1600
    /// high to fill them all.
    #[test]
    fn monitors_of_different_heights_are_one_row() {
        let screens = [(0, 0, 2560, 1600), (2560, 0, 5120, 1440), (7680, 0, 1920, 1080)];
        for own in 0..3 {
            let span = of(own, &screens);
            assert_eq!(span, Span { rect: (0, 0, 9600, 1080), bounds: (0, 0, 9600, 1600), members: vec![0, 1, 2], row: true }, "from {own}");
            assert_eq!((span.taken(false), span.taken(true)), ((0, 0, 9600, 1080), (0, 0, 9600, 1600)));
        }
        // (one standing lower: the shared height is what is beside both)
        let lower = (2560, 200, 2560, 1440);
        assert_eq!(of(0, &[MIDDLE, lower, LEFT]), Span { rect: (-2560, 200, 7680, 1240), bounds: (-2560, 0, 7680, 1640), members: vec![0, 1, 2], row: true });
    }

    /// A monitor that stands beside the row for less than half its height, or half the game's monitor's, is no part of
    /// it: one that touches at a corner, and a small one beside a tall one's lower end.
    #[test]
    fn a_monitor_that_barely_touches_is_left_out() {
        let corner = (2560, 1300, 2560, 1440);
        assert_eq!(of(0, &[MIDDLE, corner, LEFT]), Span { rect: (-2560, 0, 5120, 1440), bounds: (-2560, 0, 5120, 1440), members: vec![0, 2], row: true });
        assert_eq!(of(1, &[MIDDLE, corner, LEFT]).members, vec![1]);
        let small_low = (2560, 900, 1280, 720);
        assert_eq!(of(0, &[MIDDLE, small_low]).members, vec![0]);
        // (of two at the same end, the one that leaves the most of the band)
        let upper = (2560, -200, 2560, 1440);
        let level = (2560, 1240, 2560, 1440);
        assert_eq!(of(0, &[MIDDLE, level, upper]).members, vec![0, 2]);
    }

    /// Monitors with a gap between them do not touch: no span. Past a monitor that is no part of the row, a further
    /// one that would be is not reached either.
    #[test]
    fn a_gap_ends_the_span() {
        let far = (2600, 0, 2560, 1440);
        assert_eq!(of(0, &[MIDDLE, far]).members, vec![0]);
        let corner = (2560, 1300, 2560, 1440);
        let beyond = (5120, 0, 2560, 1440);
        assert_eq!(of(0, &[MIDDLE, corner, beyond]).members, vec![0]);
    }

    /// With no neighbour side by side, monitors one above the other are taken, by the same rule turned round.
    #[test]
    fn a_stack_is_taken_where_there_is_no_row() {
        let above = (0, -1440, 2560, 1440);
        assert_eq!(of(0, &[MIDDLE, above]), Span { rect: (0, -1440, 2560, 2880), bounds: (0, -1440, 2560, 2880), members: vec![0, 1], row: false });
        let narrow_above = (320, -1080, 1920, 1080);
        assert_eq!(of(0, &[MIDDLE, narrow_above]), Span { rect: (320, -1080, 1920, 2520), bounds: (0, -1080, 2560, 2520), members: vec![0, 1], row: false });
        // (a row wins over a stack)
        assert_eq!(of(0, &[MIDDLE, above, RIGHT]), Span { rect: (0, 0, 5120, 1440), bounds: (0, 0, 5120, 1440), members: vec![0, 2], row: true });
    }

    /// A lone monitor spans itself; a monitor that is not there spans nothing.
    #[test]
    fn a_lone_monitor_spans_itself() {
        assert_eq!(of(0, &[MIDDLE]), Span { rect: MIDDLE, bounds: MIDDLE, members: vec![0], row: true });
        assert_eq!(of(3, &[MIDDLE]).members, Vec::<usize>::new());
        assert_eq!(of(0, &[]).members, Vec::<usize>::new());
    }

    /// The monitor a point is on.
    #[test]
    fn the_monitor_at_a_point() {
        let screens = [MIDDLE, RIGHT, LEFT];
        assert_eq!(at((100, 100), &screens), 0);
        assert_eq!(at((2560, 0), &screens), 1);
        assert_eq!(at((-1, 1439), &screens), 2);
        assert_eq!(at((9000, 9000), &screens), 0);
    }

    /// A framed window's room on a row: from the first monitor's left to the last's right, and no taller than the
    /// monitor with the taskbar leaves; on a stack the other way round. One monitor: its own work area.
    #[test]
    fn the_framed_windows_room() {
        let with_taskbar = (0, 0, 2560, 1392);
        assert_eq!(room(true, &[with_taskbar, RIGHT]), (0, 0, 5120, 1392));
        assert_eq!(room(true, &[(-2560, 48, 2560, 1392), with_taskbar]), (-2560, 48, 5120, 1344));
        let side_taskbar = (48, 1440, 2512, 1440);
        assert_eq!(room(false, &[MIDDLE, side_taskbar]), (48, 0, 2512, 2880));
        assert_eq!(room(true, &[with_taskbar]), with_taskbar);
        assert_eq!(room(true, &[]), (0, 0, 0, 0));
    }

    /// A framed window may cross the monitors of a span and be as large as their room; one that fits on its own monitor
    /// and has run off the screens is centred on that monitor, as it was before there were spans.
    #[test]
    fn a_framed_window_across_the_monitors() {
        use crate::viewer::fit_window;
        let (own, room) = ((0, 0, 2560, 1392), (0, 0, 5120, 1392));
        let frame = (16, 39);
        // (across the join, where it stands: kept)
        let area = framed_area((2016, 1039), (1800, 100), own, room);
        assert_eq!(area, room);
        assert_eq!(fit_window((2000, 1000), frame, (1800, 100), area), ((2000, 1000), (1800, 100)));
        // (wider than one monitor: cut to the room, not to the monitor)
        let area = framed_area((6016, 1039), (0, 0), own, room);
        assert_eq!(fit_window((6000, 1000), frame, (0, 0), area), ((5104, 1000), (0, 0)));
        // (wider than one monitor and off the room: centred in the room)
        let area = framed_area((4016, 1039), (3000, 0), own, room);
        assert_eq!(fit_window((4000, 1000), frame, (3000, 0), area), ((4000, 1000), ((5120 - 4016) / 2, (1392 - 1039) / 2)));
        // (one that fits its monitor and ran off the screens: centred on its own monitor)
        let area = framed_area((1296, 839), (4500, 26), own, room);
        assert_eq!(area, own);
        assert_eq!(fit_window((1280, 800), frame, (4500, 26), area), ((1280, 800), ((2560 - 1296) / 2, (1392 - 839) / 2)));
        // (a lone monitor: its room is its own work area, and nothing changes)
        assert_eq!(framed_area((1296, 839), (26, 26), own, own), own);
        assert_eq!(framed_area((3016, 839), (26, 26), own, own), own);
    }

    /// A span is drawn only when the device can draw a picture as large.
    #[test]
    fn a_span_within_the_devices_limit() {
        assert!(fits((0, 0, 7680, 1440), 8192));
        assert!(fits((0, 0, 8192, 1440), 8192));
        assert!(!fits((0, 0, 11520, 2160), 8192));
        assert!(!fits((0, 0, 5120, 1440), 4096));
        assert!(!fits((0, 0, 1440, 5120), 4096));
    }

    /// Three 4K monitors are more than a device of the usual limit draws, and three 1440p ones more than a small device
    /// does: the game then covers one monitor and says why. A span that fills may be too large where the shared one is
    /// not. A lone monitor is no span, whatever the limit.
    #[test]
    fn a_span_asked_for() {
        let three = of(0, &[MIDDLE, RIGHT, LEFT]);
        assert_eq!(verdict(&three, false, 8192), Verdict::Taken);
        assert_eq!(verdict(&three, false, 4096), Verdict::TooLarge);
        let large = of(0, &[(0, 0, 3840, 2160), (3840, 0, 3840, 2160), (7680, 0, 3840, 2160)]);
        assert_eq!(verdict(&large, false, 8192), Verdict::TooLarge);
        assert_eq!(verdict(&large, true, 16384), Verdict::Taken);
        assert_eq!(too_large(&large, false, 8192), "The monitors' span of 11520x2160 is larger than this graphics device draws (8192 a side): the game covers one monitor.");
        let tall = of(0, &[(0, 0, 1000, 3000), (1000, 0, 1000, 5000)]);
        assert_eq!((verdict(&tall, false, 4096), verdict(&tall, true, 4096)), (Verdict::Taken, Verdict::TooLarge));
        assert_eq!(verdict(&of(0, &[MIDDLE]), false, 8192), Verdict::Lone);
        assert_eq!(verdict(&of(0, &[MIDDLE]), true, 1024), Verdict::Lone);
    }

    /// What the settings say under the list.
    #[test]
    fn the_spans_note() {
        assert_eq!(note(&of(0, &[MIDDLE, RIGHT, LEFT]), false), "3 monitors, 7680x1440");
        assert_eq!(note(&of(0, &[MIDDLE, RIGHT, LEFT]), true), "3 monitors, 7680x1440");
        let desk = of(1, &[(0, 0, 2560, 1600), (2560, 0, 5120, 1440), (7680, 0, 1920, 1080)]);
        assert_eq!(note(&desk, false), "3 monitors, 9600x1080");
        assert_eq!(note(&desk, true), "3 monitors, 9600x1600; the picture's edges fall off the smaller monitors");
        assert_eq!(note(&of(0, &[MIDDLE]), false), "only one monitor is in the row");
    }

    /// The user's desk: a laptop's screen, a wide monitor and a small one side by side.
    const DESK: [Rect; 3] = [(0, 0, 2560, 1600), (2560, 0, 5120, 1440), (7680, 0, 1920, 1080)];

    /// The chosen monitors through the settings' text, and the setting's earlier form.
    #[test]
    fn the_chosen_monitors_through_their_text() {
        for chosen in [Chosen::Own, Chosen::All, Chosen::List(vec![2]), Chosen::List(vec![2, 3])] {
            assert_eq!(chosen_from_text(&chosen_text(&chosen)), Some(chosen.clone()), "{chosen:?}");
        }
        assert_eq!(chosen_text(&Chosen::List(vec![2, 3])), "2,3");
        assert_eq!(chosen_from_text(" 2, 3 "), Some(Chosen::List(vec![2, 3])));
        assert_eq!(chosen_from_text("3,3,1"), Some(Chosen::List(vec![3, 1])));
        assert_eq!(chosen_from_text("ALL"), Some(Chosen::All));
        assert_eq!((chosen_from_text(""), chosen_from_text("0")), (Some(Chosen::Own), Some(Chosen::Own)));
        assert_eq!((chosen_from_text("x"), chosen_from_text("2,x"), chosen_from_text("17"), chosen_from_text("1,0")), (None, None, None, None));
        assert_eq!(chosen_from_old("span"), Some((Chosen::All, Some(false))));
        assert_eq!(chosen_from_old("Span-Fill"), Some((Chosen::All, Some(true))));
        assert_eq!(chosen_from_old("2"), Some((Chosen::List(vec![2]), None)));
        assert_eq!(chosen_from_old("0"), Some((Chosen::Own, None)));
        assert_eq!(chosen_from_old("40"), Some((Chosen::List(vec![16]), None)));
        assert_eq!(chosen_from_old("all"), None);
    }

    /// What the chosen monitors come to on the desk: two of the three, all of them, the window's own; a listed
    /// monitor that is gone or does not stand beside the first is left out, and a list with none there is the
    /// window's own monitor.
    #[test]
    fn the_span_of_the_chosen_monitors() {
        let span = chosen_span(&Chosen::List(vec![2, 3]), 0, &DESK);
        assert_eq!(span, Span { rect: (2560, 0, 7040, 1080), bounds: (2560, 0, 7040, 1440), members: vec![1, 2], row: true });
        assert_eq!(chosen_span(&Chosen::List(vec![3, 2]), 0, &DESK).members, vec![1, 2]);
        assert_eq!(chosen_span(&Chosen::List(vec![1, 2]), 2, &DESK).taken(true), (0, 0, 7680, 1600));
        assert_eq!(chosen_span(&Chosen::All, 1, &DESK).members, vec![0, 1, 2]);
        assert_eq!(chosen_span(&Chosen::Own, 1, &DESK), Span { rect: DESK[1], bounds: DESK[1], members: vec![1], row: true });
        assert_eq!(chosen_span(&Chosen::List(vec![2]), 0, &DESK).members, vec![1]);
        // (1 and 3 do not touch: the first listed alone)
        assert_eq!(chosen_span(&Chosen::List(vec![1, 3]), 1, &DESK).members, vec![0]);
        assert_eq!(chosen_span(&Chosen::List(vec![3, 1]), 1, &DESK).members, vec![2]);
        // (a monitor that is gone)
        assert_eq!(chosen_span(&Chosen::List(vec![3, 9]), 0, &DESK).members, vec![2]);
        assert_eq!(chosen_span(&Chosen::List(vec![9]), 1, &DESK).members, vec![1]);
        assert_eq!(chosen_span(&Chosen::List(vec![2, 3]), 0, &DESK[..1]).members, vec![0]);
        assert_eq!(chosen_span(&Chosen::All, 0, &[]).members, Vec::<usize>::new());
        // (the monitor a mode of one monitor takes)
        assert_eq!((one(&Chosen::List(vec![3, 2]), 3), one(&Chosen::List(vec![9, 2]), 3), one(&Chosen::List(vec![9]), 3)), (Some(2), Some(1), None));
        assert_eq!((one(&Chosen::Own, 3), one(&Chosen::All, 3)), (None, None));
    }

    /// Clicks in the picture of the desk: a monitor is added with those between, a lit one is taken off (from the
    /// middle with the shorter side), the last stays, and full screen takes the one clicked alone.
    #[test]
    fn clicks_on_the_desk() {
        assert_eq!(click(&[1], 2, false, &DESK), vec![1, 2]);
        assert_eq!(click(&[2], 0, false, &DESK), vec![0, 1, 2]);
        assert_eq!(click(&[1, 2], 0, false, &DESK), vec![0, 1, 2]);
        assert_eq!(click(&[0, 1, 2], 2, false, &DESK), vec![0, 1]);
        assert_eq!(click(&[0, 1, 2], 0, false, &DESK), vec![1, 2]);
        // (from the middle: of two sides alike, the first stays)
        assert_eq!(click(&[0, 1, 2], 1, false, &DESK), vec![0]);
        assert_eq!(click(&[1], 1, false, &DESK), vec![1]);
        assert_eq!(click(&[], 1, false, &DESK), vec![1]);
        assert_eq!(click(&[0, 1], 2, true, &DESK), vec![2]);
        assert_eq!(click(&[0, 1], 7, false, &DESK), vec![0, 1]);
        // (four in a row, the second taken off: the longer side stays)
        let four = [LEFT, MIDDLE, RIGHT, (5120, 0, 2560, 1440)];
        assert_eq!(click(&[0, 1, 2, 3], 1, false, &four), vec![2, 3]);
        assert_eq!(click(&[0, 1, 2, 3], 2, false, &four), vec![0, 1]);
        // (a monitor in no row with the lit ones: alone)
        let apart = [MIDDLE, RIGHT, (9000, 0, 1920, 1080)];
        assert_eq!(click(&[0, 1], 2, false, &apart), vec![2]);
        // (every result is a row, whatever is clicked in whatever order)
        let mut lit = vec![1];
        for clicked in [0, 2, 1, 2, 0, 0, 1, 2, 2, 1, 0] {
            lit = click(&lit, clicked, false, &DESK);
            assert!(!lit.is_empty() && chosen_span(&chosen_of(&lit, DESK.len()), lit[0], &DESK).members == lit, "{lit:?} after {clicked}");
        }
    }

    /// The setting for the monitors lit.
    #[test]
    fn the_setting_of_the_monitors_lit() {
        assert_eq!(chosen_of(&[0, 1, 2], 3), Chosen::All);
        assert_eq!(chosen_of(&[1, 2], 3), Chosen::List(vec![2, 3]));
        assert_eq!(chosen_of(&[1], 3), Chosen::List(vec![2]));
        assert_eq!(chosen_of(&[0], 1), Chosen::List(vec![1]));
    }

    /// The desk drawn in a box: one scale for all, centred.
    #[test]
    fn the_desk_drawn_in_a_box() {
        assert_eq!(drawn(DESK[0], &DESK, 960.0, 160.0), Some([0.0, 0.0, 256.0, 160.0]));
        assert_eq!(drawn(DESK[1], &DESK, 960.0, 160.0), Some([256.0, 0.0, 512.0, 144.0]));
        assert_eq!(drawn(DESK[2], &DESK, 960.0, 160.0), Some([768.0, 0.0, 192.0, 108.0]));
        // (a box of another shape: the desk in its middle)
        assert_eq!(drawn(DESK[0], &DESK, 480.0, 200.0), Some([0.0, 60.0, 128.0, 80.0]));
        assert_eq!(drawn((2560, 0, 7040, 1080), &DESK, 960.0, 160.0), Some([256.0, 0.0, 704.0, 108.0]));
        assert_eq!(drawn(MIDDLE, &[], 960.0, 160.0), None);
    }

    /// The line under the picture.
    #[test]
    fn the_line_under_the_desk() {
        let desk = Desk { screens: DESK.to_vec(), names: Vec::new(), own: 1 };
        let line = |mode, chosen: &Chosen, fill| describe(mode, chosen, fill, &desk, 16384);
        assert_eq!(line(WindowMode::Borderless, &Chosen::List(vec![2, 3]), false), "Play on 2 and 3: 7040x1080");
        assert_eq!(line(WindowMode::Borderless, &Chosen::List(vec![2, 3]), true), "Play on 2 and 3: 7040x1440; the picture's edges fall off the smaller monitors");
        assert_eq!(line(WindowMode::Borderless, &Chosen::All, false), "Play on 1, 2 and 3: 9600x1080");
        assert_eq!(line(WindowMode::Borderless, &Chosen::Own, false), "Play on 2: 5120x1440 (the monitor the window is on)");
        assert_eq!(line(WindowMode::Borderless, &Chosen::List(vec![3]), true), "Play on 3: 1920x1080");
        assert_eq!(line(WindowMode::Borderless, &Chosen::List(vec![1, 3]), false), "Play on 1: 2560x1600; the others chosen do not stand beside it");
        assert_eq!(describe(WindowMode::Borderless, &Chosen::All, false, &desk, 8192), "Play on 1, 2 and 3: 9600x1080 is more than this graphics card draws (8192 a side), so one monitor is covered");
        assert_eq!(line(WindowMode::Fullscreen, &Chosen::List(vec![3]), false), "Full screen on 3: 1920x1080");
        assert_eq!(line(WindowMode::Fullscreen, &Chosen::All, false), "Full screen on 2: 5120x1440; full screen covers one monitor");
        assert_eq!(line(WindowMode::Fullscreen, &Chosen::Own, false), "Full screen on 2: 5120x1440 (the monitor the window is on)");
        assert_eq!(line(WindowMode::Windowed, &Chosen::All, false), "In a window the game stands where its window is put.");
        assert_eq!(describe(WindowMode::Borderless, &Chosen::All, false, &Desk::default(), 16384), "");
    }

    /// `MAO_MONITORS`' text.
    #[test]
    fn pretended_monitors_from_their_text() {
        assert_eq!(rects("0,0,640,360;640,0,640,360"), Some(vec![(0, 0, 640, 360), (640, 0, 640, 360)]));
        assert_eq!(rects(" -640, 0, 640, 360 ; "), Some(vec![(-640, 0, 640, 360)]));
        assert_eq!(rects(""), None);
        assert_eq!(rects("0,0,640"), None);
        assert_eq!(rects("0,0,640,360,7"), None);
        assert_eq!(rects("0,0,0,360"), None);
        assert_eq!(rects("a,b,c,d"), None);
    }
}
