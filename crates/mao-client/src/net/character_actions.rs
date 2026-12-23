//! `CharacterAction` (`5e477770`), the message of many small actions, and the jingles.
//!
//! `World::add` hands every message to `add_character_actions`; each method here takes the one it is for and leaves the rest.

use super::*;

impl World {
    pub(super) fn add_character_actions(&mut self, m: &Message) {
        self.died_of_a_reason(m);
        self.character_died(m);
        self.jingles(m);
        self.program_put_on(m);
        self.pet_duel(m);
        self.duel(m);
        self.casts_seats_and_moves(m);
        self.locks_and_logout(m);
        self.team_changes(m);
    }

    /// `CharacterAction` 0x99 for a character: it died of the reason in the second parameter (FUN_1005d61f's case
    /// at 0x1005dda8: `FUN_1005b3d8(Parameter2)` and nothing else). No capture of the original has one; this
    /// client's logs do, a minute after a death the client had not answered (reason 4), just before the server
    /// moved the character: it is what the server sends when it lets a dead character go by its own time.
    fn died_of_a_reason(&mut self, m: &Message) {
        if m.kind == 0x5e477770 && m.data.len() >= 25 && u32::from_be_bytes(m.data[1..5].try_into().unwrap()) == 0x99 {
            self.died_of(m.identity.1, u32::from_be_bytes(m.data[21..25].try_into().unwrap()) as i64);
        }
    }

    /// A character dies (`CharacterAction` 99 from it, the death's action in `Parameter2`: `CharDie_t`, FUN_1007b803, has the
    /// controller play it, its +0x14, FUN_1003cc42) and goes (`Despawn`).
    fn character_died(&mut self, m: &Message) {
        if m.kind == 0x5e477770 && m.data.len() >= 25 && u32::from_be_bytes(m.data[1..5].try_into().unwrap()) == 99 {
            let action = u32::from_be_bytes(m.data[21..25].try_into().unwrap());
            self.dead.insert(m.identity.1, (action, Instant::now()));
            // (dead: no health left, whatever the last hit said)
            if let Some(h) = self.health.get_mut(&m.identity.1) {
                h.0 = 0;
            }
            self.last_hp.insert(m.identity.1, 0);
            // (the client's own character is never a corpse's body: it comes back to life somewhere else and its corpse
            // stays behind. Until 2026-11-17 it was one, and when the server took the corpse away, as it does once the
            // character is set down far from it, the character went out of the world with it: no health, nothing to use
            // a heal on, no logging off, until the next login. The user's Maowild.)
            if let Some(e) = self.entities.get(&m.identity.1).filter(|_| m.identity.1 != self.own) {
                self.bodies.retain(|_, b| b.1.elapsed() < Duration::from_secs(120));
                self.bodies.insert(m.identity.1, (e.0, Instant::now()));
            }
            // (the dead walk no further along the path they were on)
            if m.identity.1 != self.own {
                self.paths.remove(&m.identity.1);
            }
            self.fighting.remove(&m.identity.1);
            if m.identity.1 == self.own {
                // (dead until the server says there is health again or puts the character somewhere: its health is
                // nothing, as FUN_1005b3d8 sets it, whatever the last message of it said)
                // (the white begins when the death has played out: `OwnDeath`)
                self.own_dead = true;
                self.dead_health = 0;
                if self.stats.insert(27, 0) != Some(0) {
                    self.stats_changed = true;
                }
            }
            self.died.push(m.identity.1);
        }
    }

