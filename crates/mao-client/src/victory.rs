//! Confetti for a Notum Wars victory (the client's own, under the "Modern" confetti setting): when an organization takes
//! a tower base, confetti falls for ten minutes ([`LENGTH`]) in the cities of the winners' side, as on the days of
//! celebration (`confetti.rs`). The original has nothing of the kind.
//!
//! - **Whose cities** ([`side_of_city`]): the clans' Old Athen, West Athens and Tir; the neutrals' Newland City and
//!   Borealis; Omni-Tek's Omni-1 and Rome. Whoever stands in one of them sees it, of whatever side.
//! - **How a victory is heard**: by the lines of the chat server's tower channels (a channel of kind 10 and a line with
//!   no sender), read once the packed texts are written out:
//!   - the outcome that names both sides ([`Heard::Won`]): its attackers' side has won;
//!   - the outcome that names only the loser (text.mdb's "Notum Wars Update" line, [`Heard::Lost`]): the winners are
//!     the side that last attacked that organization's towers there, by the attack lines heard in the six hours before
//!     ([`Heard::Attack`], text.mdb's "state of war" line). With no such attack heard (a base given up, or the client
//!     started later) nobody is celebrated.
//!
//!   No capture holds any of the three lines: the two of text.mdb are read as their format strings stand there, the
//!   first as the players' chat programs match it.
//! - A client that was not in the game when the line came knows nothing of the victory, and a tower channel the chat
//!   server was told to keep quiet brings no lines.
//! - `/fxscript victory clan|neutral|omni` starts the ten minutes by hand, `/fxscript victory off` ends them all.

use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How long the confetti falls after a victory.
pub const LENGTH: Duration = Duration::from_secs(600);
/// How long an attack is remembered for the outcome that names only the loser.
const ATTACK_KEPT: Duration = Duration::from_secs(6 * 3600);
/// The most attacks remembered.
const ATTACKS: usize = 64;
/// The kind of the chat server's tower channels ("All Towers", "Tower Battle Outcome").
pub const TOWER_CHANNEL: u8 = 10;

/// A side of the war.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Clan,
    Neutral,
    Omni,
}

impl Side {
    /// The side a word names, in any case.
    pub fn named(word: &str) -> Option<Side> {
        match word.trim().to_ascii_lowercase().as_str() {
            "clan" | "clans" => Some(Side::Clan),
            "neutral" | "neutrals" => Some(Side::Neutral),
            "omni" | "omni-tek" | "omnitek" => Some(Side::Omni),
            _ => None,
        }
    }

    /// The side's name, as the lines write it.
    pub fn name(self) -> &'static str {
        match self {
            Side::Clan => "Clan",
            Side::Neutral => "Neutral",
            Side::Omni => "Omni",
        }
    }
}

/// The side a city playfield belongs to (the cities of `confetti::CITIES`).
pub fn side_of_city(playfield: u32) -> Option<Side> {
    match playfield {
        540 | 545 | 640 => Some(Side::Clan),
        566 | 800 => Some(Side::Neutral),
        700 | 705 | 710 | 730 | 735 | 740 => Some(Side::Omni),
        _ => None,
    }
}

/// What a line of a tower channel tells.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Heard {
    /// A side's organization attacked `defender`'s towers in `place`.
    Attack { side: Side, defender: String, place: String },
    /// The attackers of `side` took a base.
    Won { side: Side },
    /// `loser` lost its base in `place` (to whom is not said).
    Lost { loser: String, place: String },
}

/// A line of a tower channel read (its packed texts written out and its markup taken off): none when it is none of the
/// three.
pub fn read(line: &str) -> Option<Heard> {
    let line = line.trim();
    if let Some(rest) = line.strip_prefix("Notum Wars Update: The ") {
        let (_, rest) = rest.split_once(" organization ")?;
        let (loser, place) = rest.rsplit_once(" lost their base in ")?;
        return Some(Heard::Lost { loser: loser.to_string(), place: place.trim_end_matches('.').to_string() });
    }
    let (side, rest) = line.strip_prefix("The ")?.split_once(" organization ")?;
    let side = Side::named(side)?;
    if let Some((_, rest)) = rest.split_once(" just entered a state of war! ") {
        let (_, rest) = rest.split_once(" attacked the ")?;
        let (_, rest) = rest.split_once(" organization ")?;
        let (rest, _) = rest.rsplit_once(" at location (")?;
        let (defender, place) = rest.rsplit_once("'s tower in ")?;
        return Some(Heard::Attack { side, defender: defender.to_string(), place: place.to_string() });
    }
    (rest.contains(" attacked the ") && rest.contains(" at their base in ") && rest.trim_end().ends_with("The attackers won!!")).then_some(Heard::Won { side })
}

