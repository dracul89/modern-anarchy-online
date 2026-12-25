//! A warning before a buff ends (this client's own; the original has none): a line on the screen and in the chat when
//! a long nano program on the character comes under the warning's time, and one when it has run out. The NCU window
//! shows the times; this says when to look.
//!
//! Which programs: the friendly ones on the character that last five minutes or longer whole and that the NCU window
//! shows, with nothing to pick. Programs that come under the time close together are told in one line. One that goes
//! with time left (taken off, replaced by a stronger one, lost at death) says nothing: only an end at its time is
//! told. The setting (`Settings::buff_warning`, `buff_warning_seconds`) is on the options' Behaviour page.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::Instant;

/// The database type of nano programs.
const NANO: u32 = 0xfde85;
/// Programs that last this long or longer, whole, are warned of (five minutes): the shorter ones are procs, heals
/// over time and fight programs, which come and go.
const LONG_MS: u32 = 300_000;
/// Programs that come under the warning's time within this long of each other are told in one line.
const GROUP_MS: u32 = 30_000;
/// A program that went with this little left, or less, has run out; one that went with more was taken off or replaced.
const END_MS: u32 = 10_000;
/// The warning's time, in seconds: what the setting may be.
pub const SECONDS: std::ops::RangeInclusive<u32> = 10..=180;

/// Whether a nano program is a hostile one (its flags have 0x8000), from the game's data, read once.
fn hostile(id: u32) -> bool {
    static KNOWN: LazyLock<Mutex<HashMap<u32, bool>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
    let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(&h) = known.get(&id) {
        return h;
    }
    let Some(db) = crate::net::item_db() else { return false };
    let h = db.get(mao_formats::resource::Id { kind: NANO, instance: id }).ok().flatten().and_then(|data| mao_formats::item::Item::parse(&data)).is_some_and(|t| t.stat(0).unwrap_or(0) & 0x8000 != 0);
    known.insert(id, h);
    h
}

/// What is remembered of a program seen running.
struct Seen {
    name: String,
    /// Seen with more left than the warning's time: only then is the warning due when it comes under it.
    above: bool,
    warned: bool,
    left_ms: u32,
}

/// The warnings' memory of what runs.
#[derive(Default)]
pub struct Tracker {
    seen: HashMap<u32, Seen>,
}

impl Tracker {
    /// One look at the long programs running, `(id, name, time left)`: the lines to tell. A program first seen
    /// already under the warning's time (at login) gets no warning, only its end.
    pub fn tick(&mut self, rows: &[(u32, &str, u32)], warn_ms: u32) -> Vec<String> {
        let mut lines = Vec::new();
        let mut due = false;
        for &(id, name, left) in rows {
            let seen = self.seen.entry(id).or_insert_with(|| Seen { name: name.to_string(), above: false, warned: false, left_ms: left });
            seen.left_ms = left;
            if left > warn_ms {
                seen.above = true;
                // (cast again: the warning is due once more; one told with its neighbours is still above the time)
                if left > warn_ms + GROUP_MS {
                    seen.warned = false;
                }
            } else if seen.above && !seen.warned {
                due = true;
            }
        }
        if due {
            let mut soon: Vec<(&str, u32)> = Vec::new();
            for &(id, name, left) in rows {
                if let Some(seen) = self.seen.get_mut(&id).filter(|s| s.above && !s.warned && left <= warn_ms + GROUP_MS) {
                    seen.warned = true;
                    soon.push((name, left));
                }
            }
            soon.sort_by_key(|s| s.1);
            match soon.as_slice() {
                [] => {}
                [(name, left)] => lines.push(format!("{name} runs out in {}.", span(*left))),
                many => {
                    let mut list: Vec<String> = many.iter().take(4).map(|(name, left)| format!("{name} ({})", clock(*left))).collect();
                    if many.len() > 4 {
                        list.push(format!("{} more", many.len() - 4));
                    }
                    lines.push(format!("Running out soon: {}.", list.join(", ")));
                }
            }
        }
        let mut ended: Vec<String> = Vec::new();
        self.seen.retain(|id, seen| {
            let runs = rows.iter().any(|r| r.0 == *id);
            if !runs && seen.left_ms <= END_MS {
                ended.push(format!("{} has run out.", seen.name));
            }
            runs
        });
        ended.sort();
        lines.extend(ended);
        lines
    }
}

/// A time for a line: seconds under two minutes, else minutes.
fn span(ms: u32) -> String {
    let seconds = (ms + 500) / 1000;
    if seconds >= 120 { format!("{} minutes", (seconds + 30) / 60) } else { format!("{seconds} seconds") }
}