    /// The jingles: a new level (`NewLevel`, FUN_10075f55: `SM_Sandy_Game_Level_Complete`), a new shadow level
    /// (`ShadowLevel`, FUN_10077ae7: `..._Neutral`, `..._Clan` or `..._Omni` by the side, stat 33) and a mission done
    /// (`CharacterAction` 59, FUN_1005d61f's case 0xf: `SM_Sandy_Gui_Mission_Complete_Neutral`, `_Clan`, `_Omni` by the
    /// side, else `SM_Sandy_Gui_Mission_Complete`), each the client's own character's, at no place.
    fn jingles(&mut self, m: &Message) {
        if m.identity.1 == self.own {
            let side = self.stats.get(&33).copied().unwrap_or(0);
            let jingle = match m.kind {
                0x7f405a16 => Some("SM_Sandy_Game_Level_Complete"),
                0x3c1e4e03 => match side {
                    0 => Some("SM_Sandy_Game_Level_Complete_Neutral"),
                    1 => Some("SM_Sandy_Game_Level_Complete_Clan"),
                    2 => Some("SM_Sandy_Game_Level_Complete_Omni"),
                    _ => None,
                },
                0x5e477770 if m.data.len() >= 5 && u32::from_be_bytes(m.data[1..5].try_into().unwrap()) == 59 => Some(match side {
                    0 => "SM_Sandy_Gui_Mission_Complete_Neutral",
                    1 => "SM_Sandy_Gui_Mission_Complete_Clan",
                    2 => "SM_Sandy_Gui_Mission_Complete_Omni",
                    _ => "SM_Sandy_Gui_Mission_Complete",
                }),
                _ => None,
            };
            if let Some(name) = jingle {
                let id = mao_formats::sound::sound_id(name);
                crate::audio::with(|m| m.play_game_sound(id, [0.0; 3], 0.0, 1.0, 0, 0.0, 100, 1, 0, [0.0; 3]));
            }
        }
    }

    /// A program starts on a character: `CharacterAction` 0x62 (`program_started`).
    ///
    /// (and its start: `CharacterAction` 0x62 for the character, `program_started`)
    fn program_put_on(&mut self, m: &Message) {
        if m.kind == 0x5e477770 && m.data.len() >= 25 {
            let word = |at: usize| u32::from_be_bytes(m.data[at..at + 4].try_into().unwrap());
            if word(1) == 0x62 && word(9) == 0xcf1b {
                self.program_started(m.identity.1, word(13), word(17), word(21));
            }
        }
    }