/// The attacks heard of late and the celebrations running.
#[derive(Default)]
pub struct Wars {
    /// When, the attackers' side, whose towers, where.
    attacks: Vec<(Instant, Side, String, String)>,
    /// When each side's confetti ends (clan, neutral, omni).
    until: [Option<Instant>; 3],
}

impl Wars {
    pub const fn new() -> Wars {
        Wars { attacks: Vec::new(), until: [None; 3] }
    }

    /// A line of a tower channel at `now`: the side whose ten minutes it starts, if it does.
    pub fn heard(&mut self, line: &str, now: Instant) -> Option<Side> {
        let winner = match read(line)? {
            Heard::Attack { side, defender, place } => {
                self.attacks.retain(|a| now.duration_since(a.0) < ATTACK_KEPT);
                if self.attacks.len() >= ATTACKS {
                    self.attacks.remove(0);
                }
                self.attacks.push((now, side, defender, place));
                return None;
            }
            Heard::Won { side } => side,
            Heard::Lost { loser, place } => {
                let found = self.attacks.iter().rposition(|a| now.duration_since(a.0) < ATTACK_KEPT && a.2.eq_ignore_ascii_case(&loser) && a.3.eq_ignore_ascii_case(&place))?;
                self.attacks.remove(found).1
            }
        };
        self.start(winner, now);
        Some(winner)
    }

    /// A side's ten minutes begun at `now`.
    pub fn start(&mut self, side: Side, now: Instant) {
        self.until[side as usize] = Some(now + LENGTH);
    }

    /// Every celebration ended.
    pub fn stop(&mut self) {
        self.until = [None; 3];
    }

    /// Whether confetti falls in `playfield` at `now` for a victory.
    pub fn celebrating(&self, playfield: u32, now: Instant) -> bool {
        side_of_city(playfield).and_then(|side| self.until[side as usize]).is_some_and(|until| now < until)
    }
}

static WARS: Mutex<Wars> = Mutex::new(Wars::new());

/// A line of a chat channel of `kind` from `sender` (empty: the server's own): a tower channel's is read
/// ([`Wars::heard`]).
pub fn heard(kind: u8, sender: &str, line: &str) -> Option<Side> {
    if kind != TOWER_CHANNEL || !sender.is_empty() {
        return None;
    }
    WARS.lock().unwrap_or_else(|e| e.into_inner()).heard(line, Instant::now())
}

/// `/fxscript victory <side>` (the ten minutes begun now) and `/fxscript victory off` (none: all ended).
pub fn hold(side: Option<Side>) {
    let mut wars = WARS.lock().unwrap_or_else(|e| e.into_inner());
    match side {
        Some(side) => wars.start(side, Instant::now()),
        None => wars.stop(),
    }
}

/// Whether confetti falls in `playfield` now for a victory.
pub fn celebrating(playfield: u32) -> bool {
    WARS.lock().unwrap_or_else(|e| e.into_inner()).celebrating(playfield, Instant::now())
}

#[cfg(test)]
mod tests {
    use super::*;

    const WON: &str = "The Clan organization Red Dawn attacked the Omni Northern Star at their base in Mort. The attackers won!!";
    const LOST: &str = "Notum Wars Update: The omni organization Northern Star lost their base in Mort.";
    const ATTACK: &str = "The Neutral organization Lost & Found just entered a state of war! Wanderer attacked the Omni organization Northern Star's tower in Mort at location (1234,567).";

