//! The fight lines of the Combat tab in the original's own words: Gamecode FUN_10012c3e formats each feedback event (FUN_10012a87
//! queues it: type, victim, amount, source, text, damage type, hit type, nano) with `LDBface::GetText(110, ElfHash(name))` from
//! `cd_image/text/text.mdb` and `LDBformat::Feed`. The texts are read from the game's file; the English ones are kept here too
//! (copied from that file) for when it can't be read.

use mao_formats::ldb::{self, Arg};

/// The game's text database (`cd_image/text/text.mdb`), read once it can be (the game's folder may be set later).
pub fn texts() -> Option<&'static ldb::Texts> {
    static TEXTS: std::sync::OnceLock<ldb::Texts> = std::sync::OnceLock::new();
    if let Some(t) = TEXTS.get() {
        return Some(t);
    }
    let parsed = ldb::Texts::parse(&mao_formats::files::read(crate::theme::game_dir()?.join("cd_image/text/text.mdb")).ok()?)?;
    Some(TEXTS.get_or_init(|| parsed))
}

thread_local! {
    /// The chat group of the feedback text last asked for that has one (`chatgroups::feedback_group`).
    static GROUP: std::cell::Cell<Option<u32>> = const { std::cell::Cell::new(None) };
}

/// The chat group of the line just made here (FUN_10012c3e names it with the line), taken: a `chatwindow::Line` made
/// right after reads it. `None` for a line with no group of its own.
pub fn take_group() -> Option<u32> {
    GROUP.take()
}

/// The line just made is of the client's own pet: FUN_10012c3e's pet groups for it. A hit between others where the one
/// hit or the attacker is the client's pet is queued as 0x21 (FUN_1009b6b7) or 0x33 (a special, FUN_1006af0e), "Your
/// pet hit by other" (0x42000009) where 0x20 / 0x31 are 0x4200000a; damage to the pet is 0x1c (FUN_100a0611, even when
/// the client is the source), "Your pet hit by nano" (0x42000003) where 0x1b is 0x42000004. The pet is an NPC with the
/// 0x8000000 flag in the client's pet list (FUN_10052907); the client's list is its `AddPet` pets.
pub fn of_pet() {
    GROUP.set(GROUP.get().map(pet_group));
}

/// A group as it is for a line of the client's pet (see [`of_pet`]).
fn pet_group(group: u32) -> u32 {
    match group {
        0x4200_0004 => 0x4200_0003,
        0x4200_000a => 0x4200_0009,
        g => g,
    }
}

/// The feedback text of a name, filled in order.
fn line(name: &str, args: &[Arg]) -> String {
    if let Some(group) = crate::chatgroups::feedback_group(name) {
        GROUP.set(Some(group));
    }
    // (`DroppedItemWasLocked` and `ItemsDraggedFromBankCanOnlyBeDroppedToBank` are of the inventory's own category, 10003:
    // GUI.dll FUN_100cc855)
    let text = texts().and_then(|t| t.named(ldb::FEEDBACK, name).or_else(|| t.named(10003, name).filter(|_| matches!(name, "DroppedItemWasLocked" | "ItemsDraggedFromBankCanOnlyBeDroppedToBank")))).unwrap_or_else(|| english(name));
    ldb::format(text, args)
}

