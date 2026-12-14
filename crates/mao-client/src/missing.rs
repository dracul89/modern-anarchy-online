//! What an item still asks of the character: **this client's own addition** to an item's tip (the user's "modern client"
//! list of 2026-11-28: "tooltips that say what is missing to equip an item"). The original's tip writes the item's
//! requirements (`gui::criteria`) and leaves the reader to compare them with the skill window; its refusal comes only
//! with the try ("Your Computer Literacy is required to be at least 76!").
//!
//! The requirements are a postfix list (`requirements`): comparisons, joined by and (4), or (3) and not (0x2a), with
//! whatever is left at the end all wanted. [`missing`] judges each comparison by itself with the evaluator's own
//! rules ([`requirements::evaluate`] on a list of one) and keeps those that fail, as the logic joins them: every
//! failed side of an "and", both sides of a failed "or" as a choice. A comparison the client cannot judge (the
//! evaluator's [`requirements::Unknown`], or one read from someone else: a target, a secondary item) is passed over
//! in silence: only what is surely short is named, and a stat the server has told nothing of is not known. The lines
//! come in the order the item's page writes its requirements (the list read from its end).
//!
//! The values are those the evaluator reads, the ones the windows show. Where they are this client's own sum (the
//! worn items', the perks' and the running nanos' parts added to what the server stores) a part not counted would name
//! something as short that the server takes.

use crate::requirements::{self, Context, Criterion, Holder};

/// Whether the tips have these lines (the `missing_in_tips` setting, told once a frame).
static ENABLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

pub fn set_enabled(on: bool) {
    ENABLED.store(on, std::sync::atomic::Ordering::Relaxed);
}

pub fn enabled() -> bool {
    ENABLED.load(std::sync::atomic::Ordering::Relaxed)
}

/// Something the character is short of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Need {
    /// A comparison that fails, and the value it was judged on (`None` for one that reads no stat of the character's).
    /// `not`: it is wanted not to hold, and holds.
    One { criterion: Criterion, not: bool, have: Option<i64> },
    /// Any one of these would do.
    Any(Vec<Need>),
    /// All of these, as one of a choice.
    All(Vec<Need>),
}

/// A part of the list as judged: whether it holds (`None`: not known), what fails in it when it does not, and, for a
/// lone comparison that holds, the comparison (a "not" over it names it).
struct Part {
    holds: Option<bool>,
    needs: Vec<Need>,
    lone: Option<(Criterion, Option<i64>)>,
}

/// The operators of a plain comparison of a stat with the value: equal, below, above, all bits, unequal, no bit.
fn compares_stat(op: u32) -> bool {
    matches!(op, 0 | 1 | 2 | 0x16 | 0x18 | 0x6b)
}

/// What of `criteria` the character `own` does not meet; empty when it meets them, and when nothing is surely short.
pub fn missing(criteria: &[Criterion], own: Holder, ctx: &dyn Context) -> Vec<Need> {
    let mut stack: Vec<Part> = Vec::new();
    // (the holder the comparisons read, as the evaluator's apply-on operators set it; `None` once it is not known)
    let mut holder = Some(own);
    for &c in criteria {
        let (stat, value, op) = c;
        match op {
            3 | 4 => {
                let (Some(b), Some(a)) = (stack.pop(), stack.pop()) else { return Vec::new() };
                stack.push(if op == 4 { and(a, b) } else { or(a, b) });
            }
            0x2a => {
                let Some(a) = stack.pop() else { return Vec::new() };
                let needs = match (a.holds, a.lone) {
                    (Some(true), Some((criterion, have))) => vec![Need::One { criterion, not: true, have }],
                    _ => Vec::new(),
                };
                stack.push(Part { holds: a.holds.map(|h| !h), needs, lone: None });
            }
            0x12 | 0x1a | 0x15 | 0x13 | 0x6e => {
                let which = match op {
                    0x12 => 3,
                    0x1a => 2,
                    0x15 => 4,
                    0x13 => 1,
                    _ => 0xe,
                };
                holder = holder.and_then(|h| ctx.pick(h, which)).flatten();
            }
            0x25 => {
                holder = holder.and_then(|h| ctx.pick(h, value).map(|picked| picked.unwrap_or(h)));
            }
            0x64 => holder = ctx.caster(),
            _ => {
                // (only the character's own shortfalls are named: what a target or another item lacks is not the reader's
                // to mend)
                let judged = holder.filter(|h| *h == own).and_then(|h| requirements::evaluate(&[c], h, ctx).ok());
                let have = holder.filter(|_| stat != 0 && compares_stat(op)).and_then(|h| ctx.stat(h, stat));
                let needs = if judged == Some(false) { vec![Need::One { criterion: c, not: false, have }] } else { Vec::new() };
                stack.push(Part { holds: judged, needs, lone: Some((c, have)) });
            }
        }
    }
    stack.into_iter().rev().filter(|p| p.holds == Some(false)).flat_map(|p| p.needs).collect()
}

