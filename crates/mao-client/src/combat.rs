//! The fight's own rules on the client's side, from Gamecode: whom the targeting keys pick (`N3Msg_GetCloseTarget`
//! 0x1001c49a, called by GUI.dll's `TargetingModule_t::Get{Next,Prev}{Hostile,Friendly}TargetMessage`) and what the attack
//! key does (`N3Msg_DefaultAttack` 0x10028147 with the selection and `false`, from Interfaces.dll 0x10007cba; its check
//! FUN_10069a9f and the sender FUN_1006817d).

use std::time::{Duration, Instant};

/// The radius the targeting keys look in (the locality query's 100, 0x10156eb0).
pub const TARGET_RADIUS: f32 = 100.0;
/// What a candidate nearer than the current target (or as near and listed before it) is pushed back by, so the order wraps
/// (0x10158870).
const WRAP: f32 = 1000.0;

/// A character the targeting keys can pick: its identity, place and side (stat 33, the full update's packed word).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Candidate {
    pub id: u32,
    pub position: [f32; 3],
    pub side: u8,
    /// Whether `N3Msg_GetCloseTarget` takes it for one of one's own side whatever its own side is: a player in the own
    /// team's list (FUN_10065d65) or, in a raid, in any of the raid's lists (FUN_10065dab); a creature whose master
    /// (stat 196) is oneself or such a member. (The client knows only its own pets' masters.)
    pub mate: bool,
}

/// Whether a side is a friend's: the same as one's own.
pub fn friendly(own_side: u8, side: u8) -> bool {
    own_side == side
}

/// Whether a candidate is a friend for the targeting keys (`N3Msg_GetCloseTarget` 0x1001c49a): a mate's side counts as
/// one's own (0x1001c6db), else its own side is compared.
pub fn friend(own_side: u8, c: &Candidate) -> bool {
    c.mate || friendly(own_side, c.side)
}

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// How far over its place a character's eyes are for a line of sight (Gamecode 0x10158454).
pub const EYES: f32 = 1.6;

/// The characters `N3Msg_GetCloseTarget` chooses among. Its list is made by a `TargetSelector_t` (Gamecode FUN_10023dbd),
/// which the playfield hands every character within [`TARGET_RADIUS`] of one's own (FUN_10025d12) and which keeps
/// those `n3Playfield_t::LineOfSight` sees from [`EYES`] over one's own place to [`EYES`] over theirs: a monster behind a
/// wall, a hill or a shut door is not stepped to. The current target is looked up by itself for its distance, seen or
/// not; where the selector did not keep it, its place in the list is the end (FUN_10023f8c finds none), which is where
/// it is put here.
pub fn in_sight(own: [f32; 3], current: Option<u32>, list: Vec<Candidate>, sight: &dyn Fn([f32; 3], [f32; 3]) -> bool) -> Vec<Candidate> {
    let eyes = |p: [f32; 3]| [p[0], p[1] + EYES, p[2]];
    let mut unseen = None;
    let mut kept = Vec::with_capacity(list.len());
    for c in list {
        if distance(c.position, own) <= TARGET_RADIUS && sight(eyes(own), eyes(c.position)) {
            kept.push(c);
        } else if Some(c.id) == current {
            unseen = Some(c);
        }
    }
    kept.extend(unseen);
    kept
}

/// `N3Msg_GetCloseTarget(current, next, friendly)`: among the characters within [`TARGET_RADIUS`] (in the list's order,
/// neither oneself nor the current target) of the wanted kind, the one whose distance is the least (`next`) or the most
/// (not `next`) past the current target's, the nearer ones wrapped round by [`WRAP`]; none when there is none.
pub fn close_target(own: [f32; 3], own_side: u8, current: Option<u32>, list: &[Candidate], next: bool, want_friendly: bool) -> Option<u32> {
    let current_at = current.and_then(|c| list.iter().position(|x| x.id == c));
    let (current_distance, current_index) = current_at.map_or((0.0, 0), |i| (distance(list[i].position, own), i));
    let mut best: Option<(f32, u32)> = None;
    for (i, c) in list.iter().enumerate() {
        if Some(c.id) == current || distance(c.position, own) > TARGET_RADIUS || friend(own_side, c) != want_friendly {
            continue;
        }
        let mut d = distance(c.position, own) - current_distance;
        if d < 0.0 {
            d += WRAP;
        }
        if d == 0.0 && i < current_index {
            d += WRAP;
        }
        let better = match best {
            None => true,
            Some((b, _)) if next => d < b,
            Some((b, _)) => d > b,
        };
        if better {
            best = Some((d, c.id));
        }
    }
    best.map(|b| b.1)
}

/// What the attack key (or a Ctrl + click) does: the fight stopped first (`N3Msg_StopAttack`: the `StopFight` message),
/// an attack sent (FUN_1006817d: the `Attack` message, with its flag: 2 when a fight was left for it), and the feedback
/// lines (text.mdb's names), in order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Attack {
    pub stop: bool,
    pub start: Option<(u32, u8)>,
    pub lines: Vec<&'static str>,
    /// An item's requirements refused it (FUN_100816f6 with its feedback on): their own lines come before `lines`.
    pub requirements: bool,
}

/// What the attack key's target is, as FUN_10069a9f looks at it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Nothing,
    Yourself,
    /// A character: whether it is dead, whether it fights oneself (its fight target is the own character: always
    /// attackable, 0x10069e86), whether it is in the own team or raid (FUN_10065d65 / FUN_10065dab), and what the check
    /// reads of its stats ([`Facts`]).
    Character { dead: bool, fights_me: bool, mate: bool, facts: Facts },
    /// An item standing in the world (`SimpleItem_t`): whether its flags have 0x10000000, and whether its requirements
    /// for action 11 are met (FUN_100816f6(0xb, own)).
    Item { attackable: bool, met: bool },
    /// Anything else (a terminal: no dynel).
    Other,
}

/// What FUN_10069a9f reads of a target character's stats (the client holds another's stats from the server's `Stat`
/// messages, as the original's dynel does; 0 for a stat never told): its state flags (stat 224, `Features`), stat 215
/// (`GmLevel`), its health (stat 27), whether it is an NPC (+0x21c), its `NPCIsSurrendering` (449) and whether its
/// `NPCSurrenderInstance` (451) is the own character's (FUN_10001ddc: `(0xc350, stat 451)` against the own identity).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    /// The fight mode of its district ([`fight_mode`]).
    pub fight_mode: i64,
    pub flags: i64,
    pub stat_215: i64,
    pub health: i64,
    pub npc: bool,
    pub surrendering: i64,
    pub surrender_to_me: bool,
}

/// What FUN_10069a9f asks of the own character: its movement mode swimming (4) or flying (7), its state flags (stat
/// 224, read through the +0x1ec object's +0x40, the character itself: FUN_10044dd8) and its stat 215.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Own {
    pub swimming: bool,
    pub flying: bool,
    pub flags: i64,
    pub stat_215: i64,
    /// The character's byte +0x21d (`spelllist::Control`: feared, or held by the spell 0xcff0), which `N3Msg_StopAttack` and
    /// the attack's sender FUN_1006817d ask (not FUN_10069a9f).
    pub held: bool,
    /// The fight mode of the character's district (FUN_1003e3e2: [`fight_mode`]).
    pub fight_mode: i64,
}