    /// The pet duel's (FUN_1005ca5b, from the same place as the duel's): texts only, no box.
    fn pet_duel(&mut self, m: &Message) {
        if m.kind == 0x5e477770 && m.identity.1 == self.own && m.data.len() >= 21 {
            let word = |at: usize| u32::from_be_bytes(m.data[at..at + 4].try_into().unwrap());
            if matches!(word(1), mao_net::n3::PET_DUEL_CHALLENGE | mao_net::n3::PET_DUEL_ANSWER | mao_net::n3::PET_DUEL_RESULT | mao_net::n3::PET_DUEL_CHALLENGED) {
                if std::env::var_os("MAO_COMBAT_LOG").is_some() {
                    eprintln!("combat: pet duel message {:#x}, other {:x}, first {}: {}", word(1), word(13), word(17), m.data.iter().map(|b| format!("{b:02x}")).collect::<String>());
                }
                let other = self.names.get(&word(13)).map(|n| n.0.clone()).or_else(|| self.infos.get(&word(13)).map(|i| i.name.clone()));
                if let Some(line) = crate::feedback::pet_duel(word(1), word(17), other.as_deref()) {
                    self.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, line));
                }
            }
        }
    }

    /// The duel's action as the server sends it to each of the two (Gamecode FUN_1005bd68, and seen live between two
    /// of this client, 2026-11-10): the other character as the target, then what and a flag. A challenge (0) comes
    /// with flag 0 to the one challenged and 1 to the challenger (the two boxes, in `ui.rs`); the rest are told with
    /// a feedback text each: accepted (1), refused (2: by the other 0, taken back 1, by the other's option 2), ended
    /// (3: lost 0, won 1, a draw 2), a draw proposed (4: by the other 0, one's own 1).
    fn duel(&mut self, m: &Message) {
        if m.kind == 0x5e477770 && m.identity.1 == self.own && m.data.len() >= 25 && u32::from_be_bytes(m.data[1..5].try_into().unwrap()) == mao_net::n3::DUEL {
            let word = |at: usize| u32::from_be_bytes(m.data[at..at + 4].try_into().unwrap());
            if std::env::var_os("MAO_COMBAT_LOG").is_some() {
                eprintln!("combat: duel message, other {:x}, what {}, flag {}", word(13), word(17), word(21));
            }
            if let Some(name) = match (word(17), word(21)) {
                (1, _) => Some("Feedback_DuelAccepted"),
                (2, 0) => Some("Feedback_DuelRefused"),
                (2, 1) => Some("Feedback_DuelRetracted"),
                (2, 2) => Some("Feedback_DuelAutoRefused"),
                (3, 0) => Some("Feedback_DuelLost"),
                (3, 1) => Some("Feedback_DuelWon"),
                (3, 2) => Some("Feedback_DuelDraw"),
                (4, 0) => Some("Feedback_DuelProposeDraw"),
                (4, 1) => Some("Feedback_DuelDrawProposed"),
                _ => None,
            } {
                self.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, crate::feedback::plain(name)));
            }
            self.duel_events.push((word(17), word(21), word(13)));
        }
    }

    /// The cancels the server sends when a move starts (FUN_1005d61f, from the character it names):
    /// - 0x89 (case 43, 0x1005d78f): FUN_1004f7b8 empties the character's casts under way (the list at +0x1c0): each cast's
    ///   timer stopped and its end signalled (FUN_1004ebd0: `(cf1b, nano)` and the cast signal with 3), and with the list empty
    ///   the character leaves its casting stance (FUN_1007c8af picks animation state 5 only while the list has a cast). So the
    ///   cast's sounds stop and its casting animation ends.
    /// - 0x92 (case 48, 0x1005e33a): FUN_1004949c ends the item use timer (+0x198, the item's stat 211 that FUN_100482c7 starts
    ///   on a use: here the kind-4 item entry `start_item_timer` makes) and signals the container that holds the item named in the target as changed
    ///   (`(0x6b, handle << 16 | place)`: the open container of that handle, FUN_1004892d; other types, FUN_100493eb): a
    ///   refresh, not a close (the same signal follows `N3Msg_DropItem` and `N3Msg_ContainerAddItem`).
    fn casts_seats_and_moves(&mut self, m: &Message) {
        if m.kind == 0x5e477770 && m.data.len() >= 17 {
            let word = |at: usize| u32::from_be_bytes(m.data[at..at + 4].try_into().unwrap());
            match word(1) {
                0x89 => {
                    let id = m.identity.1;
                    self.nano_casts.casts.remove(&id);
                    if id == self.own {
                        if let Some((place, _)) = self.own_cast.take() {
                            self.timers.remove(place);
                        }
                    }
                    if self.socials.get(&id).is_some_and(|s| s.0.starts_with("spell-")) {
                        self.socials.remove(&id);
                    }
                    self.casting.remove(&id);
                }
                // - 0x56 (case 21, 0x1005dc6a) and 0x57 (case 22, 0x1005dc76) give the character's movement controller (+0x50,
                //   FUN_1006f2e1: its +0x178, vtable +0x18) a movement: 0x56 sitting down (0x1e), 0x57 standing up (0x25
                //   `LeaveSit`; 0x29 or 0x2a when its `WaitState`, stat 430, is 0xf or 0x10: `resting`).
                //   One's own too, for the play loop (`own_seat`): the original stands only by the server's 0x57, the echo
                //   of the one its sit toggle asks (every stand-up in the captures: the client's 0x57, the server's 0x57
                //   back, and never the movement 0x25 from the client).
                0x56 => {
                    // (one announced on the ground stays in the ground's idle: it does not sit down again)
                    if !self.grounded.contains(&m.identity.1) {
                        self.seated.insert(m.identity.1);
                    }
                    if m.identity.1 == self.own {
                        self.own_seat = Some(true);
                        self.own_woke = false;
                    }
                }
                // - 0x57 when sleeping or lounging (`WaitState` 0xf or 0x10): back to sitting on the ground, one's own too
                //   (whose `WaitState` is then 0 from sleeping and 2 from lounging: `World::own_wait_state`)
                0x57 if self.resting.contains_key(&m.identity.1) => {
                    let was = self.resting.remove(&m.identity.1);
                    if m.identity.1 == self.own {
                        self.own_woke = was == Some(0xf);
                    }
                }
                0x57 if m.identity.1 != self.own => {
                    self.stand_up(m.identity.1);
                }
                // (`LeaveSit` ends only the sit mode: one's own crawling, a mode of its own, is left as it is)
                0x57 => {
                    self.seated.remove(&m.identity.1);
                    self.grounded.remove(&m.identity.1);
                    self.own_seat = Some(false);
                    self.own_woke = false;
                }
                // - 0xa2 (case 55, 0x1005e54d, after the client's `/sneak` 0xa3): FUN_10044ff9 gives the movement controller the
                //   sneak mode (0x1c, `SwitchToSneakMode`): the character is sneaking
                0xa2 => {
                    self.sneaking.insert(m.identity.1);
                }
                // - 0x9b (case 51, 0x1005e361): one for each creature that has seen the sneaking character (the target): when the
                //   client has it, the feedback line "Feedback_YouHaveBeenDetected" fed its name (FUN_10012b6e, type 0xc)
                0x9b if m.identity.1 == self.own => {
                    if let Some(name) = self.names.get(&word(13)).map(|n| n.0.clone()) {
                        let line = crate::feedback::detected(&name);
                        self.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, line));
                    }
                }
                // - 0x83 (case 41, 0x1005dcfe): FUN_1006b2dd equips the weapon named in the target (`(c74a, id)`) in the place in
                //   parameter 2 (6), out of a vehicle only, and draws it in the hand (FUN_1006ac49 under place 0x30)
                //   (FUN_1006ac49: then, a place other than 0 and the character without the flag 0x800, the place 0 is emptied)
                0x83 if m.data.len() >= 25 && word(9) == 0xc74a => {
                    if let Some(&template) = self.weapon_templates.get(&word(13)) {
                        let place = word(21);
                        self.weapons.insert((m.identity.1, place as u8), template);
                        if place != 0 && place < 0x30 && !self.weapon_flag.contains(&m.identity.1) {
                            self.weapons.remove(&(m.identity.1, 0));
                        }
                    }
                }
                // - 0xa7 (case 57, 0x1005e919): parameter 2 not zero sets the flag 0x800 (through the stats' vtable +0x18, an OR
                //   into +0x138), zero clears it
                0xa7 if m.data.len() >= 25 => {
                    if word(21) != 0 {
                        self.weapon_flag.insert(m.identity.1);
                    } else {
                        self.weapon_flag.remove(&m.identity.1);
                    }
                }
                0x92 if m.identity.1 == self.own => {
                    // (the item use timer ends: its bar goes, and the next use is free to start)
                    self.timers.remove_kind(crate::timers::ITEM);
                    let (kind, instance) = (word(9), word(13));
                    // (a move of an inventory item the server did not take: the item is back where it was)
                    if kind == 0x68
                        && let Some(at) = self.moves_asked.iter().position(|m| m.0 == instance)
                    {
                        let (from, to, swapped) = self.moves_asked.remove(at);
                        let (moved, other) = (self.worn.iter().position(|e| e.slot == to), self.worn.iter().position(|e| e.slot == from));
                        if let Some(i) = moved {
                            self.worn[i].slot = from;
                        }
                        if let (true, Some(j)) = (swapped, other) {
                            self.worn[j].slot = to;
                        }
                        self.inventory = Some(self.worn.clone());
                        self.mods_dirty = true;
                    }
                    if kind == 0x6b && self.loots.iter().any(|l| l.handle == instance >> 16) {
                        self.loot_changed = true;
                    }
                    if kind == 0x6b && self.bags.values().any(|b| b.handle == instance >> 16) {
                        self.bags_changed = true;
                    }
                }
                // (0xac, FUN_1005d61f's case 0x3e, FUN_10045020: a character in fly mode leaves it. No capture has one.)
                0xac => self.end_flight(m.identity.1),
                // (0xad, FUN_1005d61f's case 0x3f, FUN_1004507e: a character in the sneak mode leaves it; what the server
                // sends when something the character did ends its hiding, an attack for one. No capture has one.)
                0xad => self.leave_sneak(m.identity.1),
                _ => {}
            }
        }
    }

    /// The server times the character's special attacks: `SpecialUsed` (the stat and the seconds) and `SpecialAvailable` (the stat).
    fn locks_and_logout(&mut self, m: &Message) {
        if m.kind == 0x5e477770 && m.identity.1 == self.own && m.data.len() >= 25 {
            let word = |at: usize| u32::from_be_bytes(m.data[at..at + 4].try_into().unwrap());
            match m.data[4] {
                // (the server refuses the attack, FUN_1005d61f's case at 0x1005de72: the attack on its way is no
                // more, and the reason in the second parameter is said; a number past the fourteen says nothing)
                0x76 => {
                    self.attack_refused = true;
                    if let Some(name) = attack_refusal(word(21)) {
                        self.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, crate::feedback::plain(name)));
                    }
                }
                // (`SpecialUsed`, case 60: FUN_10064fb4 does nothing for a skill that is locked already, and the lock
                // runs for the seconds FUN_10063de2 makes of the server's: `actions::lock_seconds`. Until 2026-11-18 a
                // second telling started the lock anew and the seconds were taken as told.)
                0xaa => {
                    if self.skill_lock_left(word(17)).is_none() {
                        let seconds = crate::actions::lock_seconds(word(17), word(21), crate::derived::judged_one(&self.stats, &self.item_mods, 382));
                        self.special_events.push((word(17), seconds as f32));
                        self.special_locks.insert(word(17), Instant::now() + Duration::from_secs(seconds as u64));
                    }
                }
                // (0x14, case 2, FUN_10065b19: a skill's lock made longer by that many seconds, or begun as 0xaa
                // begins it when the skill is not locked. No capture has one.)
                0x14 => {
                    let seconds = crate::actions::lock_seconds(word(17), word(21), crate::derived::judged_one(&self.stats, &self.item_mods, 382));
                    let left = self.skill_lock_left(word(17)).unwrap_or(0.0) + seconds as f32;
                    self.special_events.push((word(17), left));
                    self.special_locks.insert(word(17), Instant::now() + Duration::from_secs_f32(left));
                }
                // (0xb2, case 66, FUN_1003f2cf: the action of that number is marked usable again, a mark each action
                // of the original's list has apart from the locks. Here an action is usable when no lock runs: nothing
                // to do. No capture has one.)
                0xb2 => {}
                // (0xfc, case 99, FUN_10053af2: every perk lock is taken away and the time of the last perk reset,
                // stat 577, set to nothing. No capture has one.)
                0xfc => {
                    self.perk_locks.clear();
                    self.stats.insert(577, 0);
                    self.perk_actions_changed = true;
                    self.stats_changed = true;
                }
                // (the server's own wait line, case 0x2a: a skill's stat and the seconds left, or a perk's number in the
                // target's instance; the 16:55 capture's `...00000072 00000005`)
                // (FUN_10064847 picks the text by what is locked: a skill's, a perk's, or the one that names nothing)
                0x84 => {
                    let seconds = word(21) as f32;
                    let text = if word(17) != 0 {
                        crate::feedback::unable_to_perform(&crate::feedback::skill_name(word(17)), seconds)
                    } else if word(13) != 0 {
                        let name = crate::actions_data::ACTIONS.iter().find(|a| a.4 == word(13) && a.1 == crate::actions::Kind::Perk).map_or_else(|| "That action".to_string(), |a| a.2.to_string());
                        crate::feedback::unable_to_perform_perk(&name, seconds)
                    } else {
                        crate::feedback::unable_to_perform_plain(seconds)
                    };
                    self.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, text));
                }
                0xa4 => {
                    self.special_events.push((word(21), 0.0));
                    self.special_locks.remove(&word(21));
                    // (case 0x38: the game says the skill is ready again)
                    self.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, crate::feedback::skill_available(word(21))));
                }
                // `UploadNano` (0xcc, after a nano crystal was used): the nano `(0xcf1b, id)` in the parameters is now one of the
                // character's programs (FUN_1005d61f's case 0x56: FUN_10050100 adds it to the nano holder at +0x1c0, then signal 6
                // refreshes the lists); the crystal itself goes with the `DeleteItem` (0x70) that follows
                0xcc if word(1) == 0xcc && word(17) == 0xcf1b => {
                    if !self.program_ids.contains(&word(21)) {
                        self.program_ids.push(word(21));
                        self.programs_changed = true;
                    }
                }
                // `PerkActionInfo` (0xb4): one of the character's perk actions (its item template, number and code)
                0xb4 => {
                    let code: [u8; 4] = m.data[21..25].try_into().unwrap();
                    let entry = (word(13), word(17), code);
                    match self.perk_actions.iter_mut().find(|p| p.1 == entry.1) {
                        Some(p) => *p = entry,
                        None => self.perk_actions.push(entry),
                    }
                    self.perk_actions_changed = true;
                }
                // 0xb5 with its second parameter not zero (FUN_1005d61f's case 0x44, FUN_10068976): the character may
                // backstab. The original sets bit 20 of the character's second flag word and has each hand's weapon add
                // Backstab beside its sneak attack (FUN_1009c5c8); nothing in it takes the bit away again. No capture has
                // the message: which characters are sent it was not seen.
                0xb5 if word(21) != 0 => self.backstab = true,
                // `PerkUnavailable` (0xcf): a perk lock (the lock-skill spell's group) runs for that many seconds; `PerkAvailable`
                // (0xce): it is over
                // (the lock's number and its seconds are the two parameters, words 17 and 21, as case 89 reads them
                // (FUN_10053b5d) and the captures have them: `...000000c9 00000019`. Until 2026-11-18 the words 13 and
                // 17 were read, so every lock went under the number 0 and no perk action was ever shown locked.)
                0xcf => {
                    self.perk_locks.insert(word(17), (Instant::now() + Duration::from_secs(word(21) as u64), word(21) as f32));
                    self.perk_actions_changed = true;
                }
                // `QueuePerk` (0x50, case 19, 0x1005f12e: just after the client's perk use 0xb3): parameters `(2, delay)`, the delay in
                // hundredths (0x64, 0xc8). The character's timer list (+0x1e8, FUN_10058b83) gets an entry of kind 2 for that long
                // (FUN_1003d9e0 → FUN_1003d8c3), which the interface shows as the "Special" timer bar (GUI.dll `StartTimerBar`);
                // parameters `(0, 0)` take the kind-2 entries away (FUN_1003d496)
                0x50 => match (word(17), word(21)) {
                    (0, 0) => self.timers.remove_kind(crate::timers::SPECIAL),
                    (_, delay) => {
                        use crate::timers::{NEVER_HELD, ONCE, SPECIAL, TAKES_TURNS};
                        self.queued_perk = Some(delay);
                        let at = self.timers.add(delay as i32, 0, SPECIAL, 0);
                        self.timers.entries[at].as_mut().unwrap().flags |= TAKES_TURNS | ONCE | NEVER_HELD;
                    }
                },
                // `StopLogout` (0x7a, case 37, 0x1005e02f: the server's answer when the timed logout is given up): Gamecode raises
                // interface message 0x2a (FUN_10012b1c), which GUI.dll takes as AFCM 0x20, `FlowControlModule_t::CancelCampMessage`
                // (0x1002a75a): the logout timer bar is deleted and "Timed logout aborted." told. (The client's own standing up
                // already did both when it was the one to give up.)
                0x7a => {
                    if crate::ui::CAMP.lock().unwrap_or_else(|e| e.into_inner()).take().is_some() {
                        self.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, crate::feedback::gui("TimedLogoutAborted", &[])));
                    }
                }
                // (case 88: the lock's number is the second parameter; the game says the perk is ready again,
                // `Feedback_PerkAvailable` with its name, before the lock goes)
                0xce => {
                    if let Some(name) = self.perk_of_lock(word(21)) {
                        self.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, crate::feedback::perk_available(&name)));
                    }
                    self.perk_locks.remove(&word(21));
                    self.perk_actions_changed = true;
                }
                // (the same for an item of a container: `container_item_gone`)
                0x70 if matches!(word(9), 0x69 | 0x6b | 0x6e) => self.container_item_gone((word(9), word(13))),
                // `DeleteItem` from the server (0x70): an item used up (a combine's pieces): `(0x68, place)` leaves the backpack
                0x70 if word(9) == 0x68 => {
                    let place = word(13);
                    if self.worn.iter().any(|e| e.slot == place) {
                        self.worn.retain(|e| e.slot != place);
                        self.inventory = Some(self.worn.clone());
                    }
                }
                // `JoinItems` from the server (0x35, the answer to the client's own: FUN_1005d61f's case 14 hands the target and
                // the parameters to FUN_1004a12e): the parameters' stack `(0x68, place)` goes into the target's and is gone
                0x35 if word(9) == 0x68 && word(17) == 0x68 => {
                    if crate::places::join_entries(&mut self.worn, word(13), word(21)) {
                        self.inventory = Some(self.worn.clone());
                    }
                }
                // the same inside a bag (FUN_1004a12e: both of type 0x6b, the bag found by the target's handle, the
                // instance's high word; the places are the low words; the bag is signalled as changed)
                0x35 if word(9) == 0x6b && word(17) == 0x6b => {
                    let (handle, onto, held) = (word(13) >> 16, word(13) & 0xffff, word(21) & 0xffff);
                    if let Some(bag) = self.bags.values_mut().find(|b| b.handle == handle)
                        && crate::places::join_entries(&mut bag.entries, onto, held)
                    {
                        self.bags_changed = true;
                    }
                }
                // a perk action gone (0xb6, after an untraining: its item template, number and code)
                0xb6 => {
                    self.perk_actions.retain(|p| p.1 != word(17));
                    self.perk_actions_changed = true;
                }
                // `TrainPerk` / `UntrainPerk` echoed: the rank is now owned, or no longer
                0xbb | 0xbc => {
                    let rank = word(21);
                    self.perks.retain(|&p| p != rank);
                    if m.data[4] == 0xbb {
                        self.perks.push(rank);
                    }
                    self.perks_changed = true;
                    self.mods_dirty = true;
                }
                _ => {}
            }
        }
    }

    /// The team (`team.rs`): an invitation (action 0x1a naming who asks), who left (0x20; oneself: the team is gone), the
    /// members (`TeamMember`) and their health and nano (`TeamMemberInfo`).
    fn team_changes(&mut self, m: &Message) {
        if m.kind == 0x5e477770 && m.identity.1 == self.own && m.data.len() >= 17 {
            let word = |at: usize| u32::from_be_bytes(m.data[at..at + 4].try_into().unwrap());
            let (action, who) = (word(1), word(13));
            if action == 0x1a {
                let name = self.names.get(&who).map_or_else(|| format!("Character {who:#x}"), |n| n.0.clone());
                self.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, format!("{name} invites you to join a team.")));
                crate::team::with(|t| t.invite = Some((who, name)));
                crate::tips::trigger("OnInvitedToTeam", "");
            } else if action == 0x20 {
                // (case 8, 0x1005d88f: the target leaves the list of the place the second parameter names, -1
                // outside a raid; oneself, the team and the raid are gone)
                let place = if m.data.len() >= 25 { word(21) as i32 } else { -1 };
                // (the team's own character is told it here too: the game loop tells it once a frame, and a test has none)
                let own = self.own;
                crate::team::with(|t| {
                    t.own = own;
                    t.left(who, place)
                });
            } else if action == 0x1b {
                // (case 6, 0x1005d7fc: interface message 0x10 with the target, whose instance is the team level)
                if let Some(line) = crate::team::with(|t| crate::team::set_level(t, who as i64)) {
                    self.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, line));
                }
            } else if action == 0x23 {
                // (case 9, 0x1005d8cb: one's own team part takes the target, FUN_10065c5e, and interface message 0x17 names
                // it the leader: `SlotTeamEvent` keeps it at +0xe0 and `IsTeamLeader` is whether it is oneself)
                crate::team::with(|t| t.leader = Some(who));
            }
        }
    }
}
