//! The people: levels, names, teams, pets, social actions and what is told of a character looked at.
//!
//! `World::add` hands every message to `add_people`; each method here takes the one it is for and leaves the rest.

use super::*;

impl World {
    pub(super) fn add_people(&mut self, m: &Message) {
        self.new_level(m);
        self.new_shadow_level(m);
        self.mech_told(m);
        self.name_told(m);
        self.came_into_play(m);
        self.social_action(m);
        self.equipment_told(m);
        self.info_told(m);
        self.pet_named(m);
        self.character_renamed(m);
        self.pet_came_or_left(m);
        self.team_member_told(m);
        self.skills_raised(m);
    }

    /// A new level (`NewLevel`, Gamecode FUN_10075f55): the message's numbers become the character's stats: the level
    /// (54), the experience (52), the points to spend (53), the experience the level began at (57) and the next takes
    /// (350), and the range of levels that give experience (275). No `Stat` message tells the last two, so the
    /// experience bar had nothing to show after a level (seen live 2026-11-10). The client's own character is told
    /// its level, and below level 4 that there are points to spend, and the notice buttons are set (`notices.rs`:
    /// `got_ip`, `got_perk`, `got_tech`). Not ported: at level 10, with stat 660's bit 2, a text handed to a global
    /// signal (0x10076301).
    fn new_level(&mut self, m: &Message) {
        if m.kind == 0x7f405a16 && m.identity.1 == self.own {
            if let Ok(p) = mao_net::schema::Schema::global().parse_n3(m.kind, &m.data) {
                let field = |name: &str| p.value.get(name).and_then(mao_net::schema::Value::as_int);
                for (stat, name) in [(54u32, "Level"), (52, "CurrentXp"), (53, "AvailableIp"), (57, "LastLevelXp"), (350, "NextLevelXp"), (275, "XpKillRange")] {
                    if let Some(v) = field(name) {
                        self.stats.insert(stat, v);
                    }
                }
                self.stats_changed = true;
                // (the experience that made the level, the message's last word, the schema's `LastAwardedXp`: told
                // here as any gain or loss is (FUN_10012c3e's event 0x24). The `Stat` message that follows names the
                // experience the message has just set, so no other line tells of it.)
                if let Some(line) = field("LastAwardedXp").filter(|x| *x != 0).and_then(|x| crate::feedback::own_stat(52, x)) {
                    self.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::Combat, line));
                    self.combat_text(self.own, 0x24, field("LastAwardedXp").unwrap_or(0));
                }
                if let Some(level) = field("Level") {
                    self.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, crate::feedback::with_number("Feedback_NewLevel", level)));
                    if level < 4 {
                        self.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, crate::feedback::plain("Feedback_YouHaveReceivedIncreasePoints")));
                    }
                    self.notices.extend(crate::notices::new_level(level, self.stats.get(&389).copied().unwrap_or(0)));
                }
                // (a new title: the word the schema calls `IpResetPointsGained` is, by the code's use of it, the new
                // title level (0x100761de: above 0, `GetTitleStr(profession, it)`, text category 1060 at profession *
                // 100 + it; stat 37 set to it; `Feedback_CongratulationsReachedLevel` fed the title). **No capture has
                // such a level-up** (the word is 0 in the ten seen, levels 2 to 7): only said for a title level of 1
                // to 7 whose text is found.)
                if let Some(title) = field("IpResetPointsGained").filter(|t| (1..=7).contains(t)) {
                    let profession = self.stats.get(&60).copied().unwrap_or(0);
                    if let Some(name) = crate::feedback::texts().and_then(|t| t.get(1060, (profession * 100 + title) as i32)) {
                        self.stats.insert(37, title);
                        self.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, crate::feedback::reached_title(name)));
                    }
                }
            }
        }
    }

    /// A new shadow level (`ShadowLevel`, `3c1e4e03`).
    ///
    /// (a new shadow level of one's own: the skill and perk notices, `ShadowLevel` FUN_10077ae7)
    fn new_shadow_level(&mut self, m: &Message) {
        if m.kind == 0x3c1e4e03 && m.identity.1 == self.own {
            self.notices.extend(crate::notices::shadow_level());
        }
    }

    /// `MechInfoIIR_t`: a character gets into a mech or out of it (`mech_info`)
    fn mech_told(&mut self, m: &Message) {
        if m.kind == MECH_INFO {
            match read_mech_info(&m.data) {
                Some(info) => self.mech_info(m.identity, info),
                None => eprintln!("mech: a MechInfo of {} bytes not read", m.data.len()),
            }
        }
    }

    /// A character's name (`2e2a4a6b`).
    fn name_told(&mut self, m: &Message) {
        if m.kind == 0x2e2a4a6b {
            if let Ok(p) = mao_net::schema::Schema::global().parse_n3(m.kind, &m.data) {
                // (Gamecode's handler FUN_10076469 keeps the name whatever it is, FUN_1003f765: an empty one takes the
                // old name away, as when the character left its organization. Until 2026-12-13 an empty name was
                // dropped and the old one stayed under the name tag.)
                if let Some(mao_net::schema::Value::Str(name)) = p.value.get("Name") {
                    if name.is_empty() {
                        self.orgs.remove(&m.identity.1);
                    } else {
                        self.orgs.insert(m.identity.1, name.clone());
                    }
                }
            }
        }
    }

    /// `CharInPlay` (0x570c2039, `CharInPlayIIR_t`'s FUN_10072b96): the character is in play, its stat 194 set to 1.
    fn came_into_play(&mut self, m: &Message) {
        if m.kind == 0x570c2039 {
            self.in_play.insert(m.identity.1, true);
            // (one's own still in its grace period asks for it again, now in play: FUN_10072b96 → FUN_1003ed59)
            if m.identity.1 == self.own {
                let at = self.crossing(self.own_land_control);
                let line = self.periods.in_play(at, Instant::now());
                self.feedback_lines(line);
            }
        }
    }

    /// A character's social action (a dance, a bow): the last word of the message is the action's number.
    fn social_action(&mut self, m: &Message) {
        if m.kind == 0x3b290771 && m.data.len() >= 13 {
            let action = u32::from_be_bytes(m.data[m.data.len() - 4..].try_into().unwrap());
            if let Some(name) = crate::actions_data::SOCIAL.iter().find(|a| a.0 == action).map(|a| a.1) {
                self.socials.insert(m.identity.1, (name, Instant::now()));
            }
            // (sleeping, 0x44, and lounging, 0x45: FUN_1007aec0 hands a command of type 1 (+0x18) to the movement controller as
            // `SwitchToSleepMode` 0x21 and `SwitchToLoungeMode` 0x22, which set `WaitState` 0xf and 0x10)
            if m.data[1..5] == [0, 0, 0, 1] && (action == 0x44 || action == 0x45) {
                self.resting.insert(m.identity.1, if action == 0x44 { 0xf } else { 0x10 });
                if m.identity.1 == self.own {
                    self.own_woke = false;
                }
            }
        }
    }

    /// What a character inspected wears (`5a585f65`).
    fn equipment_told(&mut self, m: &Message) {
        if m.kind == 0x5a585f65 {
            // (the message is one's own; whom it is about is the identity it begins with)
            let who = m.data.get(5..9).map_or(m.identity.1, |w| u32::from_be_bytes(w.try_into().unwrap()));
            self.inspected = Some((who, mao_net::n3::inspect_items(&m.data)));
        }
    }

    /// An info packet: the health and its maximum of the character or creature it describes.
    fn info_told(&mut self, m: &Message) {
        if m.kind == 0x4d38242e {
            if let Some(info) = mao_net::n3::info_packet(&m.data) {
                self.health.insert(m.identity.1, (info.health as i64, info.max_health as i64));
                // (a monster's packet, kind 80, has no level: its byte is 1 for every monster, where the announcement has the
                // real one; taken, it greyed every selected monster's bar)
                if info.level > 0 && !info.monster {
                    self.levels.insert(m.identity.1, info.level);
                }
                if self.inspecting == Some(m.identity.1) {
                    self.inspecting = None;
                    let name = self.names.get(&m.identity.1).map_or_else(|| "The target".to_string(), |n| n.0.clone());
                    // (the info view on it, as the original's `charid://50000/<id>` page; nothing is said in chat)
                    let page = match mao_net::n3::character_info(&m.data) {
                        // (a character: the original's page, FUN_1003482c)
                        Some(detail) => {
                            let id = m.identity.1;
                            let entity = self.infos.get(&id);
                            crate::charinfo::page(&crate::charinfo::Character {
                                id,
                                name: name.clone(),
                                first: detail.first,
                                last: detail.last,
                                breed: entity.map_or(0, |e| e.breed as i32),
                                sex: entity.map_or(0, |e| e.sex as i32),
                                profession: info.profession as i32,
                                title_level: detail.title_level as i64,
                                level: info.level as i64,
                                side: entity.map(|e| e.side as i64),
                                org: self.orgs.get(&id).cloned(),
                                rank: detail.rank,
                                invaders_killed: detail.invaders_killed as i64,
                                killed_by_invaders: detail.killed_by_invaders as i64,
                                ai_level: detail.ai_level as i64,
                                duel_wins: detail.duel_wins as i64,
                                duel_losses: detail.duel_losses as i64,
                                solo_kills: detail.solo_kills as i64,
                                team_kills: detail.team_kills as i64,
                                own: id == self.own,
                                side_xp: detail.side_xp as u32,
                                stats: if id == self.own { self.stats.clone() } else { BTreeMap::new() },
                                masters_of: detail.masters_of,
                                // (each of its towers whose personal list writes something)
                                towers: item_db().map_or_else(String::new, |db| detail.towers.iter().filter_map(|&(low, high, ql)| crate::gui::iteminfo::owned_tower(&db, low, high, ql, &self.stats)).collect()),
                            })
                        }
                        // (a creature: the original's page, FUN_10034173; a tower's has the item it was built from, the
                        // packet's first, when its tower type, stat 388, is set)
                        None => {
                            let id = m.identity.1;
                            let level = self.levels.get(&id).map_or(0, |l| *l as i64);
                            let ratio = crate::nametag::consider(self.stats.get(&54).copied().unwrap_or(1), self.stats.get(&275).copied(), level);
                            let item = if self.is_tower(id) { mao_net::n3::InfoBody::read(&m.data).and_then(|b| b.towers.first().copied()) } else { None };
                            let tower = item.zip(item_db()).and_then(|((low, high, ql), db)| crate::gui::iteminfo::tower_sections(&db, low, high, ql, &self.stats)).unwrap_or_default();
                            crate::charinfo::creature_page(&name, level, ratio, false, self.infos.get(&id).map(|e| e.side as i64), &tower)
                        }
                    };
                    self.info_urls.push(format!("text://{page}"));
                }
            }
        }
    }

    /// The pets (`pets.rs`): `AddPet` names one, into the first free place (`GetFreePetSlot`, a pet already listed stays
    /// where it is); `RemovePet` takes one away.
    fn pet_named(&mut self, m: &Message) {
        if m.kind == 0x0d381f02 && m.identity.1 == self.own && m.data.len() >= 17 {
            let word = |at: usize| u32::from_be_bytes(m.data[at..at + 4].try_into().unwrap());
            match word(9) {
                1 => {
                    self.pet_flashes.insert(word(5), (word(13), Instant::now()));
                }
                2 => {
                    self.pet_flashes.remove(&word(5));
                }
                _ => {}
            }
        }
    }

    /// `SetNameIIR_t`: the character has a new name (`n3::set_name`; the name setter FUN_1005bb92 turns a `/` of
    /// a kind 3 name into X). A pet of one's own with a place has the name kept for that place (the pet
    /// window's `PetRenamed`, on the setter's signal: old and new differ and neither is empty).
    fn character_renamed(&mut self, m: &Message) {
        if let Some((kind, name)) = mao_net::n3::set_name(m) {
            let id = m.identity.1;
            let name = if kind == 3 { name.replace('/', "X") } else { name };
            let (old, player) = self.names.get(&id).map_or((String::new(), false), |n| (n.0.clone(), n.1));
            self.names.insert(id, (name.clone(), player));
            if let Some(info) = self.infos.get_mut(&id) {
                info.name = name.clone();
            }
            let place = self.pet_place(id);
            if old != name && !old.is_empty() && !name.is_empty() && place != 0 && self.pets.values().any(|p| p.1 == id) {
                crate::pets::remember(self.own, place, &name);
            }
        }
    }

    /// A pet comes or leaves ([`mao_net::n3::pet_change`]).
    fn pet_came_or_left(&mut self, m: &Message) {
        if let Some((added, pet)) = mao_net::n3::pet_change(m) {
            if !added {
                self.pets.retain(|_, p| *p != pet);
                self.pet_nano_most.remove(&pet.1);
            } else if !self.pets.values().any(|p| *p == pet) {
                let slot = (1..).find(|k| !self.pets.contains_key(k)).unwrap_or(1);
                self.pets.insert(slot, pet);
                self.rename_remembered(pet);
                // (the damage meter counts a pet's damage with its owner's)
                crate::damage::pet(pet.1, self.own, self.names.get(&self.own).map_or("You", |n| n.0.as_str()));
            }
            self.count_pets();
        }
    }

    /// A member of the team (`TeamMember`), or its health and nano (`TeamMemberInfo`).
    fn team_member_told(&mut self, m: &Message) {
        if m.kind == TEAM_MEMBER || m.kind == TEAM_MEMBER_INFO {
            if let Ok(p) = mao_net::schema::Schema::global().parse_n3(m.kind, &m.data) {
                let int = |f: &str| p.value.get(f).and_then(mao_net::schema::Value::as_int).unwrap_or(0);
                let who = p.value.get("Character").and_then(|v| v.get("Instance")).and_then(mao_net::schema::Value::as_int).unwrap_or(0) as u32;
                let own = self.own;
                crate::team::with(|t| {
                    t.own = own;
                    if m.kind == TEAM_MEMBER {
                        // (`TeamMemberIIR_t`'s reader FUN_1007a4ea: the member, the team, the team's place in the raid
                        // (-1 outside one), the level, the profession as a short and the name behind a 32-bit length.
                        // Until 2026-11-18 the profession was read with the length's upper half, 0x40000 for a Fixer,
                        // and the place not at all.)
                        let name = match p.value.get("Name") {
                            Some(mao_net::schema::Value::Str(name)) => name.clone(),
                            _ => String::new(),
                        };
                        t.joined(who, int("RaidTeam") as i32, &name, int("Level"), int("Profession"));
                    } else {
                        // (health, max health, max nano, nano: the capture's last one is a member at full, 227/227 and 248/248.
                        // A member of another of the raid's teams is not made one of the own team by it.)
                        if t.known(who).is_none() {
                            t.member(who);
                        }
                        let mate = t.known(who).unwrap();
                        mate.health = (int("Unknown2"), int("Unknown4"));
                        mate.nano = (int("Unknown8"), int("Unknown6"));
                    }
                });
            }
        }
    }

    /// `Skill` (`3e205660`) from the server: the raised skills' new values and the IP left.
    fn skills_raised(&mut self, m: &Message) {
        if m.kind == SKILL && m.identity.1 == self.own {
            if let Ok(p) = mao_net::schema::Schema::global().parse_n3(m.kind, &m.data) {
                self.read_stats(p.value.get("Skills"));
                self.stats_changed = true;
            }
        }
    }
}