/// The English texts of the names used here (text.mdb, category 110).
fn english(name: &str) -> &'static str {
    match name {
        "Feedback_FallDamage" => "You took %u points of fall damage.",
        "DroppedItemWasLocked" => "That item is locked.",
        "ItemsDraggedFromBankCanOnlyBeDroppedToBank" => "An item from the bank can only go to your inventory.",
        "Feedback_CantLogOutInAFight" => "You can't log out while in a fight.",
        "FollowingX" => "Now following %s.",
        "Feedback_CantFollow" => "That target can't be followed.",
        "Feedback_AreaChangeNotInitiated" => "The area change did not start; step back or cross again.",
        "Feedback_AttackedByForPointsOfDamage" => "You were attacked with %s for %u points of %s damage.",
        "Feedback_YouWereAttackedByNanobotsFrom" => "You were attacked with nanobots from %s for %u points of %s damage.",
        "Feedback_AttackedByNanobotsForPointsOfDamage" => "You were attacked with nanobots for %u points of %s damage.",
        "Feedback_TookPointsOfFallDamage" => "%s took %u points of fall damage.",
        "Feedback_WasAttackedByForPointsOfDamageFrom" => "%s was attacked with %s from %s for %u points of %s damage.",
        "Feedback_WasAttackedByForPointsOfDamage" => "%s was attacked with %s for %u points of %s damage.",
        "Feedback_WasAttackedByNanobotsFrom" => "%s was attacked with nanobots from %s for %u points of %s damage.",
        "Feedback_WasAttackedByNanobots" => "%s was attacked with nanobots for %u points of %s damage.",
        "Feedback_YouHitOtherWith" => "You hit %s with %s for %u points of %s damage.",
        "Feedback_UnableToPerformThisAction" => "You're unable to perform this action; please check the requirements of the item.",
        "Feedback_IncreaseTheNecessarySkills" => "You can increase the necessary skills from the skill view.",
        "Feedback_UnableToWear" =>"You do not meet what it takes to wear that.",
        "Feedback_IsRequiredToBeAtLeast" => "%s %s has to be %d or more.",
        "Feedback_IsNotLessThan" => "%s %s is not under %d.",
        "Feedback_TargetBreedMustBe" => "The breed has to be %s.",
        "Feedback_TargetSideMustBe" => "The side has to be %s.",
        "Feedback_TargetSexMustBe" => "The sex has to be %s.",
        "Feedback_ThisEffectCanOnlyBeUtilitizedBy" => "Only for the profession %s.",
        "Feedback_TargetSideMustNotBe" => "The side may not be %s.",
        "Feedback_ThisEffectCantBeUtilitizedBy" => "Not for the profession %s.",
        "Feedback_TargetMustNotBeInATeam" => "The target may not be in a team.",
        "Feedback_TargetMustBeInATeam" => "The target has to be in a team.",
        "Feedback_WrongTargetSelected" => "That is the wrong target.",
        "Feedback_YouCanWieldNoWeapons" => "You can wield no weapons now.",
        "Feedback_TargetCantBeInFight" => "The target may not be fighting.",
        "Feedback_TargetMustBeFighting" => "The target has to be fighting.",
        "Feedback_TargetMustBeSitting" => "The target has to be sitting.",
        "Feedback_MustBeInCombatMode" => "You have to be in combat mode.",
        "Feedback_MustNotBeInCombatMode" => "You may not be in combat mode.",
        "Feedback_TargetMustBeAController" => "The target has to be a controller.",
        "Feedback_MustBeBehindTarget" => "You have to be behind the target.",
        "Feedback_MustBeInFrontOfTarget" => "You have to be in front of the target.",
        "Feedback_MustNotBeInShadowlands" => "You may not be in the Shadowlands.",
        "Feedback_NewLevel" => "You are level %d now.",
        "Feedback_DeathByTerminate" => "You were terminated.",
        "Feedback_DeathByReflectDamage" => "You died of damage thrown back at you.",
        "Feedback_DeathByShieldDamage" => "You died of a damage shield.",
        "Feedback_DeathByWeaponDamage" => "You died of a weapon's hit.",
        "Feedback_DeathBySpellDamage" => "You died of a nano program.",
        "Feedback_DeathByFallDamage" => "You died of the fall.",
        "Feedback_DeathByLiquidDamage" => "You died in the liquid.",
        "Feedback_YouHaveReceivedIncreasePoints" => "You have new points to raise your skills with.",
        // (the pet duel's, in this client's own words)
        "PetDuelChallenge" => "%s asks you for a duel of pets (/petduel accept or /petduel reject).",
        "ChallengedX2duel" => "You asked %s for a duel of pets.",
        "ChallengedSomeone" => "You asked for a duel of pets.",
        "XRejectedDuel" => "%s turned the pet duel down.",
        "OpponentRejectedDuel" => "The pet duel was turned down.",
        "XAcceptedDuel" => "%s takes the pet duel.",
        "OpponentAcceptedDuel" => "The pet duel is on.",
        "XinvalidOpponentDuel" => "%s cannot be asked for a pet duel.",
        "TargetNotValidOpponent" => "That target cannot be asked for a pet duel.",
        "XbusyInDuel" => "%s is in a duel already.",
        "TargetBusy" => "That target is in a duel already.",
        "NotChallenged" => "Nobody has asked you for a pet duel.",
        "NeedDuelPet" => "You need a pet that can duel.",
        "OpponentNeedsDuelPet" => "Your opponent needs a pet that can duel.",
        "UwonPetDuel" => "You won the pet duel.",
        "UlostPetDuel" => "You lost the pet duel.",
        "OpponentWithdrew" => "Your opponent left the pet duel.",
        // (the duel's, in this client's own words)
        "Feedback_DuelAccepted" => "The duel is on.",
        "Feedback_DuelRefused" => "The duel was turned down.",
        "Feedback_DuelRetracted" => "The duel challenge was taken back.",
        "Feedback_DuelAutoRefused" => "The duel was turned down: the other player takes none.",
        "Feedback_DuelLost" => "You lost the duel.",
        "Feedback_DuelWon" => "You won the duel.",
        "Feedback_DuelDraw" => "The duel ended in a draw.",
        "Feedback_DuelProposeDraw" => "Your opponent proposes a draw.",
        "Feedback_DuelDrawProposed" => "You proposed a draw.",
        "Feedback_YouHitOtherByNanobots" => "You hit %s with nanobots for %u points of %s damage.",
        "Feedback_HitYouForPointsOfDamage" => "%s hit you for %u points of %s damage.",
        "Feedback_WereHitForPointsOfDamage" | "Feedback_YouWereHitForPointsOfDamage" => "You were hit for %u points of damage.",
        "Feedback_PlayerHitYouForPointsOfDamage" => "Player %s hit you for %u points of %s damage.",
        "Feedback_PlayerHitYou" => "A player hit you for %u points of damage.",
        "Feedback_HitWithSpecial" => "You hit %s for %u points of %s damage.",
        "Feedback_OtherHitOther" => "%s hit %s for %u points of %s damage.",
        "Feedback_SomethingHitOther" => "Something hit %s for %u points of %s damage.",
        "Feedback_MonsterHitWithSpecial" => "%s hit %s for %u points of %s damage.",
        "Feedback_HealedForPoints" => "You were healed for %u points.",
        "TryToAttackWithSpecialButMiss" => "You try to attack %s with %s, but you miss!",
        "Feedback_YouTriedToHitMissed" => "You tried to hit %s, but missed!",
        "OtherTriesToAttackWithSpecialButMisses" => "%s tries to attack you with %s, but misses!",
        "Feedback_OtherTriedToHitMissed" => "%s tried to hit you, but missed!",
        "Feedback_YouAbsorbedDamage" => "You absorbed %u points of %s damage.",
        "Feedback_SomeoneAbsorbedDamage" => "Someone absorbed %u points of %s damage.",
        "Feedback_SomeonesDamageShieldHitYou" => "Someone's damage shield hit you for %u points of damage.",
        "Feedback_YourDamageShieldHitOther" => "Your damage shield hit %s for %u points of damage.",
        "Feedback_OtherDamageShieldHitOther" => "%s's damage shield hit %s for %u points of damage.",
        "Feedback_SomethingHitOtherWithDamageShield" => "Something hit %s for %u points of damage by damage shield.",
        "Feedback_SomeonesReflectShieldHitYou" => "Someone's reflect shield hit you for %u points of damage.",
        "Feedback_YourReflectShieldHitOther" => "Your reflect shield hit %s for %u points of damage.",
        "Feedback_OtherReflectShieldHitOther" => "%s's reflect shield hit %s for %u points of damage.",
        "Feedback_SomethingHitOtherWithReflectShield" => "Something hit %s for %u points of damage by reflect shield.",
        "Feedback_LostXP" => "You lost %u xp.",
        "Feedback_ReceivedXP" => "You received %u xp.",
        "Feedback_GainedAlienXP" => "You gained %d new Alien Experience Points.",
        "Feedback_LostSK" => "You lost %d points of Shadowknowledge.",
        "Feedback_GainedSK" => "You gained %d points of Shadowknowledge.",
        "Feedback_ExecutingNanoProgram" => "Executing Nano Program: %s.",
        "Feedback_Reloading" => "Reloading...",
        "Feedback_ReloadingCompleted" => "Reloading completed",
        "Feedback_CriticalHit" => "Critical hit!",
        "Feedback_GlancingHit" => "Glancing hit.",
        "Feedback_MustSitToLoungeOrSleep" => "You must sit in order to use /lounge or /sleep.",
        // (this client's own words)
        "Feedback_CantDoSocialActionsWhileSwimming" => "You cannot do that while swimming.",
        "Feedback_MineWasSprung" => "The mine was sprung! You failed disarming the mine!",
        "Feedback_ATrapWasSprung" => "A trap was sprung! You failed disarming the trap!.",
        "Feedback_YouSuccededDisarmingMine" => "You succeeded disarming the mine!",
        "Feedback_YouSuccededDisarmingTrap" => "You succeded disarming the trap!.",
        "Feedback_YouHaveBeenDetected" => "You have been detected by %s!",
        "Feedback_PerkAvailable" => "%s can be used again.",
        "Feedback_CongratulationsReachedLevel" => "You have earned the title %s.",
        // (`/team`, Gamecode FUN_1003fe10: this client's words where the game's texts are not at hand)
        "Feedback_YouAreNotMemberOfTeam" => "You are not in a team.",
        "Feedback_AvailableTeamCommands" => "The team's commands:",
        "Feedback_RaidCreated" => "Your team is now a raid.",
        "Feedback_ResurrectionShockFillsYourBody" => "You feel the shock of the resurrection.",
        "Feedback_TeamLoot" => "/team loot",
        "Feedback_TeamLootAll" => "/team loot [all/leader/alpha]",
        "Feedback_OnlyTeamLeaderCanChangeLootOrder" => "Only the team's leader can change the loot order.",
        _ => "",
    }
}