/// The fight mode (`FightTypeAllowed_e`) of a character's district: FUN_1003e3e2 takes the playfield's district info for the
/// character's zone, its district's mode (`DistrictData_t` +0x54, 0 to 4: text.mdb's `SuppressionField100`, 75, 25, 5 and
/// 0) through the playfield's `FightModeHandler_t` (FUN_1011fddd: the district's base and the handler's changes for it,
/// clamped to 0..4); 2 when the playfield has no district info or none for the zone. The caller passes the mode through the
/// handler (`destinations::FightModeHandler`, the server's `FightModeUpdate`s: `World::district_fight_mode`).
pub fn fight_mode(district: Option<Option<u8>>) -> i64 {
    match district {
        Some(Some(mode)) => mode as i64,
        _ => 2,
    }
}

/// `n3Playfield_t::IsBattleStation` (N3.dll 0x1000c5fa): the playfield's instance (+0x1c, `GetInstance`) is past 0x111b and
/// before 0x1125, 4380 to 4388.
pub fn battlestation(playfield: u32) -> bool {
    0x111b < playfield && playfield < 0x1125
}

/// The text.mdb name (category 110) of a fight mode's line, which FUN_1003f4a3 tells when one's own character comes into a
/// district of another fight mode (FUN_1003f5b2, from FUN_1003f6e6 as its zone changes): `SuppressionField100` for 0 ...
/// `SuppressionField0` for 4.
pub fn suppression_field(mode: i64) -> Option<&'static str> {
    ["SuppressionField100", "SuppressionField75", "SuppressionField25", "SuppressionField5", "SuppressionField0"].get(usize::try_from(mode).ok()?).copied()
}

/// One's own character's PvP grace and disgrace periods: the dynel's flags +0x138 bit 2 (grace, set by FUN_1003ed59) and
/// bit 16 (disgrace, FUN_1003ef7f), which start as it crosses into a district of another fight mode (FUN_1003f4a3), and the
/// mode it came from (`carried`, +0xf4 of its `FUN_10058d5d` part), which stands for its own while either is set
/// (FUN_1003e43a). Each runs on one of the dynel's timed flags (FUN_1002dfc8: 0x40000000 the grace's, 1 the disgrace's),
/// whose end (FUN_10059e90) ends the period with its line (FUN_1003e57f, FUN_1003e5d0 with 1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Periods {
    pub carried: i64,
    pub grace: bool,
    pub disgrace: bool,
    grace_ends: Option<Instant>,
    disgrace_ends: Option<Instant>,
}

/// What FUN_1003ed59 asks of the character when a grace period would start: whether it is attacking (its attack part's
/// +0x44 not 1), whether it is in play (stat 194) and whether the district it is in has a land control range (district
/// data +0x44, the range's low end, above 0).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Crossing {
    pub attacking: bool,
    pub in_play: bool,
    pub land_control: bool,
}

impl Periods {
    /// FUN_1003e43a: the character's fight mode, its district's, or during either period the one it came with.
    pub fn current(&self, district: i64) -> i64 {
        if self.grace || self.disgrace {
            self.carried
        } else {
            district
        }
    }

    /// FUN_1003f4a3(old, new), after its suppression line: the old mode is kept (0 for none, -1); from a mode not -1, 0 or 1
    /// into 0 or 1 a disgrace period starts (FUN_1003ef7f) and the grace ends (FUN_1003e57f(0)); from -1, 0 or 1 into another
    /// a grace period starts (FUN_1003ed59) and the disgrace ends (FUN_1003e5d0(0)). The lines it tells.
    pub fn changed(&mut self, old: i64, new: i64, at: Crossing, now: Instant) -> Vec<&'static str> {
        self.carried = if old == -1 { 0 } else { old };
        let mut lines = Vec::new();
        if !(-1..=1).contains(&old) {
            if (0..=1).contains(&new) {
                self.start_disgrace(now);
                lines.extend(self.end_grace());
            }
        } else if !(0..=1).contains(&new) {
            lines.extend(self.start_grace(at, now));
            lines.extend(self.end_disgrace());
        }
        lines
    }

    /// FUN_1003ef7f: not in grace, the disgrace flag is set and its timer started anew for 60 seconds. (Its signal to the
    /// interface, AFCM module 0x37 with the character, is not ported: what shows it was not traced.)
    fn start_disgrace(&mut self, now: Instant) {
        if !self.grace {
            self.disgrace = true;
            self.disgrace_ends = Some(now + Duration::from_secs(60));
        }
    }

    /// FUN_1003ed59: none while in disgrace; while attacking `Feedback_NoPvPGracePeriod`; else the grace flag is set, and
    /// in play its timer is started anew: 60 seconds in a district with a land control range, else 15. (Its signal AFCM
    /// 0x37, as above, is not ported.)
    pub fn start_grace(&mut self, at: Crossing, now: Instant) -> Option<&'static str> {
        if self.disgrace {
            return None;
        }
        if at.attacking {
            return Some("Feedback_NoPvPGracePeriod");
        }
        self.grace = true;
        if at.in_play {
            self.grace_ends = Some(now + Duration::from_secs(if at.land_control { 60 } else { 15 }));
        }
        None
    }

    /// FUN_1003e57f: a grace period ends (its timer too): `Feedback_PvPGracePeriodEnded`. An attack started (FUN_1006a1b1
    /// with a target) ends it so.
    pub fn end_grace(&mut self) -> Option<&'static str> {
        self.grace_ends = None;
        std::mem::take(&mut self.grace).then_some("Feedback_PvPGracePeriodEnded")
    }

    /// FUN_1003e5d0: a disgrace period ends: `Feedback_PvPDisgracePeriodEnded`.
    fn end_disgrace(&mut self) -> Option<&'static str> {
        self.disgrace_ends = None;
        std::mem::take(&mut self.disgrace).then_some("Feedback_PvPDisgracePeriodEnded")
    }

    /// The timed flags that ran out (FUN_10059e90: 0x40000000 ends the grace, 1 the disgrace).
    pub fn tick(&mut self, now: Instant) -> Vec<&'static str> {
        let mut lines = Vec::new();
        if self.grace_ends.is_some_and(|t| t <= now) {
            lines.extend(self.end_grace());
        }
        if self.disgrace_ends.is_some_and(|t| t <= now) {
            lines.extend(self.end_disgrace());
        }
        lines
    }

    /// `CharInPlay` (FUN_10072b96): a character still in grace asks FUN_1003ed59 again, now in play.
    pub fn in_play(&mut self, at: Crossing, now: Instant) -> Option<&'static str> {
        if self.grace {
            self.start_grace(at, now)
        } else {
            None
        }
    }
}