/// `m:ss` of a time in milliseconds.
fn clock(ms: u32) -> String {
    let seconds = (ms + 500) / 1000;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// The tracker, and whose programs it has seen: another character starts it afresh, so that what the last one had
/// running is not told as run out.
static STATE: LazyLock<Mutex<(Tracker, Option<u32>)>> = LazyLock::new(|| Mutex::new((Tracker::default(), None)));

/// One frame: the warnings for what runs on the character (`nanos`), with the warning's time in seconds (none: the
/// setting is off). The lines are put on the notification strip, and given back for the chat.
pub fn frame(nanos: &[crate::ncu::NanoInfo], warn_s: Option<u32>) -> Vec<String> {
    let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let character = crate::charprefs::character();
    let Some(warn_s) = warn_s.filter(|_| state.1 == character) else {
        *state = (Tracker::default(), character);
        return Vec::new();
    };
    let now = Instant::now();
    let rows: Vec<(u32, &str, u32)> = nanos.iter().filter(|n| n.total_ms >= LONG_MS && !n.columns.hidden && !hostile(n.id)).map(|n| (n.id, n.name.as_str(), n.left(now))).collect();
    let lines = state.0.tick(&rows, warn_s.clamp(*SECONDS.start(), *SECONDS.end()) * 1000);
    for line in &lines {
        crate::notifications::add(line);
    }
    lines
}

/// The setting's rows on the options' Behaviour page. Whether either changed.
pub fn options(ui: &mut egui::Ui, on: &mut bool, seconds: &mut u32) -> bool {
    let mut changed = ui
        .checkbox(on, "Warn before a nano program on you ends")
        .on_hover_text("A line on the screen and in the chat when one of the long nano programs on you (five minutes or longer) is about to end, and when it has run out. Programs ending close together are told in one line.")
        .changed();
    ui.add_enabled_ui(*on, |ui| {
        let slider = egui::Slider::new(seconds, SECONDS).suffix(" s").text("Warning time");
        changed |= ui.add(slider).on_hover_text("How long before a nano program ends the warning comes.").changed();
    });
    ui.add_space(6.0);
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One program: the warning once when it comes under the time after having been seen above it, again after a
    /// recast; "has run out" at its end; nothing when it goes with time left, nor a warning for one first seen under
    /// the time.
    #[test]
    fn one_program_is_warned_of_once_and_its_end_told() {
        let mut t = Tracker::default();
        let look = |t: &mut Tracker, left: Option<u32>| t.tick(&left.map(|l| (10, "Iron Circle", l)).into_iter().collect::<Vec<_>>(), 60_000);
        assert!(look(&mut t, None).is_empty());
        assert!(look(&mut t, Some(120_000)).is_empty());
        assert_eq!(look(&mut t, Some(60_000)), ["Iron Circle runs out in 60 seconds."]);
        assert!(look(&mut t, Some(59_000)).is_empty());
        // (cast again: the warning is due once more)
        assert!(look(&mut t, Some(3_600_000)).is_empty());
        assert_eq!(look(&mut t, Some(45_000)), ["Iron Circle runs out in 45 seconds."]);
        assert!(look(&mut t, Some(9_000)).is_empty());
        assert_eq!(look(&mut t, None), ["Iron Circle has run out."]);
        assert!(look(&mut t, None).is_empty());
        // (taken off, replaced or lost with time left: nothing told, before the warning or after it)
        assert!(look(&mut t, Some(900_000)).is_empty());
        assert!(look(&mut t, None).is_empty());
        assert!(look(&mut t, Some(898_000)).is_empty());
        assert_eq!(look(&mut t, Some(40_000)), ["Iron Circle runs out in 40 seconds."]);
        assert!(look(&mut t, None).is_empty());
        // (first seen under the time, as at login: no warning, but its end is told)
        let mut t = Tracker::default();
        assert!(look(&mut t, Some(30_000)).is_empty());
        assert!(look(&mut t, Some(5_000)).is_empty());
        assert_eq!(look(&mut t, None), ["Iron Circle has run out."]);
    }

    /// Programs that come under the time within half a minute of each other are told in one line, the soonest first,
    /// and none of them again; one further off gets its own line later.
    #[test]
    fn programs_ending_close_together_share_a_line() {
        let mut t = Tracker::default();
        let all = [(1, "Iron Circle", 400_000u32), (2, "Essence of Behemoth", 412_000), (3, "Prodigious Strength", 425_000), (4, "Composite Attribute Boost", 500_000)];
        let rows = |by: u32| all.iter().filter_map(|&(id, name, whole)| whole.checked_sub(by).filter(|left| *left > 0).map(|left| (id, name, left))).collect::<Vec<_>>();
        assert!(t.tick(&rows(0), 60_000).is_empty());
        assert_eq!(t.tick(&rows(340_000), 60_000), ["Running out soon: Iron Circle (1:00), Essence of Behemoth (1:12), Prodigious Strength (1:25)."]);
        assert!(t.tick(&rows(352_000), 60_000).is_empty());
        assert!(t.tick(&rows(366_000), 60_000).is_empty());
        assert_eq!(t.tick(&rows(440_000), 60_000), ["Composite Attribute Boost runs out in 60 seconds."]);
        // (more than four: the rest counted)
        let mut t = Tracker::default();
        let six = |by: u32| (1..=6u32).map(|i| (i, ["A", "B", "C", "D", "E", "F"][i as usize - 1], 300_000 + i * 1_000 - by)).collect::<Vec<_>>();
        assert!(t.tick(&six(0), 60_000).is_empty());
        assert_eq!(t.tick(&six(241_000), 60_000), ["Running out soon: A (1:00), B (1:01), C (1:02), D (1:03), 2 more."]);
        // (two that end in one look: both told, by name)
        let mut t = Tracker::default();
        assert!(t.tick(&[(1, "B", 5_000), (2, "A", 4_000)], 60_000).is_empty());
        assert_eq!(t.tick(&[], 60_000), ["A has run out.", "B has run out."]);
    }

    #[test]
    fn times_in_words() {
        assert_eq!(span(60_000), "60 seconds");
        assert_eq!(span(44_600), "45 seconds");
        assert_eq!(span(180_000), "3 minutes");
        assert_eq!((clock(60_000), clock(84_600)), ("1:00".to_string(), "1:25".to_string()));
    }
}