/// The name of a damage type (FUN_10036cf5, from the names FUN_1003268e registers by the armour-class stat they are met by);
/// no type (0) is 0x1b, "unknown" (FUN_10012c3e's default).
pub fn damage_type(stat: u32) -> &'static str {
    match stat {
        90 => "projectile",
        91 => "melee",
        92 => "energy",
        93 => "chemical",
        94 => "radiation",
        95 => "cold",
        96 => "poison",
        97 => "fire",
        0xa8 => "nano",
        0x1da => "fall",
        _ => "unknown",
    }
}

/// The damage type of a weapon's attack (FUN_1009b525: the weapon's stat 436 when it is one of the types, 90..=97 or 0xa8,
/// else projectile).
pub fn weapon_damage_type(stat_436: Option<i64>) -> u32 {
    match stat_436 {
        Some(t @ (90..=97 | 0xa8)) => t as u32,
        _ => 90,
    }
}

/// The colour of a feedback event's floating text (Gamecode FUN_10012c3e, after the line: its amount, `"%d"`, made over the
/// event's character by FUN_10011171 as effect 0x2f5a, `_GfxControlFont_t`, coloured from the table at 0x10157b08 by the
/// index the event's case sets, ARGB with the alpha full), `None` for an event that makes none (0x3b, 0x41 to 0x44 and 0x47
/// clear the amount). By event: 0x1a white; 0x1b pale blue, 0x1c orange (FUN_10012f2d: the index 0x16, or 0x1b for 0x1c);
/// 0x1d, 0x1e, 0x25, 0x27, 0x30, 0x34 red; 0x1f and 0x32 light grey; 0x20, 0x26, 0x28, 0x2c, 0x35, 0x3f olive, 0x21 orange
/// (FUN_10013725: 0x1a, or 0x1b for 0x21); 0x22 and 0x23 light blue; 0x24, 0x3e, 0x45 yellow; 0x40 pale blue. 0x31 and 0x33
/// reach FUN_10013725's choice without its flag being set for them (it reads a byte of an argument): taken as 0x20 and 0x21.
pub fn text_colour(event: u32) -> Option<u32> {
    const TABLE: [u32; 9] = [0xffffff, 0x9ad5d9, 0xff0000, 0xff0000, 0xd9d9d2, 0x999926, 0xff7718, 0x8cb6ff, 0xffff00];
    let index = match event {
        0x1a => 0x15,
        0x1b | 0x40 => 0x16,
        0x1d | 0x25 | 0x27 | 0x30 | 0x34 => 0x17,
        0x1e => 0x18,
        0x1f | 0x32 => 0x19,
        0x20 | 0x26 | 0x28 | 0x2c | 0x31 | 0x35 | 0x3f => 0x1a,
        0x1c | 0x21 | 0x33 => 0x1b,
        0x22 | 0x23 => 0x1c,
        0x24 | 0x3e | 0x45 => 0x1d,
        _ => return None,
    };
    Some(0xff00_0000 | TABLE[index - 0x15])
}

/// The event of a weapon hit's line ([`attack`]): 0x1e a player hit the client, 0x1d anything else did (or it hit itself),
/// 0x1f the client hit something, 0x20 others, 0x21 others where one is the client's pet.
pub fn attack_event(victim: Who, attacker: Who, pet: bool) -> u32 {
    match (victim, attacker) {
        (Who::You, Who::Named(_, true)) => 0x1e,
        (Who::You, _) => 0x1d,
        (_, Who::You) => 0x1f,
        _ if pet => 0x21,
        _ => 0x20,
    }
}