/// FUN_10069a9f(target, with feedback), for a player's own character: whether the target may be attacked, and the line
/// it says when it may not. In its order: nothing there, or not a character (a terminal: no dynel), is refused without a
/// word; an item (`SimpleItem_t`, before any of the character's own checks) `Feedback_YouCantAttackThisItem` without its
/// flag 0x10000000, else by its requirements for action 11; oneself `Feedback_YouCantAttackYourself`; a target with state flag 0x20000000 `Feedback_CantbeAttacked`; one's
/// own flag 0x80000000 with one's own stat 215 set may attack any character (0x10069c3a: the own character's +0x1ec,
/// then its stat 0xd7), as may anyone at a target with the same of its own (0x10069c6f, the target's +0x1ec and stat
/// 0xd7); swimming `Feedback_YouCantAttackWhileSwimming`; flag 0x400 or flying `Feedback_YoureUnableToAttack`; a dead
/// target is refused without a word while its health (stat 27) is not 0, else `Feedback_TargetIsAlreadyDead`; an NPC
/// surrendering (stat 449 1 or 2, 0x10069d64): to oneself (stat 451) and done (2) `Feedback_YouAcceptedSurrender`, to
/// another `Feedback_TargetIsSurrendering` (1) or `Feedback_TargetHasSurrendered` (2); one that fights oneself may be
/// attacked; a team or raid member is refused with the local `CharacterAction` 0x76 of parameter 5 (FUN_100692b4, which
/// FUN_1005d61f's table 0x1005f62e says as `Feedback_NotAllowedToAttackTeamMembers`). The suppression gas line, which only tells, is
/// [`can_attack_told`]'s. Not checked: the own stat 673 test at the start, and the team check's word at the character's
/// +0x1f0 (5 lets a team member be attacked).
pub fn can_attack(own: Own, kind: Target) -> Result<(), Option<&'static str>> {
    can_attack_told(own, kind).0
}

/// [`can_attack`] with whether FUN_10069a9f also told `Feedback_TargetIsInADistrictWithHigherSuppression` on the way: for a
/// character target that got past the surrender checks and does not fight oneself, when its district's fight mode is
/// below one's own (0x10069e67..0x10069ee8). The line refuses nothing.
pub fn can_attack_told(own: Own, kind: Target) -> (Result<(), Option<&'static str>>, bool) {
    let told = matches!(kind, Target::Character { fights_me: false, facts, .. } if facts.fight_mode < own.fight_mode);
    let result = judge(own, kind);
    // (the line is said only on the way past the checks before it: an attack refused before then never reaches it)
    let reached = match result {
        Ok(()) => true,
        Err(Some(line)) => line == "Feedback_NotAllowedToAttackTeamMembers",
        Err(None) => false,
    };
    (result, told && reached && !matches!(kind, Target::Character { facts, .. } if (facts.flags as u32 & 0x8000_0000 != 0 && facts.stat_215 != 0) || (own.flags as u32 & 0x8000_0000 != 0 && own.stat_215 != 0)))
}

fn judge(own: Own, kind: Target) -> Result<(), Option<&'static str>> {
    let Target::Character { dead, fights_me, mate, facts } = kind else {
        return match kind {
            Target::Yourself => Err(Some("Feedback_YouCantAttackYourself")),
            Target::Item { attackable: false, .. } => Err(Some("Feedback_YouCantAttackThisItem")),
            Target::Item { met: true, .. } => Ok(()),
            _ => Err(None),
        };
    };
    if facts.flags as u32 & 0x2000_0000 != 0 {
        return Err(Some("Feedback_CantbeAttacked"));
    }
    if own.flags as u32 & 0x8000_0000 != 0 && own.stat_215 != 0 {
        return Ok(());
    }
    if facts.flags as u32 & 0x8000_0000 != 0 && facts.stat_215 != 0 {
        return Ok(());
    }
    if own.swimming {
        return Err(Some("Feedback_YouCantAttackWhileSwimming"));
    }
    if own.flags & 0x400 != 0 || own.flying {
        return Err(Some("Feedback_YoureUnableToAttack"));
    }
    if dead {
        return Err(if facts.health != 0 { None } else { Some("Feedback_TargetIsAlreadyDead") });
    }
    if facts.npc && matches!(facts.surrendering, 1 | 2) {
        match (facts.surrender_to_me, facts.surrendering) {
            (true, 2) => return Err(Some("Feedback_YouAcceptedSurrender")),
            (true, _) => {}
            (false, 1) => return Err(Some("Feedback_TargetIsSurrendering")),
            (false, _) => return Err(Some("Feedback_TargetHasSurrendered")),
        }
    }
    if fights_me {
        return Ok(());
    }
    if mate {
        return Err(Some("Feedback_NotAllowedToAttackTeamMembers"));
    }
    Ok(())
}

/// `N3Msg_DefaultAttack(selection, switching)` (0x10028147; the attack key passes `false`, Interfaces.dll 0x10007cba;
/// `N3Msg_SwitchTarget` 0x10028422 `true`): a fighting character stops first; swimming (mode 4) then says
/// `Feedback_CantAttackInThisState` and nothing more; a fight that was going on ends there for the attack key, and for a
/// switch to the one fought. Else the target is checked ([`can_attack`]); a refusal's own line is followed by
/// `Feedback_UnableToAttackTarget`. An attack still on its way (FUN_1006817d's +0x79) says
/// `Feedback_PleaseWaitUntilPreviousAction`, and so does a held character (`Own::held`, FUN_1006817d's +0x21d), whose
/// `N3Msg_StopAttack` also sends nothing. `fought` is who the character fights now.
pub fn default_attack(fought: Option<u32>, fighting: bool, switching: bool, own: Own, pending: bool, target: Option<u32>, kind: Target) -> Attack {
    let mut a = Attack { stop: fighting && !own.held, ..Attack::default() };
    if own.swimming {
        a.lines.push("Feedback_CantAttackInThisState");
        return a;
    }
    if fighting && (!switching || (target.is_some() && target == fought)) {
        return a;
    }
    let (judged, told) = can_attack_told(own, kind);
    if told {
        a.lines.push("Feedback_TargetIsInADistrictWithHigherSuppression");
    }
    match (judged, target) {
        (Ok(()), Some(t)) if !pending && !own.held => a.start = Some((t, if fighting { 2 } else { 0 })),
        (Ok(()), Some(_)) => a.lines.push("Feedback_PleaseWaitUntilPreviousAction"),
        (refusal, _) => {
            a.requirements = matches!(kind, Target::Item { attackable: true, met: false });
            a.lines.extend(refusal.err().flatten());
            a.lines.push("Feedback_UnableToAttackTarget");
        }
    }
    a
}

/// FUN_1004e925: the nano cost modifier in percent: stat 318, for a player at least its breed's (Solitus and Opifex 50,
/// Nanomage 45, Atrox 55).
pub fn nano_cost_modifier(stat_318: i64, breed: i64, player: bool) -> i64 {
    let floor = match breed {
        1 | 2 => 50,
        3 => 45,
        4 => 55,
        _ => 0,
    };
    if player { stat_318.max(floor) } else { stat_318 }
}