fn and(a: Part, b: Part) -> Part {
    let holds = match (a.holds, b.holds) {
        (Some(false), _) | (_, Some(false)) => Some(false),
        (Some(true), Some(true)) => Some(true),
        _ => None,
    };
    // (the second operand first, as the page writes them: `gui::criteria`'s `CriteriaAndOrNot`)
    let needs = [b, a].into_iter().filter(|p| p.holds == Some(false)).flat_map(|p| p.needs).collect();
    Part { holds, needs, lone: None }
}

fn or(a: Part, b: Part) -> Part {
    let holds = match (a.holds, b.holds) {
        (Some(true), _) | (_, Some(true)) => Some(true),
        (Some(false), Some(false)) => Some(false),
        _ => None,
    };
    let mut needs = Vec::new();
    if holds == Some(false) {
        // (a side with nothing to name leaves the choice unnamed: half a choice would mislead)
        let mut choices = Vec::new();
        let mut whole = true;
        for side in [b, a] {
            match side.needs.len() {
                0 => whole = false,
                1 => match side.needs.into_iter().next() {
                    Some(Need::Any(inner)) => choices.extend(inner),
                    Some(one) => choices.push(one),
                    None => {}
                },
                _ => choices.push(Need::All(side.needs)),
            }
        }
        if whole {
            needs.push(Need::Any(choices));
        }
    }
    Part { holds, needs, lone: None }
}

/// The lines of what is missing, one a need: the requirement as the item's page writes it (`gui::criteria::convert`),
/// and for a comparison of a stat the character's own value and, where more is wanted, how much more.
pub fn lines(needs: &[Need]) -> Vec<String> {
    needs.iter().map(line).filter(|l| !l.is_empty()).collect()
}

fn line(need: &Need) -> String {
    match need {
        Need::One { criterion, not, have } => {
            let text = crate::gui::criteria::convert(criterion);
            let text = text.trim();
            if text.is_empty() {
                return String::new();
            }
            let (_, value, op) = *criterion;
            let tail = match have.filter(|_| crate::gui::criteria::plain(criterion)) {
                Some(have) if !not && op == 2 => format!(" (you have {have}, {} short)", i64::from(value) + 1 - have),
                Some(have) if matches!(op, 0 | 1 | 2 | 0x18) => format!(" (you have {have})"),
                _ => String::new(),
            };
            format!("{}{text}{tail}", if *not { "not " } else { "" })
        }
        Need::Any(choices) => join(choices, " or "),
        Need::All(all) => format!("({})", join(all, " and ")),
    }
}

fn join(needs: &[Need], word: &str) -> String {
    let parts: Vec<String> = needs.iter().map(line).collect();
    // (a part without words leaves the whole unsaid)
    if parts.iter().any(String::is_empty) { String::new() } else { parts.join(word) }
}

/// The reader of an item's tip as the evaluator's context: the character's shown stats and, when they are known, its
/// perks. The item's user (the evaluator's picker 2, "On User") is the reader.
pub struct Reader<'a> {
    pub stats: &'a std::collections::BTreeMap<u32, i64>,
    pub perks: Option<&'a [u32]>,
}

/// The reader's stand-in identity (the tip does not know the character's own).
pub const READER: Holder = (requirements::CHARACTER, 0);

impl Reader<'_> {
    /// Whether the character's stats have come: its abilities are there (a tip drawn before them, or for a preview
    /// with a few stats only, names nothing as missing).
    pub fn known(&self) -> bool {
        (16..=21).any(|a| self.stats.get(&a).is_some_and(|v| *v > 0))
    }
}