/// The event of a special attack's line ([`special`]): 0x32 the client's own, 0x30 one at the client, 0x31 others', 0x33
/// others' where one is the client's pet.
pub fn special_event(victim: Who, attacker: Who, pet: bool) -> u32 {
    match (victim, attacker) {
        (_, Who::You) => 0x32,
        (Who::You, _) => 0x30,
        _ if pet => 0x33,
        _ => 0x31,
    }
}

/// The event of a health change's line ([`health`]): healing 0x22; damage to the client 0x1a, by the client 0x40, to the
/// client's pet 0x1c, between others 0x1b.
pub fn health_event(victim: Who, source: Who, amount: i64, pet: bool) -> u32 {
    match (victim, source) {
        _ if amount > 0 => 0x22,
        (Who::You, _) => 0x1a,
        _ if pet => 0x1c,
        (_, Who::You) => 0x40,
        _ => 0x1b,
    }
}

/// The event of a damage or reflect shield's line ([`shield`]): 0x25 / 0x27 the client hurt, 0x26 / 0x28 another.
pub fn shield_event(victim: Who, reflect: bool) -> u32 {
    match (victim, reflect) {
        (Who::You, false) => 0x25,
        (_, false) => 0x26,
        (Who::You, true) => 0x27,
        (_, true) => 0x28,
    }
}

/// The event of a change of one's own stat's line ([`own_stat`]): health 0x1a / 0x22, experience 0x24, alien experience 0x45,
/// shadowknowledge 0x3e.
pub fn own_stat_event(stat: u32, change: i64) -> Option<u32> {
    match stat {
        27 if change < 0 => Some(0x1a),
        27 => Some(0x22),
        52 => Some(0x24),
        40 => Some(0x45),
        573 => Some(0x3e),
        _ => None,
    }
}

/// Who is in a line: the client's own character, another one by name (and whether a player), or one the client doesn't know.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Who<'a> {
    You,
    Named(&'a str, bool),
    Unknown,
}

impl<'a> Who<'a> {
    fn name(self) -> Option<&'a str> {
        match self {
            Who::Named(n, _) => Some(n),
            _ => None,
        }
    }
}

/// A weapon hit (`AttackInfo`, FUN_1009f257 → FUN_1006ae3c → FUN_1009b6b7): the victim, the attacker, the amount, the damage type
/// and the hit type (4 critical, 2 glancing: FUN_10012c3e adds those lines after the hit's).
pub fn attack(victim: Who, attacker: Who, amount: i64, kind: u32, hit: i64) -> Option<String> {
    if amount == 0 {
        return None;
    }
    let (n, kind) = (Arg::Int(amount.abs()), Arg::Text(damage_type(kind)));
    let text = match (victim, attacker) {
        // (an attacker the client doesn't know: FUN_1009f257 says only that the client was hit, FUN_100698ec)
        (Who::You, Who::Unknown) => line("Feedback_YouWereHitForPointsOfDamage", &[n]),
        (_, Who::Unknown) | (Who::Unknown, _) => return None,
        // (0x1e: a player hit the client; 0x1d: anything else did, "You were hit" when it hit itself)
        (Who::You, Who::Named(name, true)) => line("Feedback_PlayerHitYouForPointsOfDamage", &[Arg::Text(name), n, kind]),
        (Who::You, Who::Named(name, false)) => line("Feedback_HitYouForPointsOfDamage", &[Arg::Text(name), n, kind]),
        (Who::You, Who::You) => line("Feedback_WereHitForPointsOfDamage", &[n]),
        // (0x1f: the client hit something)
        (Who::Named(name, _), Who::You) => line("Feedback_HitWithSpecial", &[Arg::Text(name), n, kind]),
        // (0x20/0x21: others)
        (Who::Named(victim, _), Who::Named(attacker, _)) => line("Feedback_OtherHitOther", &[Arg::Text(attacker), Arg::Text(victim), n, kind]),
    };
    // (the critical or glancing line is joined on after a space)
    Some(match hit {
        4 => format!("{text} {}", line("Feedback_CriticalHit", &[])),
        2 => format!("{text} {}", line("Feedback_GlancingHit", &[])),
        _ => text,
    })
}

/// A pet duel message of the server's (Gamecode FUN_1005ca5b, the texts of category 110 by name): the action, its
/// first parameter and the other character's name when the client knows it. A challenge (0xef) names the challenger;
/// an answer (0xf0) says by its parameter: turned down 0, taken 1, not someone to ask 2, in a duel already 3 (each
/// with the other's name or without), nobody asked 4, no pet that can duel 5, the opponent has none 6; a result (0xf3):
/// won 0, lost 1, the opponent left 2; one's own challenge on its way (0xf8).
pub fn pet_duel(action: u32, first: u32, other: Option<&str>) -> Option<String> {
    let name = match (action, first) {
        (0xef, _) => ("PetDuelChallenge", ""),
        (0xf0, 0) => ("XRejectedDuel", "OpponentRejectedDuel"),
        (0xf0, 1) => ("XAcceptedDuel", "OpponentAcceptedDuel"),
        (0xf0, 2) => ("XinvalidOpponentDuel", "TargetNotValidOpponent"),
        (0xf0, 3) => ("XbusyInDuel", "TargetBusy"),
        (0xf0, 4) => ("", "NotChallenged"),
        (0xf0, 5) => ("", "NeedDuelPet"),
        (0xf0, 6) => ("", "OpponentNeedsDuelPet"),
        (0xf3, 0) => ("", "UwonPetDuel"),
        (0xf3, 1) => ("", "UlostPetDuel"),
        (0xf3, 2) => ("", "OpponentWithdrew"),
        (0xf8, _) => ("ChallengedX2duel", "ChallengedSomeone"),
        _ => return None,
    };
    match other.filter(|_| !name.0.is_empty()) {
        Some(other) => Some(line(name.0, &[Arg::Text(other)])),
        // (the challenge is told with the challenger's name whoever it is)
        None if name.1.is_empty() => Some(line(name.0, &[Arg::Text("Someone")])),
        None => Some(line(name.1, &[])),
    }
}