/// The radius the original counts for each body in a special attack's range: the field it reads (+0x30 of the object at
/// a character's +0x1ec, Gamecode FUN_10067f0a) is 1.0 from that object's constructor (FUN_1004496c), and nothing was found
/// to change it.
pub const BODY_RADIUS: f32 = 1.0;

/// How far a special attack reaches with an item of this range (stat 287), for a character with this bonus (stat 380, in
/// percent): the range and the bonus's share of it, cut to a whole metre, no more than 40 (Gamecode FUN_1009abd5).
pub fn special_range(range: i64, bonus: i64) -> i64 {
    ((bonus as f64 * range as f64 / 100.0 + range as f64) as i64).min(40)
}

/// Whether a special attack reaches a target this far away, centre to centre (Gamecode FUN_10067f0a): the distance less the
/// attacker's body and, for a character, the target's, must be less than the reach (not equal).
pub fn special_reaches(distance: f32, character: bool, range: i64, bonus: i64) -> bool {
    let gap = distance - BODY_RADIUS - if character { BODY_RADIUS } else { 0.0 };
    special_range(range, bonus) as f64 > gap as f64
}

/// What casting depends on: the character's own state and its nano.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Caster {
    /// Dead: the client's own refusal, without a line (the original's check has none for it).
    pub dead: bool,
    /// Its stat 0x296 (662) is set: it is in a vehicle.
    pub vehicle: bool,
    /// Its state flags (stat 224) have 0x800.
    pub forbidden: bool,
    /// Its state flags lack 2 (a fear takes it, `spelllist::Control`).
    pub unavailable: bool,
    pub moving: bool,
    /// Movement mode 4.
    pub swimming: bool,
    /// Movement mode 5 (`WaitState` 0xe here).
    pub crawling: bool,
    pub falling: bool,
    /// Movement modes 8, 0xb and 0xc: sitting, sleeping, lounging (and 9, which the client does not keep).
    pub sitting: bool,
    /// The current nano (stat 214).
    pub nano: i64,
}

/// FUN_1004fbe4 (`N3Msg_CastNanoSpell`'s check) up to the nano's cost: why a nano program can't be cast, with the feedback line
/// (and its number), in the original's order (every line with the category 0x42000018): in a vehicle (stat 0x296)
/// `Feedback_NotInVehicle`; state flag 0x800 `Feedback_ExecutingProgramsForbidden`; without state flag 2
/// `Feedback_ExecutingProgramsUnavailable`; moving (FUN_1005a00b, the vehicle's +0x9c) `..._MustStandStill`; swimming (mode
/// 4), crawling (5), falling (+0x52); sitting, sleeping or lounging (modes 8, 9, 0xb, 0xc)
/// `Feedback_YouMustBeStandingUpToExecuteNanoprogram`; then less nano (stat 0xd6) than the cost (stat 0x197, FUN_1008648b, times
/// the modifier FUN_1004e925, in percent, cut). Dead casts nothing and says nothing of itself: the client's own.
pub fn cast_refusal(caster: Caster, cost: i64, modifier: i64) -> Option<(&'static str, Option<i64>)> {
    if caster.dead {
        return Some(("", None));
    }
    let state = [
        (caster.vehicle, "Feedback_NotInVehicle"),
        (caster.forbidden, "Feedback_ExecutingProgramsForbidden"),
        (caster.unavailable, "Feedback_ExecutingProgramsUnavailable"),
        (caster.moving, "Feedback_UnableToExecuteProgramsMustStandStill"),
        (caster.swimming, "Feedback_YouCantExecuteNanoprogramsWhileSwimming"),
        (caster.crawling, "Feedback_YouCantExecuteNanoprogramsWhileCrawling"),
        (caster.falling, "Feedback_YouCantExecuteNanoprogramsWhileFalling"),
        (caster.sitting, "Feedback_YouMustBeStandingUpToExecuteNanoprogram"),
    ];
    if let Some(&(_, line)) = state.iter().find(|s| s.0) {
        return Some((line, None));
    }
    let needed = (cost as f64 * modifier as f64 / 100.0) as i64;
    (caster.nano < needed).then_some(("Feedback_YouNeedAtLeastRemainingNano", Some(needed)))
}

/// What the nano stacking rules read of a nano program's template: its flags (stat 0), its stacking order (stat 0x227, 551),
/// its strain (stat 0x4b, 75) and the five more lines it belongs to (stats 0x222–0x226, 546–550).
///
/// A stat the template does not have is what `NanoItem_t`'s defaults make it (Gamecode FUN_10086142, set before the
/// template's own stats are): the order and the five lines 0, and **the strain the nano's own id** (`SetStat(0x4b,
/// this[0x2a])`, the instance of its identity at +0xa4). So a nano with no strain of its own is of a line with
/// nothing but itself. Until 2026-11-28 a missing strain was read as 0 here: the 4,976 nano programs without one
/// (of 10,964: the pets' among them) were all one line, and any of them was refused while another with a higher
/// order ran ("NCU error: Better nano program already running", the user's Engineer who could not make a robot).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NanoLine {
    pub flags: i64,
    pub order: i64,
    pub strain: i64,
    pub lines: [i64; 5],
}

impl NanoLine {
    /// The line of the nano `id`, its template's stats read by `stat` (none: the template has not that stat).
    pub fn of(id: u32, stat: impl Fn(u32) -> Option<i64>) -> NanoLine {
        NanoLine { flags: stat(0).unwrap_or(0), order: stat(0x227).unwrap_or(0), strain: stat(0x4b).unwrap_or(id as i64), lines: std::array::from_fn(|k| stat(0x222 + k as u32).unwrap_or(0)) }
    }
}

/// FUN_1004e70e: whether a running nano is of the new one's line in the way asked. Not `replacing` (FUN_1004fb6a): the running
/// one stacks above (its order higher than the new one's); `replacing` (FUN_1004fb8d): the new one stacks at least as high.
/// The line: when neither has any of the five more lines, the same strain; else any of the running one's six (strain and
/// lines) that is not 0 among the new one's six (FUN_10051e9e).
pub fn same_line(new: &NanoLine, running: &NanoLine, replacing: bool) -> bool {
    if replacing && new.order < running.order || !replacing && running.order <= new.order {
        return false;
    }
    one_line(new, running)
}

/// The line part of [`same_line`], whatever the two stack as (FUN_10051e9e): when neither has any of the five more
/// lines, the same strain; else any of the running one's six (strain and lines) that is not 0 among the new one's six.
pub fn one_line(new: &NanoLine, running: &NanoLine) -> bool {
    if running.lines.iter().sum::<i64>() == 0 && new.lines.iter().sum::<i64>() == 0 {
        return running.strain == new.strain;
    }
    let theirs = [running.strain, running.lines[0], running.lines[1], running.lines[2], running.lines[3], running.lines[4]];
    let ours = [new.strain, new.lines[0], new.lines[1], new.lines[2], new.lines[3], new.lines[4]];
    theirs.iter().any(|&v| v != 0 && ours.contains(&v))
}