impl Context for Reader<'_> {
    fn stat(&self, holder: Holder, stat: u32) -> Option<i64> {
        // (the weapons in hand, stats 274 and 690, are the client's own count and not among the shown stats)
        // (and a stat that is not among them is one the server has not told: not known, where the game's own check
        // reads 0)
        if holder != READER || stat == 274 || stat == 690 {
            return None;
        }
        self.stats.get(&stat).copied()
    }
    fn is_own(&self, holder: Holder) -> bool {
        holder == READER
    }
    fn pick(&self, holder: Holder, which: i32) -> Option<Option<Holder>> {
        match which {
            1 => Some(Some(holder)),
            2 => Some(Some(READER)),
            _ => None,
        }
    }
    fn has_perk(&self, character: Holder, perk: u32) -> Option<bool> {
        self.perks.filter(|_| character == READER).map(|p| p.contains(&perk))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn reader(stats: &BTreeMap<u32, i64>) -> Reader<'_> {
        Reader { stats, perks: None }
    }

    fn one(criterion: Criterion, have: i64) -> Need {
        Need::One { criterion, not: false, have: Some(have) }
    }

    #[test]
    fn what_is_short_is_named_with_the_value_judged() {
        // (Computer Literacy 161 above 75 and the level, 54, above 49: a character with 60 and level 50)
        let stats = BTreeMap::from([(16, 100), (161, 60), (54, 50)]);
        let list = [(161, 75, 2), (54, 49, 2), (0, 0, 4)];
        assert_eq!(missing(&list, READER, &reader(&stats)), vec![one((161, 75, 2), 60)]);
        // (met: nothing)
        let stats = BTreeMap::from([(16, 100), (161, 76), (54, 50)]);
        assert!(missing(&list, READER, &reader(&stats)).is_empty());
        // (without an operator the two are both wanted, as the evaluator's end has it)
        let stats = BTreeMap::from([(16, 100), (161, 10), (54, 3)]);
        assert_eq!(missing(&[(161, 75, 2), (54, 49, 2)], READER, &reader(&stats)), vec![one((54, 49, 2), 3), one((161, 75, 2), 10)]);
        // (a stat the server has not told is not known to be short)
        assert!(missing(&[(162, 75, 2)], READER, &reader(&stats)).is_empty());
    }

    #[test]
    fn a_choice_is_named_whole_or_not_at_all() {
        let stats = BTreeMap::from([(16, 100), (60, 1), (54, 10)]);
        // (profession 2 or profession 3, and the level above 19)
        let list = [(60, 2, 0), (60, 3, 0), (0, 0, 3), (54, 19, 2), (0, 0, 4)];
        assert_eq!(missing(&list, READER, &reader(&stats)), vec![one((54, 19, 2), 10), Need::Any(vec![one((60, 3, 0), 1), one((60, 2, 0), 1)])]);
        // (one side met: the choice is met)
        let list = [(60, 1, 0), (60, 3, 0), (0, 0, 3)];
        assert!(missing(&list, READER, &reader(&stats)).is_empty());
        // (a side the client cannot judge, a worn item (0x1f): the choice is not known to fail, and is not named)
        let list = [(60, 2, 0), (0, 1234, 0x1f), (0, 0, 3)];
        assert!(missing(&list, READER, &reader(&stats)).is_empty());
        // (the same beside an "and": what surely fails is still named)
        let list = [(60, 2, 0), (0, 1234, 0x1f), (0, 0, 4)];
        assert_eq!(missing(&list, READER, &reader(&stats)), vec![one((60, 2, 0), 1)]);
    }

    #[test]
    fn a_not_names_what_holds_and_a_target_is_passed_over() {
        let stats = BTreeMap::from([(16, 100), (60, 4), (54, 10)]);
        assert_eq!(missing(&[(60, 4, 0), (0, 0, 0x2a)], READER, &reader(&stats)), vec![Need::One { criterion: (60, 4, 0), not: true, have: Some(4) }]);
        // (after "On Target" the comparisons are the target's: nothing is said of them; after "On User" the reader's again)
        assert!(missing(&[(0, 0, 0x12), (54, 49, 2)], READER, &reader(&stats)).is_empty());
        assert_eq!(missing(&[(0, 0, 0x1a), (54, 49, 2)], READER, &reader(&stats)), vec![one((54, 49, 2), 10)]);
        // (a perk the reader's perks are not known for: nothing; known and not owned: named)
        assert!(missing(&[(0, 77, 0x5d)], READER, &reader(&stats)).is_empty());
        let with = Reader { stats: &stats, perks: Some(&[5]) };
        assert_eq!(missing(&[(0, 77, 0x5d)], READER, &with), vec![Need::One { criterion: (0, 77, 0x5d), not: false, have: None }]);
        assert!(missing(&[(0, 5, 0x5d)], READER, &with).is_empty());
    }
}