/// A special attack's hit (`SpecialAttackInfo`, Gamecode FUN_1006af0e: feedback 0x32 for the client's own, 0x30 for one
/// at the client, 0x31 and 0x33 for others'): a weapon hit's lines with the special's skill named where the damage type
/// is (the stat's name, text category 2003: a burst's damage is "Burst" damage). For others' the original has a text of
/// its own with four things fed, taken here to be the attacker, the victim, the amount and the skill.
pub fn special(victim: Who, attacker: Who, amount: i64, skill: &str) -> Option<String> {
    if amount == 0 {
        return None;
    }
    let (n, skill) = (Arg::Int(amount.abs()), Arg::Text(skill));
    Some(match (victim, attacker) {
        (Who::Named(name, _), Who::You) => line("Feedback_HitWithSpecial", &[Arg::Text(name), n, skill]),
        (Who::You, Who::Named(name, _)) => line("Feedback_HitYouForPointsOfDamage", &[Arg::Text(name), n, skill]),
        (Who::Named(victim, _), Who::Named(attacker, _)) => line("Feedback_MonsterHitWithSpecial", &[Arg::Text(attacker), Arg::Text(victim), n, skill]),
        (Who::Named(victim, _), Who::Unknown) => line("Feedback_SomethingHitOther", &[Arg::Text(victim), n, skill]),
        _ => return None,
    })
}

/// A miss (`MissedAttackInfo`, FUN_100a1077 → FUN_1006b399, feedback 0x3b): only the client's own misses and the misses at it
/// have a line; a skill named (the message's stat) says what the attack was made with.
pub fn miss(defender: Who, attacker: Who, skill: Option<&str>) -> Option<String> {
    match (attacker, defender) {
        (Who::You, defender) => {
            let name = defender.name()?;
            Some(match skill {
                Some(s) => line("TryToAttackWithSpecialButMiss", &[Arg::Text(name), Arg::Text(s)]),
                None => line("Feedback_YouTriedToHitMissed", &[Arg::Text(name)]),
            })
        }
        (attacker, Who::You) => {
            let name = attacker.name()?;
            Some(match skill {
                Some(s) => line("OtherTriesToAttackWithSpecialButMisses", &[Arg::Text(name), Arg::Text(s)]),
                None => line("Feedback_OtherTriedToHitMissed", &[Arg::Text(name)]),
            })
        }
        _ => None,
    }
}

/// A health change (`HealthDamage`, FUN_100a0611: the one hurt is the message's own identity, the source its `Target`): damage
/// to the client (0x1a), by the client (0x40) or between others (0x1b); healing of the client only (0x22). `nano` is the name
/// of the item the message names (its last field, an item template), if any.
pub fn health(victim: Who, source: Who, amount: i64, stat: u32, nano: Option<&str>) -> Option<String> {
    if amount == 0 {
        return None;
    }
    let n = Arg::Int(amount.abs());
    let kind = Arg::Text(damage_type(if stat == 0 { 0x1b } else { stat }));
    // (without a nano, a source that is the one hurt counts as none)
    let from = if source == victim && nano.is_none() { None } else { source.name() };
    if amount > 0 {
        return (victim == Who::You).then(|| line("Feedback_HealedForPoints", &[n]));
    }
    Some(match victim {
        Who::You => match (stat, nano, from) {
            (0x1da, _, _) => line("Feedback_FallDamage", &[n]),
            (_, Some(nano), _) => line("Feedback_AttackedByForPointsOfDamage", &[Arg::Text(nano), n, kind]),
            (_, None, Some(from)) => line("Feedback_YouWereAttackedByNanobotsFrom", &[Arg::Text(from), n, kind]),
            (_, None, None) => line("Feedback_AttackedByNanobotsForPointsOfDamage", &[n, kind]),
        },
        Who::Named(victim, _) if source == Who::You => match nano {
            Some(nano) => line("Feedback_YouHitOtherWith", &[Arg::Text(victim), Arg::Text(nano), n, kind]),
            None => line("Feedback_YouHitOtherByNanobots", &[Arg::Text(victim), n, kind]),
        },
        Who::Named(victim, _) => match (stat, nano, from) {
            (0x1da, _, _) => line("Feedback_TookPointsOfFallDamage", &[Arg::Text(victim), n]),
            (_, Some(nano), Some(from)) => line("Feedback_WasAttackedByForPointsOfDamageFrom", &[Arg::Text(victim), Arg::Text(nano), Arg::Text(from), n, kind]),
            (_, Some(nano), None) => line("Feedback_WasAttackedByForPointsOfDamage", &[Arg::Text(victim), Arg::Text(nano), n, kind]),
            (_, None, Some(from)) => line("Feedback_WasAttackedByNanobotsFrom", &[Arg::Text(victim), Arg::Text(from), n, kind]),
            (_, None, None) => line("Feedback_WasAttackedByNanobots", &[Arg::Text(victim), n, kind]),
        },
        Who::Unknown => return None,
    })
}

/// Damage soaked up (`Absorb`, FUN_1009ef78: the one absorbing is the message's identity): 0x34 for the client, 0x35 for the
/// others, who are never named (the handler passes no source, so FUN_10012c3e takes its "Someone" branch).
pub fn absorb(who: Who, amount: i64, kind: u32) -> Option<String> {
    if amount == 0 {
        return None;
    }
    let (n, kind) = (Arg::Int(amount), Arg::Text(damage_type(if kind == 0 { 0x1b } else { kind })));
    match who {
        Who::You => Some(line("Feedback_YouAbsorbedDamage", &[n, kind])),
        Who::Named(..) => Some(line("Feedback_SomeoneAbsorbedDamage", &[n, kind])),
        Who::Unknown => None,
    }
}