/// The stacking refusals of FUN_1004fbe4 for a nano at a target running `running` (FUN_1004f8ac over the target's running
/// list): one of its line stacking above it `Feedback_NCUErrorBetterProgramRunning` (FUN_1004fb6a); a nano with the flag
/// 0x800000 that would replace one of its line `Feedback_NCUErrorNanoprogramCantReplaceOther` (FUN_1004fb8d).
pub fn stacking_refusal(new: &NanoLine, running: &[NanoLine]) -> Option<&'static str> {
    if running.iter().any(|r| same_line(new, r, false)) {
        return Some("Feedback_NCUErrorBetterProgramRunning");
    }
    if new.flags & 0x80_0000 != 0 && running.iter().any(|r| same_line(new, r, true)) {
        return Some("Feedback_NCUErrorNanoprogramCantReplaceOther");
    }
    None
}

/// FUN_1004fbe4's range for a nano (FUN_1008658e): its stat 0x11f (287) with the caster's stat 0x17d (381) share of it, cut,
/// at most 40 (as a special's, [`special_range`]); the gap is the distance less both bodies.
/// `Feedback_TargetOutOfRangeForNanoprogram` when the gap, cut to whole metres, is past it (FUN_1004fbe4);
/// `Feedback_TargetIsOutsideRange` when the gap itself is (FUN_1004ed2f, after the line of sight).
pub fn nano_range_line(distance: f32, range: i64, bonus: i64) -> Option<&'static str> {
    let reach = special_range(range, bonus);
    let gap = distance - BODY_RADIUS - BODY_RADIUS;
    if gap as i64 > reach {
        Some("Feedback_TargetOutOfRangeForNanoprogram")
    } else if (reach as f64) < gap as f64 {
        Some("Feedback_TargetIsOutsideRange")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    /// `MAO_GAME`: the game's nano programs without a strain of their own (the pets' among them) are each a line of
    /// their own: none is refused for another that runs, whatever its order. Read as strain 0, as until 2026-11-28,
    /// a robot's program was refused under any of the thousands of them with a higher order.
    #[test]
    fn the_games_nanos_without_a_strain_do_not_stack_against_each_other() {
        use super::{NanoLine, stacking_refusal};
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap();
        let ids: Vec<mao_formats::resource::Id> = db.ids().unwrap().filter_map(Result::ok).filter(|i| i.kind == mao_formats::item::NANO_TEMPLATE).collect();
        let (mut lines, mut named) = (Vec::new(), std::collections::BTreeMap::new());
        for id in &ids {
            let Some(item) = db.get(*id).ok().flatten().and_then(|d| mao_formats::item::Item::parse(&d)) else { continue };
            let line = NanoLine::of(id.instance, |s| item.stat(s).map(|v| v as i64));
            if item.stat(0x4b).is_none() {
                lines.push(line);
            }
            named.insert(item.name.clone(), (line, item.stat(0x4b)));
        }
        assert!(lines.len() > 4000, "{} nanos without a strain", lines.len());
        // (an Engineer's robot: no strain, order 58; the old reading)
        let (robot, strain) = named["Slayerdroid Guardian"];
        assert_eq!((strain, robot.order, robot.strain), (None, 58, 45671));
        let as_before: Vec<NanoLine> = lines.iter().map(|l| NanoLine { strain: 0, ..*l }).collect();
        let refused_before = as_before.iter().filter(|running| stacking_refusal(&NanoLine { strain: 0, ..robot }, std::slice::from_ref(running)).is_some()).count();
        assert_eq!(refused_before, 779);
        // (now: under none of them)
        assert_eq!(stacking_refusal(&robot, &lines), None);
        // (and none of them under the rest, taken a few hundred at a time)
        for new in lines.iter().step_by(37) {
            let others: Vec<NanoLine> = lines.iter().filter(|l| l.strain != new.strain).copied().collect();
            assert_eq!(stacking_refusal(new, &others), None, "{new:?}");
        }
        // (a strain the template has still stacks: a weaker one of a line is refused under a stronger)
        let with: Vec<&NanoLine> = named.values().filter(|(_, s)| s.is_some_and(|s| s != 0)).map(|(l, _)| l).collect();
        let pair = with.iter().find_map(|a| with.iter().find(|b| b.strain == a.strain && b.order > a.order && a.lines == [0; 5] && b.lines == [0; 5]).map(|b| (**a, **b))).expect("two of a strain");
        assert_eq!(stacking_refusal(&pair.0, &[pair.1]), Some("Feedback_NCUErrorBetterProgramRunning"));
    }

    /// TGT-004: FUN_1003f4a3 and its periods. Into a district of mode 2 and up from 0 or 1 a grace period starts (15 s
    /// outside land control, 60 s inside), the mode one came with standing for one's own (FUN_1003e43a); back into 0 or 1
    /// from 2 and up the grace ends and, not in grace, a disgrace period of 60 s starts. Attacking, no grace is given; in
    /// disgrace, none starts. The timers end the periods with their lines.
    #[test]
    fn crossing_districts_gives_grace_and_disgrace() {
        use super::{Crossing, Periods};
        use std::time::{Duration, Instant};
        let t0 = Instant::now();
        let free = Crossing { attacking: false, in_play: true, land_control: false };
        let mut p = Periods::default();
        assert_eq!(p.changed(1, 3, free, t0), Vec::<&str>::new());
        assert!(p.grace && !p.disgrace);
        assert_eq!((p.current(3), p.carried), (1, 1));
        assert_eq!(p.tick(t0 + Duration::from_secs(14)), Vec::<&str>::new());
        assert_eq!(p.tick(t0 + Duration::from_secs(15)), vec!["Feedback_PvPGracePeriodEnded"]);
        assert_eq!(p.current(3), 3);
        // (back into a mode of 0 or 1: disgrace for 60 s, carrying the 3)
        assert_eq!(p.changed(3, 0, free, t0), Vec::<&str>::new());
        assert!(p.disgrace && !p.grace);
        assert_eq!(p.current(0), 3);
        // (in disgrace no grace starts, and the disgrace ends on going back)
        assert_eq!(p.changed(0, 2, free, t0), vec!["Feedback_PvPDisgracePeriodEnded"]);
        assert!(!p.grace && !p.disgrace);
        // (in grace, going back gives no disgrace: the grace only ends)
        let mut p = Periods::default();
        p.changed(-1, 4, Crossing { land_control: true, ..free }, t0);
        assert_eq!(p.carried, 0);
        assert_eq!(p.tick(t0 + Duration::from_secs(59)), Vec::<&str>::new());
        assert_eq!(p.changed(4, 1, free, t0), vec!["Feedback_PvPGracePeriodEnded"]);
        assert!(!p.disgrace);
        // (attacking: no grace)
        let mut p = Periods::default();
        assert_eq!(p.changed(0, 2, Crossing { attacking: true, ..free }, t0), vec!["Feedback_NoPvPGracePeriod"]);
        assert!(!p.grace);
        // (not in play: grace without a timer until `CharInPlay`)
        let mut p = Periods::default();
        p.changed(0, 2, Crossing { in_play: false, ..free }, t0);
        assert_eq!(p.tick(t0 + Duration::from_secs(600)), Vec::<&str>::new());
        assert_eq!(p.in_play(free, t0), None);
        assert_eq!(p.tick(t0 + Duration::from_secs(15)), vec!["Feedback_PvPGracePeriodEnded"]);
        // (between two modes on the same side of the line nothing starts)
        let mut p = Periods::default();
        assert_eq!(p.changed(2, 4, free, t0), Vec::<&str>::new());
        assert!(!p.grace && !p.disgrace);
        assert_eq!(p.carried, 2);
    }

    /// CMB-022: Brawl's item reaches 3 m past the two bodies, so a target 4.9 m away is reached and one 5 m away is not;
    /// a bonus of 50 % makes it 4 m (cut, not rounded); no item reaches past 40 m.
    #[test]
    fn a_special_reaches_by_its_items_range() {
        assert!(special_reaches(4.9, true, 3, 0) && !special_reaches(5.0, true, 3, 0));
        assert!(special_reaches(3.9, false, 3, 0) && !special_reaches(4.0, false, 3, 0));
        assert_eq!((special_range(3, 50), special_range(3, 40), special_range(30, 100)), (4, 4, 40));
        assert!(special_reaches(11.5, true, 10, 0) && !special_reaches(12.0, true, 10, 0));
    }

    #[test]
    fn casting_needs_standing_and_nano() {
        let still = Caster { nano: 100, ..Default::default() };
        assert_eq!(cast_refusal(still, 80, 100), None);
        // (FUN_1004fbe4's order: a vehicle before the state flags, moving before swimming, sitting last)
        let all = Caster { vehicle: true, forbidden: true, unavailable: true, moving: true, swimming: true, crawling: true, falling: true, sitting: true, ..still };
        assert_eq!(cast_refusal(all, 80, 100), Some(("Feedback_NotInVehicle", None)));
        assert_eq!(cast_refusal(Caster { vehicle: false, ..all }, 80, 100), Some(("Feedback_ExecutingProgramsForbidden", None)));
        assert_eq!(cast_refusal(Caster { forbidden: false, vehicle: false, ..all }, 80, 100), Some(("Feedback_ExecutingProgramsUnavailable", None)));
        assert_eq!(cast_refusal(Caster { moving: true, swimming: true, ..still }, 80, 100), Some(("Feedback_UnableToExecuteProgramsMustStandStill", None)));
        assert_eq!(cast_refusal(Caster { crawling: true, ..still }, 80, 100), Some(("Feedback_YouCantExecuteNanoprogramsWhileCrawling", None)));
        assert_eq!(cast_refusal(Caster { sitting: true, ..still }, 80, 100), Some(("Feedback_YouMustBeStandingUpToExecuteNanoprogram", None)));
        // (the range: 10 m and the two bodies; the gap cut to whole metres first, then the gap itself)
        assert_eq!(nano_range_line(12.0, 10, 0), None);
        assert_eq!(nano_range_line(12.5, 10, 0), Some("Feedback_TargetIsOutsideRange"));
        assert_eq!(nano_range_line(13.0, 10, 0), Some("Feedback_TargetOutOfRangeForNanoprogram"));
        assert_eq!(nano_range_line(14.9, 10, 30), None);
        // (NAN-041: the stacking: a better one of the strain running refuses; a weaker one is replaced, unless the new one
        // has the flag 0x800000; the lines 546-550 tie nanos of other strains)
        let nano = |order: i64, strain: i64, lines: [i64; 5], flags: i64| NanoLine { flags, order, strain, lines };
        let new = nano(10, 147, [0; 5], 0);
        assert_eq!(stacking_refusal(&new, &[nano(20, 147, [0; 5], 0)]), Some("Feedback_NCUErrorBetterProgramRunning"));
        assert_eq!(stacking_refusal(&new, &[nano(10, 147, [0; 5], 0), nano(5, 147, [0; 5], 0), nano(50, 196, [0; 5], 0)]), None);
        assert_eq!(stacking_refusal(&nano(10, 147, [0; 5], 0x80_0000), &[nano(10, 147, [0; 5], 0)]), Some("Feedback_NCUErrorNanoprogramCantReplaceOther"));
        assert_eq!(stacking_refusal(&nano(10, 223, [151, 3, 0, 0, 0], 0), &[nano(20, 151, [0; 5], 0)]), Some("Feedback_NCUErrorBetterProgramRunning"));
        assert_eq!(stacking_refusal(&nano(10, 223, [151, 0, 0, 0, 0], 0), &[nano(20, 152, [0; 5], 0)]), None);
        // (a nano without a strain has its own id for one, FUN_10086142: two such are of no common line, however their
        // orders stand; the same nano again is of its own line; a strain the template has, 0 too, is the template's)
        let (pet, buff) = (NanoLine::of(45671, |s| (s == 0x227).then_some(58)), NanoLine::of(26421, |s| (s == 0x227).then_some(200)));
        assert_eq!((pet.strain, pet.order, pet.lines, buff.strain), (45671, 58, [0; 5], 26421));
        assert_eq!(stacking_refusal(&pet, &[buff]), None);
        assert_eq!(stacking_refusal(&pet, &[NanoLine::of(45671, |s| (s == 0x227).then_some(60))]), Some("Feedback_NCUErrorBetterProgramRunning"));
        assert_eq!(NanoLine::of(7, |s| match s { 0x4b => Some(0), 0x227 => Some(5), 0x223 => Some(9), 0 => Some(0x80_0000), _ => None }), nano(5, 0, [0, 9, 0, 0, 0], 0x80_0000));
        assert_eq!(cast_refusal(Caster { moving: true, ..still }, 80, 100), Some(("Feedback_UnableToExecuteProgramsMustStandStill", None)));
        assert_eq!(cast_refusal(Caster { falling: true, ..still }, 80, 100), Some(("Feedback_YouCantExecuteNanoprogramsWhileFalling", None)));
        assert_eq!(cast_refusal(still, 300, 50), Some(("Feedback_YouNeedAtLeastRemainingNano", Some(150))));
        assert_eq!(cast_refusal(Caster { dead: true, ..still }, 80, 100), Some(("", None)));
        assert_eq!(nano_cost_modifier(30, 3, true), 45);
        assert_eq!(nano_cost_modifier(100, 3, true), 100);
        assert_eq!(nano_cost_modifier(30, 3, false), 30);
    }

    use super::*;

    fn at(id: u32, x: f32, side: u8) -> Candidate {
        Candidate { id, position: [x, 0.0, 0.0], side, mate: false }
    }

    #[test]
    fn tab_steps_outward_and_wraps() {
        // monsters (side 3) at 5, 10 and 20 m, a guard of one's own side (1) at 7 m, one out of reach at 150 m
        let list = [at(1, 10.0, 3), at(2, 5.0, 3), at(3, 20.0, 3), at(4, 7.0, 1), at(5, 150.0, 3)];
        let own = [0.0; 3];
        // nothing targeted: the nearest hostile
        assert_eq!(close_target(own, 1, None, &list, true, false), Some(2));
        // then farther each time, then round to the nearest
        assert_eq!(close_target(own, 1, Some(2), &list, true, false), Some(1));
        assert_eq!(close_target(own, 1, Some(1), &list, true, false), Some(3));
        assert_eq!(close_target(own, 1, Some(3), &list, true, false), Some(2));
        // Shift+Tab goes back
        assert_eq!(close_target(own, 1, Some(1), &list, false, false), Some(2));
        assert_eq!(close_target(own, 1, Some(2), &list, false, false), Some(3));
        // the friendly keys: the guard only
        assert_eq!(close_target(own, 1, None, &list, true, true), Some(4));
        assert_eq!(close_target(own, 1, Some(4), &list, true, true), None);
    }

    /// The keys step only to characters in sight (`TargetSelector_t`); the target one has keeps its distance for the
    /// stepping when it is out of sight itself.
    #[test]
    fn tab_passes_over_what_is_out_of_sight() {
        // (a wall across x = 8, as high as the eyes and no higher: what stands past it is hidden, eyes to eyes)
        let wall = |a: [f32; 3], b: [f32; 3]| {
            assert_eq!((a[1], b[1]), (EYES, EYES), "from the eyes to the eyes");
            (a[0] < 8.0) == (b[0] < 8.0)
        };
        let list = vec![at(1, 10.0, 3), at(2, 5.0, 3), at(3, 20.0, 3), at(6, 6.0, 3), at(5, 150.0, 3)];
        let own = [0.0; 3];
        let seen = in_sight(own, None, list.clone(), &wall);
        assert_eq!(seen.iter().map(|c| c.id).collect::<Vec<_>>(), [2, 6]);
        assert_eq!(close_target(own, 1, None, &seen, true, false), Some(2));
        assert_eq!(close_target(own, 1, Some(2), &seen, true, false), Some(6));
        assert_eq!(close_target(own, 1, Some(6), &seen, true, false), Some(2));
        // (the target is behind the wall: it stays, last, for its distance; the step from 10 m is to the nearest)
        let seen = in_sight(own, Some(1), list.clone(), &wall);
        assert_eq!(seen.iter().map(|c| c.id).collect::<Vec<_>>(), [2, 6, 1]);
        assert_eq!(close_target(own, 1, Some(1), &seen, true, false), Some(2));
        assert_eq!(close_target(own, 1, Some(1), &seen, false, false), Some(6));
        // (nothing in the way: all within the radius)
        let seen = in_sight(own, None, list, &|_, _| true);
        assert_eq!(seen.iter().map(|c| c.id).collect::<Vec<_>>(), [1, 2, 3, 6]);
    }

    /// TGT-005: a team mate of another side, and one's own pet, are friends for the targeting keys.
    #[test]
    fn mates_are_friends_whatever_their_side() {
        let mate = Candidate { mate: true, ..at(6, 3.0, 2) };
        let list = [at(1, 10.0, 3), mate, at(4, 7.0, 1)];
        let own = [0.0; 3];
        assert_eq!(close_target(own, 1, None, &list, true, true), Some(6));
        assert_eq!(close_target(own, 1, Some(6), &list, true, true), Some(4));
        assert_eq!(close_target(own, 1, None, &list, true, false), Some(1));
        assert_eq!(close_target(own, 1, Some(1), &list, true, false), None);
    }

    #[test]
    fn the_attack_key_toggles() {
        let alive = Target::Character { dead: false, fights_me: false, mate: false, facts: Facts::default() };
        let me = Own::default();
        let start = |t: u32, flag: u8| Attack { start: Some((t, flag)), ..Attack::default() };
        let refuse = |lines: &[&'static str]| Attack { lines: lines.to_vec(), ..Attack::default() };
        assert_eq!(default_attack(Some(9), true, false, me, false, Some(9), alive), Attack { stop: true, ..Attack::default() });
        assert_eq!(default_attack(None, false, false, me, false, Some(9), alive), start(9, 0));
        assert_eq!(
            default_attack(None, false, false, me, false, Some(9), Target::Character { dead: true, fights_me: false, mate: false, facts: Facts::default() }),
            refuse(&["Feedback_TargetIsAlreadyDead", "Feedback_UnableToAttackTarget"])
        );
        assert_eq!(default_attack(None, false, false, me, false, Some(1), Target::Yourself), refuse(&["Feedback_YouCantAttackYourself", "Feedback_UnableToAttackTarget"]));
        assert_eq!(default_attack(None, false, false, me, false, None, Target::Nothing), refuse(&["Feedback_UnableToAttackTarget"]));
        assert_eq!(default_attack(None, false, false, me, false, Some(7), Target::Other), refuse(&["Feedback_UnableToAttackTarget"]));
        assert_eq!(default_attack(None, false, false, me, true, Some(9), alive), refuse(&["Feedback_PleaseWaitUntilPreviousAction"]));
        // (a target in a district of more suppression: the line, and the attack goes out all the same)
        let suppressed = Target::Character { dead: false, fights_me: false, mate: false, facts: Facts { fight_mode: 1, ..Facts::default() } };
        let at_two = Own { fight_mode: 2, ..me };
        assert_eq!(default_attack(None, false, false, at_two, false, Some(9), suppressed), Attack { start: Some((9, 0)), lines: vec!["Feedback_TargetIsInADistrictWithHigherSuppression"], ..Attack::default() });
        assert_eq!(default_attack(None, false, false, Own { fight_mode: 1, ..me }, false, Some(9), suppressed), start(9, 0));
        let fighting_me = Target::Character { dead: false, fights_me: true, mate: false, facts: Facts { fight_mode: 1, ..Facts::default() } };
        assert_eq!(default_attack(None, false, false, at_two, false, Some(9), fighting_me), start(9, 0));
        assert_eq!((fight_mode(None), fight_mode(Some(None)), fight_mode(Some(Some(1)))), (2, 2, 1));
        assert!(!battlestation(0x111b) && battlestation(0x111c) && battlestation(0x1124) && !battlestation(0x1125));
        assert_eq!((suppression_field(0), suppression_field(4), suppression_field(5)), (Some("SuppressionField100"), Some("SuppressionField0"), None));
        // (held, +0x21d: `N3Msg_StopAttack` sends nothing and FUN_1006817d says the wait line)
        let held = Own { held: true, ..me };
        assert_eq!(default_attack(Some(9), true, false, held, false, Some(9), alive), Attack::default());
        assert_eq!(default_attack(None, false, false, held, false, Some(9), alive), refuse(&["Feedback_PleaseWaitUntilPreviousAction"]));
        assert_eq!(default_attack(Some(5), true, true, held, false, Some(9), alive), refuse(&["Feedback_PleaseWaitUntilPreviousAction"]));
        // (Ctrl + click: not fighting, an attack; fighting another, a stop and an attack with the flag; the one fought, a stop)
        assert_eq!(default_attack(None, false, true, me, false, Some(9), alive), start(9, 0));
        assert_eq!(default_attack(Some(5), true, true, me, false, Some(9), alive), Attack { stop: true, ..start(9, 2) });
        assert_eq!(default_attack(Some(9), true, true, me, false, Some(9), alive), Attack { stop: true, ..Attack::default() });
        assert_eq!(
            default_attack(Some(5), true, true, me, false, Some(1), Target::Yourself),
            Attack { stop: true, ..refuse(&["Feedback_YouCantAttackYourself", "Feedback_UnableToAttackTarget"]) }
        );
    }

    /// TGT-004: FUN_10069a9f's refusals the client can tell, in their order.
    #[test]
    fn the_attack_check_refuses_as_the_original() {
        let alive = Target::Character { dead: false, fights_me: false, mate: false, facts: Facts::default() };
        let mate = Target::Character { dead: false, fights_me: false, mate: true, facts: Facts::default() };
        let me = Own::default();
        // swimming: the attack key's own line only, after the stop
        let swimming = Own { swimming: true, ..me };
        assert_eq!(default_attack(Some(5), true, false, swimming, false, Some(9), alive), Attack { stop: true, lines: vec!["Feedback_CantAttackInThisState"], start: None, requirements: false });
        assert_eq!(can_attack(swimming, alive), Err(Some("Feedback_YouCantAttackWhileSwimming")));
        // flying, or stat 224's 0x400
        assert_eq!(can_attack(Own { flying: true, ..me }, alive), Err(Some("Feedback_YoureUnableToAttack")));
        assert_eq!(can_attack(Own { flags: 0x400, ..me }, Target::Character { dead: true, fights_me: false, mate: false, facts: Facts::default() }), Err(Some("Feedback_YoureUnableToAttack")));
        assert_eq!(can_attack(Own { flags: 0x406, ..me }, alive), Err(Some("Feedback_YoureUnableToAttack")));
        // (CMB-003: one's own flag 0x80000000 with stat 215 lets one attack any character, even the dead and while
        // flying, but not oneself)
        let free = Own { flags: 0x8000_0006u32 as i64, stat_215: 1, flying: true, swimming: false, held: false, fight_mode: 0 };
        assert_eq!(default_attack(None, false, false, free, false, Some(9), Target::Character { dead: true, fights_me: false, mate: true, facts: Facts::default() }), Attack { start: Some((9, 0)), ..Attack::default() });
        assert_eq!(can_attack(free, Target::Yourself), Err(Some("Feedback_YouCantAttackYourself")));
        assert_eq!(can_attack(Own { flags: 0x8000_0000u32 as i64, ..me }, Target::Character { dead: true, fights_me: false, mate: false, facts: Facts::default() }), Err(Some("Feedback_TargetIsAlreadyDead")));
        // a team mate, unless it fights oneself
        assert_eq!(default_attack(None, false, false, me, false, Some(9), mate), Attack { lines: vec!["Feedback_NotAllowedToAttackTeamMembers", "Feedback_UnableToAttackTarget"], ..Attack::default() });
        assert_eq!(can_attack(me, Target::Character { dead: false, fights_me: true, mate: true, facts: Facts::default() }), Ok(()));
        assert_eq!(can_attack(me, Target::Yourself), Err(Some("Feedback_YouCantAttackYourself")));
    }

    /// CMB-003 / TGT-004: what FUN_10069a9f reads of the target's own stats: its flags 0x20000000 and 0x80000000 (with its
    /// stat 215), its health while dead, and an NPC's surrender (stats 449 and 451).
    #[test]
    fn the_targets_own_stats_refuse_as_the_original() {
        let me = Own::default();
        let with = |facts: Facts| Target::Character { dead: false, fights_me: false, mate: false, facts };
        // (Arete's newcomers carry 0x20000000: refused before anything else, even by one's own 0x80000000)
        let newcomer = with(Facts { flags: 0x2020_8001, ..Facts::default() });
        assert_eq!(can_attack(Own { flags: 0x8000_0000u32 as i64, stat_215: 1, ..me }, newcomer), Err(Some("Feedback_CantbeAttacked")));
        assert_eq!(default_attack(None, false, false, me, false, Some(9), newcomer).lines, vec!["Feedback_CantbeAttacked", "Feedback_UnableToAttackTarget"]);
        // (the target's own 0x80000000 with its stat 215: attackable even by a flyer)
        assert_eq!(can_attack(Own { flying: true, ..me }, with(Facts { flags: 0x8000_0000u32 as i64, stat_215: 2, ..Facts::default() })), Ok(()));
        assert_eq!(can_attack(Own { flying: true, ..me }, with(Facts { flags: 0x8000_0000u32 as i64, ..Facts::default() })), Err(Some("Feedback_YoureUnableToAttack")));
        // (dead with health left: refused without a word)
        let dead = |health: i64| Target::Character { dead: true, fights_me: false, mate: false, facts: Facts { health, ..Facts::default() } };
        assert_eq!(can_attack(me, dead(40)), Err(None));
        assert_eq!(default_attack(None, false, false, me, false, Some(9), dead(40)).lines, vec!["Feedback_UnableToAttackTarget"]);
        assert_eq!(can_attack(me, dead(0)), Err(Some("Feedback_TargetIsAlreadyDead")));
        // (an NPC's surrender: to another, surrendering or done; to oneself, done refuses and surrendering goes on)
        let surrender = |surrendering: i64, surrender_to_me: bool, npc: bool| with(Facts { npc, surrendering, surrender_to_me, ..Facts::default() });
        assert_eq!(can_attack(me, surrender(1, false, true)), Err(Some("Feedback_TargetIsSurrendering")));
        assert_eq!(can_attack(me, surrender(2, false, true)), Err(Some("Feedback_TargetHasSurrendered")));
        assert_eq!(can_attack(me, surrender(2, true, true)), Err(Some("Feedback_YouAcceptedSurrender")));
        assert_eq!(can_attack(me, surrender(1, true, true)), Ok(()));
        assert_eq!(can_attack(me, surrender(3, false, true)), Ok(()));
        assert_eq!(can_attack(me, surrender(1, false, false)), Ok(()));
        // (an item: its flag, then its requirements, whose own lines the caller tells first; flying is not asked of it)
        assert_eq!(can_attack(Own { flying: true, ..me }, Target::Item { attackable: true, met: true }), Ok(()));
        assert_eq!(default_attack(None, false, false, me, false, Some(7), Target::Item { attackable: false, met: true }).lines, vec!["Feedback_YouCantAttackThisItem", "Feedback_UnableToAttackTarget"]);
        let unmet = default_attack(None, false, false, me, false, Some(7), Target::Item { attackable: true, met: false });
        assert!(unmet.requirements && unmet.start.is_none());
        assert_eq!(unmet.lines, vec!["Feedback_UnableToAttackTarget"]);
    }
}