    #[test]
    fn the_three_lines_are_read() {
        assert_eq!(read(WON), Some(Heard::Won { side: Side::Clan }));
        assert_eq!(read(LOST), Some(Heard::Lost { loser: "Northern Star".into(), place: "Mort".into() }));
        assert_eq!(read(ATTACK), Some(Heard::Attack { side: Side::Neutral, defender: "Northern Star".into(), place: "Mort".into() }));
        // (an organization's name may hold the words that part the line)
        assert_eq!(read("Notum Wars Update: The clan organization The organization Men lost their base in Perpetual Wastelands."), Some(Heard::Lost { loser: "The organization Men".into(), place: "Perpetual Wastelands".into() }));
        assert_eq!(read("The Clan organization Red Dawn attacked the Omni Northern Star at their base in Mort."), None);
        assert_eq!(read("Wanderer just attacked the Omni organization Northern Star's tower in Mort at location (1234, 567)."), None);
        assert_eq!(read("The attackers won!!"), None);
    }

    #[test]
    fn the_winners_cities_celebrate_for_ten_minutes() {
        let start = Instant::now();
        let mut wars = Wars::new();
        assert!(!wars.celebrating(540, start));
        assert_eq!(wars.heard(WON, start), Some(Side::Clan));
        // (Old Athen, West Athens and Tir; not the others' cities, nor the land outside)
        for (playfield, on) in [(540, true), (545, true), (640, true), (566, false), (800, false), (700, false), (735, false), (655, false)] {
            assert_eq!(wars.celebrating(playfield, start + Duration::from_secs(1)), on, "{playfield}");
        }
        assert!(wars.celebrating(540, start + LENGTH - Duration::from_secs(1)));
        assert!(!wars.celebrating(540, start + LENGTH));
        // (another victory of the side begins the ten minutes anew; another side's has its own)
        assert_eq!(wars.heard(WON, start + Duration::from_secs(500)), Some(Side::Clan));
        assert!(wars.celebrating(540, start + Duration::from_secs(1000)));
        wars.start(Side::Omni, start);
        assert!(wars.celebrating(700, start + Duration::from_secs(1)) && !wars.celebrating(566, start + Duration::from_secs(1)));
        wars.stop();
        assert!(!wars.celebrating(540, start + Duration::from_secs(501)) && !wars.celebrating(700, start + Duration::from_secs(1)));
    }

    #[test]
    fn a_lost_base_goes_to_its_last_attackers() {
        let start = Instant::now();
        let mut wars = Wars::new();
        // (nobody was heard attacking: nobody is celebrated)
        assert_eq!(wars.heard(LOST, start), None);
        assert_eq!(wars.heard(ATTACK, start), None);
        assert_eq!(wars.heard(&ATTACK.replace("The Neutral organization Lost & Found", "The Clan organization Red Dawn"), start + Duration::from_secs(60)), None);
        // (other towers in the same land, and the same organization's elsewhere, are not these)
        assert_eq!(wars.heard(&LOST.replace("Northern Star", "Southern Star"), start + Duration::from_secs(90)), None);
        assert_eq!(wars.heard(&LOST.replace("Mort", "Avalon"), start + Duration::from_secs(90)), None);
        assert_eq!(wars.heard(LOST, start + Duration::from_secs(120)), Some(Side::Clan));
        assert!(wars.celebrating(640, start + Duration::from_secs(121)) && !wars.celebrating(566, start + Duration::from_secs(121)));
        // (the attack before it is still there for a loss told twice; one too long ago is forgotten)
        assert_eq!(wars.heard(LOST, start + Duration::from_secs(130)), Some(Side::Neutral));
        assert_eq!(wars.heard(ATTACK, start), None);
        assert_eq!(wars.heard(LOST, start + ATTACK_KEPT), None);
    }

    #[test]
    fn only_the_servers_lines_of_a_tower_channel_count() {
        assert_eq!(heard(3, "", WON), None);
        assert_eq!(heard(TOWER_CHANNEL, "Wanderer", WON), None);
        assert!(!celebrating(540));
        assert_eq!(heard(TOWER_CHANNEL, "", WON), Some(Side::Clan));
        assert!(celebrating(540) && !celebrating(700));
        hold(None);
        assert!(!celebrating(540));
        hold(Some(Side::Omni));
        assert!(celebrating(710));
        hold(None);
    }

    #[test]
    fn every_city_of_the_parades_has_a_side() {
        for playfield in crate::confetti::CITIES {
            assert!(side_of_city(playfield).is_some(), "{playfield}");
        }
    }
}