/// A damage shield (`ShieldAttack`, FUN_100a134d: 0x25/0x26) or reflect shield (`ReflectAttack`, FUN_100a11c2: 0x27/0x28)
/// striking: the one hurt is the message's identity, the shield's owner its `Target`. When the client is the one hurt the
/// handler drops the owner, so the line is always "Someone's".
pub fn shield(victim: Who, owner: Who, amount: i64, reflect: bool) -> Option<String> {
    if amount == 0 {
        return None;
    }
    let n = Arg::Int(amount);
    let pick = |damage: &'static str, reflected: &'static str| if reflect { reflected } else { damage };
    Some(match (victim, owner) {
        (Who::You, _) => line(pick("Feedback_SomeonesDamageShieldHitYou", "Feedback_SomeonesReflectShieldHitYou"), &[n]),
        (Who::Named(victim, _), Who::You) => line(pick("Feedback_YourDamageShieldHitOther", "Feedback_YourReflectShieldHitOther"), &[Arg::Text(victim), n]),
        (Who::Named(victim, _), Who::Named(owner, _)) => line(pick("Feedback_OtherDamageShieldHitOther", "Feedback_OtherReflectShieldHitOther"), &[Arg::Text(owner), Arg::Text(victim), n]),
        (Who::Named(victim, _), Who::Unknown) => line(pick("Feedback_SomethingHitOtherWithDamageShield", "Feedback_SomethingHitOtherWithReflectShield"), &[Arg::Text(victim), n]),
        (Who::Unknown, _) => return None,
    })
}

/// A change of one of the client's own stats (the `Stat` message, FUN_100a2006, by the change from the value held): its health
/// (27: 0x1a / 0x22, no source and no type), experience (52: 0x24), alien experience (40, gains only: 0x45) and
/// shadowknowledge (573: 0x3e).
pub fn own_stat(stat: u32, change: i64) -> Option<String> {
    if change == 0 {
        return None;
    }
    let n = Arg::Int(change.abs());
    Some(match stat {
        27 if change < 0 => line("Feedback_AttackedByNanobotsForPointsOfDamage", &[n, Arg::Text(damage_type(0x1b))]),
        27 => line("Feedback_HealedForPoints", &[n]),
        52 if change < 0 => line("Feedback_LostXP", &[n]),
        52 => line("Feedback_ReceivedXP", &[n]),
        40 if change > 0 => line("Feedback_GainedAlienXP", &[n]),
        573 if change < 0 => line("Feedback_LostSK", &[n]),
        573 => line("Feedback_GainedSK", &[n]),
        _ => return None,
    })
}

/// A text of the interface's category (200, GUI.dll's `LDBface::GetText(200, name)`), filled in order.
pub fn gui(name: &str, args: &[Arg]) -> String {
    let fallback = match name {
        "LogoutStartedXseconds" => "Timed logout started. This will take %d seconds.",
        "TimedLogoutAborted" => "Timed logout aborted.",
        _ => name,
    };
    ldb::format(texts().and_then(|t| t.named(200, name)).unwrap_or(fallback), args)
}

/// A feedback text with nothing to fill (FUN_10059047: a name hashed and told as it is).
pub fn plain(name: &str) -> String {
    line(name, &[])
}

/// What the client's own character died of, as a hit's or a health message's death reason names it (Gamecode
/// FUN_1005b3d8: 1 terminated, 2 reflected damage, 3 a damage shield, 4 a weapon, 5 a nano program, 6 a fall, 7 a
/// liquid): the game's text of that name; no line for any other number.
pub fn death(reason: i64) -> Option<String> {
    let name = match reason {
        1 => "Feedback_DeathByTerminate",
        2 => "Feedback_DeathByReflectDamage",
        3 => "Feedback_DeathByShieldDamage",
        4 => "Feedback_DeathByWeaponDamage",
        5 => "Feedback_DeathBySpellDamage",
        6 => "Feedback_DeathByFallDamage",
        7 => "Feedback_DeathByLiquidDamage",
        _ => return None,
    };
    Some(plain(name))
}

/// A skill is ready again (the server's `CharacterAction` 0xa4, Gamecode FUN_1005d61f's case 0x38): the skill's full
/// name, text category 2002, fed to `Feedback_SkillAvailable`.
pub fn skill_available(stat: u32) -> String {
    let name = texts().and_then(|t| t.get(2002, stat as i32)).map(str::to_string).unwrap_or_else(|| crate::skills::stat_name(stat));
    line("Feedback_SkillAvailable", &[Arg::Text(&name)])
}

/// The wait line for a locked skill or perk (Gamecode FUN_10064847: text category 1000's `UnableToPerformActionSkill`
/// fed the name, then the hours, minutes and seconds left). A skill's name is text category 2003's.
pub fn unable_to_perform(name: &str, seconds: f32) -> String {
    let left = seconds.max(0.0).ceil() as i64;
    let text = texts().and_then(|t| t.named(1000, "UnableToPerformActionSkill")).unwrap_or("%s: not ready for another %d h %d min %d s.");
    ldb::format(text, &[Arg::Text(name), Arg::Int(left / 3600), Arg::Int(left / 60 % 60), Arg::Int(left % 60)])
}

/// The wait line for a locked perk action (FUN_10064847 with a perk and no skill: `UnableToPerformActionPerk`, fed the
/// perk's name and the hours, minutes and seconds).
pub fn unable_to_perform_perk(name: &str, seconds: f32) -> String {
    let left = seconds.max(0.0).ceil() as i64;
    let text = texts().and_then(|t| t.named(1000, "UnableToPerformActionPerk")).unwrap_or("%s: not ready for another %d h %d min %d s.");
    ldb::format(text, &[Arg::Text(name), Arg::Int(left / 3600), Arg::Int(left / 60 % 60), Arg::Int(left % 60)])
}

