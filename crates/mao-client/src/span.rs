//! The game across the monitors of a row: which monitors a span takes, its rectangle, and the room a framed window has
//! on them. The client's own (the original draws on one adapter in full screen, and its framed window is the size of
//! the display's setting): `[window] monitor = span` or `span-fill` with the borderless mode puts one window without
//! a frame over every monitor of the row the game is on (`viewer::apply_mode`).
//!
//! A row is the monitors side by side, each touching the last and standing beside it for at least half its height
//! (they need not be of one height: a laptop's screen beside two others is a row); where there are none, the same one
//! above the other. `span` takes the height all of them share, so there is a monitor behind every part of the window
//! and nothing of the interface can stand where no monitor shows it; `span-fill` takes the rectangle round them all,
//! which fills every monitor and lets the picture's edge fall off the smaller ones.
//!
//! `MAO_MONITORS=x,y,w,h;x,y,w,h` names monitors in place of the system's, to try a span on a machine with one.

use std::sync::atomic::{AtomicU32, Ordering};

/// A rectangle of the desktop in pixels: left, top, width, height.
pub type Rect = (i32, i32, u32, u32);

/// `Settings::monitor`'s values for a span (the others: 0 the window's own monitor, n the system's n-th): of the
/// height the monitors share, and of the rectangle round them all.
pub const CHOICE: u32 = u32::MAX;
pub const CHOICE_FILL: u32 = u32::MAX - 1;

/// The choices' names in the settings file and in the lists.
pub const NAME: &str = "span";
pub const NAME_FILL: &str = "span-fill";
pub const LABEL: &str = "All in a row: the height they share";
pub const LABEL_FILL: &str = "All in a row: every monitor filled";

/// Whether a monitor setting is a span, and whether it is the one that fills every monitor.
pub fn is_choice(monitor: u32) -> bool {
    monitor == CHOICE || monitor == CHOICE_FILL
}

pub fn fills(monitor: u32) -> bool {
    monitor == CHOICE_FILL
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