/// The wait line that names nothing (FUN_10064847 with neither a skill nor a perk: `UnableToPerformAction`, fed the
/// hours, minutes and seconds): the daily rewards' claims held back by their lock.
pub fn unable_to_perform_plain(seconds: f32) -> String {
    let left = seconds.max(0.0).ceil() as i64;
    let text = texts().and_then(|t| t.named(1000, "UnableToPerformAction")).unwrap_or("Not ready for another %d h %d min %d s.");
    ldb::format(text, &[Arg::Int(left / 3600), Arg::Int(left / 60 % 60), Arg::Int(left % 60)])
}

/// A perk action is ready again (the server's `CharacterAction` 0xce, Gamecode FUN_1005d61f's case 88: the perk's
/// name fed to `Feedback_PerkAvailable`).
pub fn perk_available(name: &str) -> String {
    line("Feedback_PerkAvailable", &[Arg::Text(name)])
}

/// A new title at a level-up (Gamecode FUN_10075f55: `Feedback_CongratulationsReachedLevel` fed the title's name).
pub fn reached_title(title: &str) -> String {
    line("Feedback_CongratulationsReachedLevel", &[Arg::Text(title)])
}

/// A skill's short name (text category 2003), as the wait line names it.
pub fn skill_name(stat: u32) -> String {
    texts().and_then(|t| t.get(2003, stat as i32)).map(str::to_string).unwrap_or_else(|| crate::skills::stat_name(stat))
}

/// What the criteria evaluator says of a comparison that failed (Gamecode FUN_100065d8 with its feedback flag,
/// `requirements::Told`): the feedback text fed the words and numbers the original feeds, each a text of its own
/// category (whose: 2007; a stat's name: 2002; a breed and a sex: 1005; a side: 2005; a profession: 2004).
pub fn requirement(told: &crate::requirements::Told) -> String {
    use crate::requirements::Told;
    let text = |category: i32, key: i64| texts().and_then(|t| t.get(category, key as i32)).map(str::to_string);
    let whose = |target: bool| {
        let name = if target { "Target" } else { "Your" };
        texts().and_then(|t| t.named(2007, name)).unwrap_or(name).to_string()
    };
    let stat_name = |stat: u32| text(2002, stat as i64).unwrap_or_else(|| crate::skills::stat_name(stat));
    let one = |name: &str, word: Option<String>, number: i64| line(name, &[Arg::Text(&word.unwrap_or_else(|| number.to_string()))]);
    match *told {
        Told::AtLeast { target, stat, value } => line("Feedback_IsRequiredToBeAtLeast", &[Arg::Text(&whose(target)), Arg::Text(&stat_name(stat)), Arg::Int(value)]),
        Told::NotBelow { target, stat, value } => line("Feedback_IsNotLessThan", &[Arg::Text(&whose(target)), Arg::Text(&stat_name(stat)), Arg::Int(value)]),
        Told::Breed(v) => one("Feedback_TargetBreedMustBe", text(1005, v + 600), v),
        Told::Side(v) => one("Feedback_TargetSideMustBe", text(2005, v), v),
        Told::Sex(v) => one("Feedback_TargetSexMustBe", text(1005, v + 100), v),
        Told::Profession(v) => one("Feedback_ThisEffectCanOnlyBeUtilitizedBy", text(2004, v), v),
        Told::NoFlying => texts().and_then(|t| t.named(100, "FlyingMustMeAllowedOnThePlayfield")).unwrap_or("Flying is not allowed here.").to_string(),
        Told::SideNot(v) => one("Feedback_TargetSideMustNotBe", text(2005, v), v),
        Told::ProfessionNot(v) => one("Feedback_ThisEffectCantBeUtilitizedBy", text(2004, v), v),
        Told::Plain(name) => line(name, &[]),
        Told::LandControl(name) => texts().and_then(|t| t.named(0x1fb, name)).unwrap_or(name).to_string(),
    }
}

/// A feedback line with one number (`%d`), as FUN_10012c3e feeds it.
pub fn with_number(name: &str, n: i64) -> String {
    line(name, &[Arg::Int(n)])
}

/// A creature saw the sneaking character (the server's `CharacterAction` 0x9b, case 51 0x1005e361: the creature's name fed).
pub fn detected(who: &str) -> String {
    line("Feedback_YouHaveBeenDetected", &[Arg::Text(who)])
}

/// The client starting a nano program (N3Msg_CastNanoSpell, 0x1001b5d4: feedback 0x47 with the nano's name).
pub fn executing(nano: &str) -> String {
    line("Feedback_ExecutingNanoProgram", &[Arg::Text(nano)])
}

/// `/follow` started (Gamecode FUN_1003fe10's `follow`: `FollowingX` fed the target's name).
pub fn following(name: &str) -> String {
    line("FollowingX", &[Arg::Text(name)])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// CMB-038: each fight event's floating text colour, from FUN_10012c3e's cases and the table at 0x10157b08; the events
    /// that clear their amount have none.
    #[test]
    fn fight_texts_take_their_events_colour() {
        let rat = Who::Named("Rollerrat", false);
        assert_eq!(text_colour(attack_event(rat, Who::You, false)), Some(0xffd9d9d2), "the client's hit: light grey");
        assert_eq!(text_colour(attack_event(Who::You, rat, false)), Some(0xffff0000), "hit by a creature: red");
        assert_eq!(attack_event(Who::You, Who::Named("Bob", true), false), 0x1e);
        assert_eq!(text_colour(attack_event(rat, Who::Named("Bob", true), false)), Some(0xff999926), "others: olive");
        assert_eq!(text_colour(attack_event(rat, Who::Named("Bob", true), true)), Some(0xffff7718), "one's pet in it: orange");
        assert_eq!(text_colour(health_event(Who::You, Who::Unknown, -5, false)), Some(0xffffffff), "nano damage to the client: white");
        assert_eq!(text_colour(health_event(rat, Who::You, -5, false)), Some(0xff9ad5d9), "the client's nano damage: pale blue");
        assert_eq!(text_colour(health_event(Who::You, Who::You, 116, false)), Some(0xff8cb6ff), "healing: light blue");
        assert_eq!(own_stat_event(52, 10).and_then(text_colour), Some(0xffffff00), "experience: yellow");
        assert_eq!((special_event(rat, Who::You, false), special_event(Who::You, rat, false)), (0x32, 0x30));
        assert_eq!((shield_event(Who::You, false), shield_event(rat, true)), (0x25, 0x28));
        assert!([0x3b, 0x41, 0x42, 0x43, 0x44, 0x47, 0x29].iter().all(|&e| text_colour(e).is_none()));
    }

    #[test]
    fn attack_lines() {
        let rat = Who::Named("Rollerrat", false);
        assert_eq!(attack(rat, Who::You, -49, 92, 3).unwrap(), "You hit Rollerrat for 49 points of energy damage.");
        assert_eq!(attack(Who::You, rat, 8, 91, 4).unwrap(), "Rollerrat hit you for 8 points of melee damage. Critical hit!");
        assert_eq!(attack(Who::You, Who::Named("Bob", true), 8, 90, 2).unwrap(), "Player Bob hit you for 8 points of projectile damage. Glancing hit.");
        assert_eq!(attack(rat, Who::Named("Bob", true), 8, 90, 3).unwrap(), "Bob hit Rollerrat for 8 points of projectile damage.");
        assert_eq!(attack(Who::You, Who::Unknown, 8, 90, 3).unwrap(), "You were hit for 8 points of damage.");
        // (CHT-016: a hit between others that one's pet is in goes to "Your pet hit by other", damage to it by nano to
        // "Your pet hit by nano"; the client's own lines keep their groups)
        let _ = take_group();
        attack(Who::Named("Pet", false), rat, 8, 90, 3).unwrap();
        of_pet();
        assert_eq!(take_group(), Some(0x4200_0009));
        health(Who::Named("Pet", false), rat, -8, 90, None).unwrap();
        of_pet();
        assert_eq!(take_group(), Some(0x4200_0003));
        attack(Who::You, rat, 8, 90, 3).unwrap();
        of_pet();
        assert_eq!(take_group(), Some(0x4200_0006));
        assert_eq!(attack(rat, Who::Unknown, 8, 90, 3), None);
        assert_eq!(attack(rat, Who::You, 0, 90, 3), None);
        assert_eq!(weapon_damage_type(Some(95)), 95);
        assert_eq!(weapon_damage_type(Some(0)), 90);
    }

    #[test]
    fn miss_lines() {
        let rat = Who::Named("Rollerrat", false);
        assert_eq!(miss(rat, Who::You, None).unwrap(), "You tried to hit Rollerrat, but missed!");
        assert_eq!(miss(Who::You, rat, None).unwrap(), "Rollerrat tried to hit you, but missed!");
        assert_eq!(miss(Who::You, rat, Some("Aimed Shot")).unwrap(), "Rollerrat tries to attack you with Aimed Shot, but misses!");
        assert_eq!(miss(rat, Who::Named("Bob", true), None), None);
    }

    #[test]
    fn shield_absorb_and_stat_lines() {
        let rat = Who::Named("Rollerrat", false);
        // (captured: the client's damage shield struck 0x7b017c24 for 173; the client absorbed 1581 cold)
        assert_eq!(shield(rat, Who::You, 173, false).unwrap(), "Your damage shield hit Rollerrat for 173 points of damage.");
        assert_eq!(shield(Who::You, rat, 9, true).unwrap(), "Someone's reflect shield hit you for 9 points of damage.");
        assert_eq!(shield(rat, Who::Named("Bob", true), 9, false).unwrap(), "Bob's damage shield hit Rollerrat for 9 points of damage.");
        assert_eq!(shield(Who::You, rat, 0, true), None);
        assert_eq!(absorb(Who::You, 1581, 95).unwrap(), "You absorbed 1581 points of cold damage.");
        assert_eq!(absorb(rat, 10, 91).unwrap(), "Someone absorbed 10 points of melee damage.");
        assert_eq!(own_stat(52, 1200).unwrap(), "You received 1200 xp.");
        assert_eq!(own_stat(52, -5).unwrap(), "You lost 5 xp.");
        assert_eq!(own_stat(40, -5), None);
        assert_eq!(own_stat(573, 3).unwrap(), "You gained 3 points of Shadowknowledge.");
        assert_eq!(own_stat(27, 40).unwrap(), "You were healed for 40 points.");
        assert_eq!(own_stat(1, 40), None);
        assert_eq!(executing("Heal Me"), "Executing Nano Program: Heal Me.");
    }

    #[test]
    fn health_lines() {
        let rat = Who::Named("Rollerrat", false);
        // (captured: the client's nuke on a monster, cold against the client, its own heal)
        assert_eq!(health(rat, Who::You, -2833, 91, None).unwrap(), "You hit Rollerrat with nanobots for 2833 points of melee damage.");
        assert_eq!(health(Who::You, rat, -1581, 95, None).unwrap(), "You were attacked with nanobots from Rollerrat for 1581 points of cold damage.");
        assert_eq!(health(Who::You, Who::You, 116, 0, None).unwrap(), "You were healed for 116 points.");
        assert_eq!(health(rat, rat, 49, 0, None), None);
        assert_eq!(health(rat, rat, -49, 92, None).unwrap(), "Rollerrat was attacked with nanobots for 49 points of energy damage.");
        assert_eq!(health(Who::You, Who::Unknown, -7, 0, None).unwrap(), "You were attacked with nanobots for 7 points of unknown damage.");
        assert_eq!(health(rat, Who::Named("Bob", true), -7, 97, Some("Fireball")).unwrap(), "Rollerrat was attacked with Fireball from Bob for 7 points of fire damage.");
        assert_eq!(health(Who::You, rat, -7, 0x1da, None).unwrap(), "You took 7 points of fall damage.");
    }
}
