//! The characters as the server announces and moves them, their stats, and the own character's entry into the world.
//!
//! `World::add` hands every message to `add_entities`; each method here takes the one it is for and leaves the rest.

use super::*;

impl World {
    pub(super) fn add_entities(&mut self, m: &Message) {
        let listed = self.others_programs(m);
        self.own_programs(m);
        self.world_entered(m);
        self.others_stat_changed(m);
        self.own_stat_changed(m);
        self.facing_announced(m);
        self.character_announced(m);
        self.listed_programs_start(m, listed);
        self.moved(m);
        self.stands(m);
    }

    /// The programs that run on another character, from its announcement. Returns those that were not running on it
    /// already, in the update's order: the ones to start ([`World::listed_programs_start`]).
    fn others_programs(&mut self, m: &Message) -> Vec<u32> {
        if m.kind != mao_net::n3::ENTITY_INFO || m.identity.1 == self.own {
            return Vec::new();
        }
        // (the programs its update lists are the ones running on it: FUN_10051c0c installs them at its making)
        let times = m.active_nano_times();
        let before = self.others_nanos.remove(&m.identity.1).unwrap_or_default();
        let new = times.iter().map(|t| t.0).filter(|nano| !before.contains_key(nano)).collect();
        if !times.is_empty() {
            let now = Instant::now();
            self.others_nanos.insert(m.identity.1, times.into_iter().map(|(nano, ms)| (nano, (ms, now))).collect());
        }
        new
    }

    /// The programs another character's full update lists are started on it: FUN_10051c0c (from the update's exec,
    /// FUN_1007835c at 0x1007896f) puts each on the character's list and, for one whose template has the flag 0x10000,
    /// calls FUN_100517f3 with it, its time (1 for none), no caster (the null identity) and its third argument 0: the
    /// programs of its line are not ended first, and its own lists run on the character as for one cast in view
    /// ([`World::program_started`], `spelllist::program_lists`). Until 2026-12-22 the list was only kept: a camp's boss,
    /// announced with a program that adds 100 to its `Scale` and one that makes an effect on it, stood at its own 136
    /// with nothing on it. A program already running on a character that is announced again is not started again (the
    /// original makes its character anew with every full update).
    ///
    /// After them the exec sets the `Scale` stat's part of the modifier map to the update's own byte, where it has one
    /// (`EntityInfo::scale_modifier`, FUN_10064e5c at 0x10078a53, not for one's own character): the map's part alone,
    /// the body is not sized anew by it.
    fn listed_programs_start(&mut self, m: &Message, listed: Vec<u32>) {
        if m.kind != mao_net::n3::ENTITY_INFO || m.identity.1 == self.own {
            return;
        }
        let id = m.identity.1;
        for nano in listed {
            if let Some(program) = self.program(nano) {
                self.run_program_lists(id, 0, &program.start);
            }
        }
        if let Some(by) = self.infos.get(&id).and_then(|i| i.scale_modifier) {
            self.scale_mods.entry(id).or_default().0 = by as i64;
        }
    }

    /// The programs that run on the own character, from its announcement.
    fn own_programs(&mut self, m: &Message) {
        if m.kind == mao_net::n3::ENTITY_INFO && m.identity.1 == self.own {
            let times = m.active_nano_times();
            let nanos: Vec<u32> = times.iter().map(|t| t.0).collect();
            if !times.is_empty() || !self.nanos.is_empty() {
                self.nano_times = times;
                self.nano_times_at = Some(Instant::now());
                self.nano_list_changed = true;
            }
            if nanos != self.nanos {
                // (for the log: a program the announcement leaves out goes without its ending lists)
                let dropped: Vec<u32> = self.nanos.iter().copied().filter(|n| !nanos.contains(n)).collect();
                if !dropped.is_empty() {
                    eprintln!("own programs from the announcement: {nanos:?}; no longer listed {dropped:?}");
                }
                self.nanos = nanos;
                self.mods_dirty = true;
            }
        }
    }

    /// The own character enters the world ([`inventory::WORLD_ENTRY`]): its items, its stats, its team and what else is its own.
    fn world_entered(&mut self, m: &Message) {
        if m.kind == inventory::WORLD_ENTRY && m.identity.1 == self.own {
            self.inventory = Some(inventory::parse(&m.data));
            // The schema reads every item list (the hand reader stops at the first entry whose flags it does not know).
            if let Ok(p) = mao_net::schema::Schema::global().parse_n3(m.kind, &m.data) {
                let from_schema = inventory_from_schema(p.value.get("InventorySlots"));
                if from_schema.len() > self.inventory.as_ref().map_or(0, Vec::len) {
                    self.inventory = Some(from_schema);
                }
            }
            if std::env::var_os("MAO_STATS").is_some() {
                let parsed = mao_net::schema::Schema::global().parse_n3(m.kind, &m.data);
                eprintln!("world entry: {} bytes, {} items by the item reader, schema: {}", m.data.len(), self.inventory.as_ref().map_or(0, Vec::len), match &parsed { Ok(p) => format!("ok, {} bytes left, slots {}", p.left, match p.value.get("InventorySlots") { Some(mao_net::schema::Value::List(l)) => l.len(), _ => 0 }), Err(e) => format!("error {e}") });
            }
            if let Ok(p) = mao_net::schema::Schema::global().parse_n3(m.kind, &m.data) {
                for list in ["Stats1", "Stats2", "Stats3", "Stats4"] {
                    self.read_stats(p.value.get(list));
                }
                // (the character is made from these stats: its state flags' counts start from its stat 224, FUN_1004496c)
                self.own_born_flags = self.stats.get(&224).map(|&v| v as u32);
                // (the team, when the flags' bit 0 says there is one: the leader and the own team's members, or with
                // bit 1, a raid, the own team's place and the six teams. `FullCharacterIIR_t`'s reader FUN_10073dca;
                // without the bit the exec, FUN_10073f78, leaves the team as it is, and so does this. Until
                // 2026-11-18 the flags were read as a count of identities, which put the perks after a team's list
                // out of reach: zoning in a team left the perk list empty.)
                let flags = p.value.get("TeamFlags").and_then(mao_net::schema::Value::as_int).unwrap_or(0);
                if flags & 1 != 0 {
                    let mates = |name: &str| -> Vec<crate::team::Mate> {
                        let Some(mao_net::schema::Value::List(list)) = p.value.get(name) else { return Vec::new() };
                        list.iter()
                            .map(|e| crate::team::Mate {
                                id: e.get("Identity").and_then(|v| v.get("Instance")).and_then(mao_net::schema::Value::as_int).unwrap_or(0) as u32,
                                name: match e.get("Name") {
                                    Some(mao_net::schema::Value::Str(name)) => name.clone(),
                                    _ => String::new(),
                                },
                                level: e.get("Level").and_then(mao_net::schema::Value::as_int).unwrap_or(0),
                                profession: e.get("Profession").and_then(mao_net::schema::Value::as_int).unwrap_or(0),
                                ..Default::default()
                            })
                            .collect()
                    };
                    let leader = p.value.get("TeamLeader").and_then(|v| v.get("Instance")).and_then(mao_net::schema::Value::as_int).unwrap_or(0) as u32;
                    let place = (flags & 2 != 0).then(|| p.value.get("RaidTeam").and_then(mao_net::schema::Value::as_int).unwrap_or(0)).filter(|k| (0..6).contains(k)).map(|k| k as usize);
                    let lists = if flags & 2 != 0 { ["TeamMembers", "RaidTeam2", "RaidTeam3", "RaidTeam4", "RaidTeam5", "RaidTeam6"].iter().map(|n| mates(n)).collect() } else { vec![mates("TeamMembers")] };
                    let own = self.own;
                    crate::team::with(|t| {
                        t.own = own;
                        t.set_all(leader, place, lists)
                    });
                }
                self.perks = perk_ids(p.value.get("Perks"));
                crate::research::entered(perk_entries(p.value.get("Perks")));
                self.perks_changed = true;
                if let Some(mao_net::schema::Value::List(ids)) = p.value.get("UploadedNanoIds") {
                    self.program_ids = ids.iter().filter_map(mao_net::schema::Value::as_int).map(|v| v as u32).collect();
                    self.programs_changed = true;
                    if std::env::var_os("MAO_COMBAT_LOG").is_some() {
                        for &id in &self.program_ids {
                            let name = ITEM_DB.get().and_then(|db| db.get(mao_formats::resource::Id { kind: 0xfde85, instance: id }).ok().flatten()).as_deref().and_then(mao_formats::item::Item::parse).map(|i| i.name);
                            eprintln!("combat: nano program {id}: {}", name.unwrap_or_default());
                        }
                    }
                }
                self.mods_dirty = true;
            }
        }
    }

    /// Another character's health in a `Stat` (FUN_100a2006): held, and a drop told as the original tells it (0x1b, no source:
    /// "... was attacked with nanobots for N points of unknown damage.").
    fn others_stat_changed(&mut self, m: &Message) {
        if m.kind == 0x2b333d6e && m.identity.1 != self.own {
            if let Ok(p) = mao_net::schema::Schema::global().parse_n3(m.kind, &m.data) {
                if let Some(mao_net::schema::Value::List(items)) = p.value.get("Stats") {
                    let held = self.others_stats.entry(m.identity.1).or_default();
                    for i in items {
                        if let (Some(stat), Some(value)) = (i.get("Item1").and_then(mao_net::schema::Value::as_int), i.get("Item2").and_then(mao_net::schema::Value::as_int)) {
                            held.insert(stat as u32, value);
                            if stat == 194 {
                                self.in_play.insert(m.identity.1, value != 0);
                            }
                        }
                    }
                    // (a thing's `AnimPlay` or `AnimPos` told: its model plays from now, `prop_anim_time`)
                    if self.props.contains_key(&m.identity.1) {
                        let told = |key: i64| items.iter().filter(|i| i.get("Item1").and_then(mao_net::schema::Value::as_int) == Some(key)).filter_map(|i| i.get("Item2")?.as_int()).next_back().map(|v| v as u32);
                        let (play, pos) = (told(501), told(500));
                        if play.is_some() || pos.is_some() {
                            let old = self.prop_anim.get(&m.identity.1).copied().unwrap_or((0, 0, Instant::now()));
                            self.prop_anim.insert(m.identity.1, (play.unwrap_or(old.0), pos.unwrap_or(old.1), Instant::now()));
                        }
                    }
                    // (the `Fatness` stat set: the body is asked for again at that build, FUN_1006288f → FUN_1003e464)
                    let fatness = items.iter().filter(|i| i.get("Item1").and_then(mao_net::schema::Value::as_int) == Some(47)).filter_map(|i| i.get("Item2")?.as_int()).next_back();
                    if let (Some(fatness), Some(info)) = (fatness, self.infos.get_mut(&m.identity.1)) {
                        info.fatness = fatness as u8;
                    }
                    let health = items.iter().filter(|i| i.get("Item1").and_then(mao_net::schema::Value::as_int) == Some(27)).filter_map(|i| i.get("Item2")?.as_int()).next_back();
                    if let Some(hp) = health {
                        let id = m.identity.1;
                        if let Some(old) = self.last_hp.insert(id, hp) {
                            let change = (hp - old).min(0);
                            if let Some(line) = crate::feedback::health(self.who(id), crate::feedback::Who::Unknown, change, 0, None) {
                                self.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::Combat, line));
                                let event = crate::feedback::health_event(self.who(id), crate::feedback::Who::Unknown, change, false);
                                self.combat_text(id, event, change);
                            }
                        }
                        if let Some(entry) = self.health.get_mut(&id) {
                            entry.0 = hp;
                        }
                    }
                }
            }
        }
    }

    /// A stat of the character changed.
    fn own_stat_changed(&mut self, m: &Message) {
        if m.kind == 0x2b333d6e && m.identity.1 == self.own {
            if let Ok(p) = mao_net::schema::Schema::global().parse_n3(m.kind, &m.data) {
                // (FUN_100a2006 tells the change of the health, experience, alien experience and shadowknowledge from the value
                // held; a stat not held yet has no change to tell. The message's stats are a map gone through by number, so
                // the lines come in that order: health 27, alien experience 40, experience 52, shadowknowledge 573.)
                let before: Vec<(u32, Option<i64>)> = [27u32, 40, 52, 573].iter().map(|&s| (s, self.stats.get(&s).copied())).collect();
                // (and an alien level told above the one held, stat 169, adds the held stat 178 to the alien experience's
                // change: the experience the level took, which the new value starts again from)
                let told_level = match p.value.get("Stats") {
                    Some(mao_net::schema::Value::List(items)) => items.iter().filter_map(|i| Some((i.get("Item1")?.as_int()?, i.get("Item2")?.as_int()?))).find(|t| t.0 == 169).map(|t| t.1),
                    _ => None,
                };
                let alien_extra = alien_level_extra(self.stats.get(&169).copied(), told_level, self.stats.get(&178).copied());
                // (MAO_COMBAT_LOG: the stats told of the character, but its health and nano)
                if std::env::var_os("MAO_COMBAT_LOG").is_some() {
                    if let Some(mao_net::schema::Value::List(items)) = p.value.get("Stats") {
                        let told: Vec<(i64, i64)> = items.iter().filter_map(|i| Some((i.get("Item1")?.as_int()?, i.get("Item2")?.as_int()?))).filter(|t| t.0 != 27 && t.0 != 214).collect();
                        if !told.is_empty() {
                            eprintln!("own stats told: {told:?}");
                        }
                    }
                }
                self.read_stats(p.value.get("Stats"));
                for (stat, old) in before {
                    let (Some(old), Some(&new)) = (old, self.stats.get(&stat)) else { continue };
                    let change = new - old + if stat == 40 { alien_extra } else { 0 };
                    if let Some(line) = crate::feedback::own_stat(stat, change) {
                        self.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::Combat, line));
                        if let Some(event) = crate::feedback::own_stat_event(stat, change) {
                            self.combat_text(self.own, event, change);
                        }
                    }
                }
            }
        }
    }

    /// The way a character faces as it is announced.
    fn facing_announced(&mut self, m: &Message) {
        if let Some(q) = m.rotation() {
            self.rotations.insert(m.identity.1, q);
        }
    }

    /// A character or a creature announced.
    fn character_announced(&mut self, m: &Message) {
        if let Some(info) = m.entity_info() {
            // (kept for a screenshot's notes: `shotnotes`)
            crate::shotnotes::set(
                m.identity.1,
                &info.name,
                format!("kind {:#x} flags {:#x} flags2 {:#x} breed {} sex {} side {} template {:?} scale {:?} at {:.1?} textures {:?} clothes {:?} meshes {:x?}", m.kind, info.flags, info.flags2, info.breed, info.sex, info.side, info.template.map(|t| format!("{t:#x}")), info.scale, info.position, info.textures, info.clothes, info.meshes),
                &m.data,
            );
            // (MAO_LOOKS=<part of a name>, or `*` for all: what the update says of the character's look, with its bytes)
            if let Ok(wanted) = std::env::var("MAO_LOOKS") {
                if wanted == "*" || info.name.to_lowercase().contains(&wanted.to_lowercase()) {
                    eprintln!("look: {:#x} {:?} kind {:#x} flags {:#x} flags2 {:#x} breed {} sex {} side {} template {:?} scale {:?} textures {:?} clothes {:?} meshes {:x?}", m.identity.1, info.name, m.kind, info.flags, info.flags2, info.breed, info.sex, info.side, info.template.map(|t| format!("{t:#x}")), info.scale, info.textures, info.clothes, info.meshes);
                    if wanted != "*" {
                        eprintln!("look bytes: {}", m.data.iter().map(|b| format!("{b:02x}")).collect::<String>());
                    }
                }
            }
            // (MAO_COMBAT_LOG: a creature whose update gives the client no template and no humanoid body, with its bytes)
            if info.template.is_none() && !info.is_humanoid() && std::env::var_os("MAO_COMBAT_LOG").is_some() {
                eprintln!("no template: {:#x} {:?} flags {:#x} breed {} kind {:#x}: {}", m.identity.1, info.name, info.flags, info.breed, m.kind, m.data.iter().map(|b| format!("{b:02x}")).collect::<String>());
            }
            // (the meshes the full update lists are worn from the start: hair, shoulder pads, what is on the back; an
            // appearance update replaces the list)
            if !info.meshes.is_empty() {
                self.equipment.insert(m.identity.1, info.meshes.clone());
            }
            // (the full update's flag bit 21 sets the dynel flag 0x800, FUN_1007835c through vtable +0x18)
            if info.flags & 0x20_0000 != 0 {
                self.weapon_flag.insert(m.identity.1);
            }
            self.dead.remove(&m.identity.1);
            self.died_as.remove(&m.identity.1);
            match info.fighting {
                Some((_, target)) => {
                    self.fighting.insert(m.identity.1, target);
                }
                None => {
                    self.fighting.remove(&m.identity.1);
                }
            }
            // (a creature's health and maximum, as Gamecode's reader FUN_1007916d takes them: the pet window's bars)
            if let Some((health, max)) = info.health {
                self.health.insert(m.identity.1, (health as i64, max as i64));
            }
            // (another player's body and movement as the update has them, which the original takes whole at the
            // character's making: FUN_1007803b sets `MonsterData` and the `Scale` for a player too, and the vehicle
            // reads the movement mode straight into its status, FUN_1006f587, with no transition. A craft or a
            // polymorph's creature is its body from now, at its scale; mode 7 is flying, on a craft or on its own
            // body. Until 2026-11-18 another player's craft was not known at all, and its flight only from a spell
            // list. One's own update changes nothing, in the original either: its dynel is there already.)
            if info.is_player() && m.identity.1 != self.own {
                match info.monster.filter(|&template| template != 0) {
                    Some(template) => {
                        self.crafts.insert(m.identity.1, (template, info.scale.map_or(100, |s| (s as u32).max(20))));
                    }
                    None => {
                        self.crafts.remove(&m.identity.1);
                    }
                }
                match info.move_mode {
                    Some(7) => {
                        self.flying.insert(m.identity.1);
                    }
                    Some(_) => {
                        self.flying.remove(&m.identity.1);
                    }
                    None => {}
                }
            }
            // (walking or running, as announced)
            match info.move_mode {
                Some(2) => {
                    self.walk_modes.insert(m.identity.1, true);
                }
                Some(3) => {
                    self.walk_modes.insert(m.identity.1, false);
                }
                _ => {}
            }
            // (a creature announced on the ground, or no longer; a player too, since its mode is read: one announced
            // sitting sits, where it stood until 2026-11-18)
            match info.move_mode {
                Some(8) => {
                    self.grounded.insert(m.identity.1);
                }
                Some(_) => {
                    self.grounded.remove(&m.identity.1);
                }
                None => {}
            }
            // (one's own character comes in sitting after a logout by `/camp`, standing after a `/quit` or a lost
            // connection: the server's word, its movement mode, which the original's new dynel takes as it is. The
            // captures' logins: modes 8, 8 and 3. The play loop takes it as its own sitting, `own_seat`.)
            if m.identity.1 == self.own {
                if let Some(mode) = info.move_mode {
                    if mode != 8 {
                        self.seated.remove(&m.identity.1);
                        self.resting.remove(&m.identity.1);
                    }
                    self.own_woke = false;
                    self.own_seat = Some(mode == 8);
                }
            }
            let player = info.is_player();
            // (a player already moving as it is announced moves on from its announced status until its next movement
            // message: the announcement's vehicle block, FUN_1006f587, `OtherMove::announced`)
            if player && m.identity.1 != self.own {
                if let Some(status) = info.move_status {
                    self.others_move.entry(m.identity.1).or_default().announced(status);
                }
            }
            self.names.insert(m.identity.1, (info.name.clone(), player));
            // (a creature's level, its `Level` stat as FUN_1007835c sets it from the update: the tags' colour, `N3Msg_Consider`)
            if let Some(level) = info.level.filter(|&l| l > 0) {
                self.levels.insert(m.identity.1, level.min(255) as u8);
            }
            // (stat 194 is set only as the dynel is made: a full update again for one already here leaves it)
            self.in_play.entry(m.identity.1).or_insert(info.flags & 2 != 0);
            // (a tower built just now: the build effect of its type on it, FUN_1007835c. The sequence's own end was not
            // read: it is kept for `TOWER_BUILD_SECONDS`, past the last of its timed parts.)
            if let Some(effect) = mao_net::n3::tower_build_effect(info.tower_type.unwrap_or(0), info.tower_built) {
                self.spell_effects_made.push((m.identity.1, effect, Some(TOWER_BUILD_SECONDS)));
            }
            // (and so is +0x21d, from the update's last byte, FUN_1007835c)
            self.control.entry(m.identity.1).or_insert_with(|| crate::spelllist::Control::new(info.refuses));
            // (a player's organization, named in the update itself with the flags' bit 26: FUN_1007835c sets it as the
            // `OrgInfoPacket`'s handler does. Until 2027-01-02 it was read past, and only the few players the server
            // sends an `OrgInfoPacket` for had their organization under the name.)
            if let Some((_, name)) = &info.organization {
                if name.is_empty() {
                    self.orgs.remove(&m.identity.1);
                } else {
                    self.orgs.insert(m.identity.1, name.clone());
                }
            }
            self.infos.insert(m.identity.1, info);
            if m.identity.1 != self.own && crate::team::with(|t| team_mate(t, m.identity.1)) {
                self.team_seen.push(m.identity.1);
            }
        }
    }

    /// A character's movement message: its way of moving and its facing.
    fn moved(&mut self, m: &Message) {
        if let Some((kind, q, _)) = m.movement() {
            self.rotations.insert(m.identity.1, q);
            match kind {
                mao_net::n3::movement::SIT => {
                    self.seated.insert(m.identity.1);
                }
                // (the reports and the turns keep a seated character seated: the original's turn transitions, cases 9
                // to 0xe of FUN_1006cb58, leave the movement mode alone)
                mao_net::n3::movement::FULL | 9..=14 => {}
                _ => {
                    self.stand_up(m.identity.1);
                }
            }
            // (another movement mode, 0x17..0x1d, or leaving the sneak mode, 0x24, ends the sneaking)
            if matches!(kind, 0x17..=0x1d | 0x24) && kind != 0x1c {
                self.sneaking.remove(&m.identity.1);
            } else if kind == 0x1c {
                self.sneaking.insert(m.identity.1);
            }
            if m.identity.1 != self.own {
                match kind {
                    mao_net::n3::movement::WALK_MODE => {
                        self.walk_modes.insert(m.identity.1, true);
                    }
                    mao_net::n3::movement::RUN_MODE => {
                        self.walk_modes.insert(m.identity.1, false);
                    }
                    mao_net::n3::movement::SWIM_MODE => {
                        self.swimming.insert(m.identity.1);
                    }
                    mao_net::n3::movement::LEAVE_SWIM => {
                        self.swimming.remove(&m.identity.1);
                    }
                    // (the strafes, for their animation)
                    mao_net::n3::movement::STRAFE_LEFT_START => {
                        self.strafing.insert(m.identity.1, -1);
                    }
                    mao_net::n3::movement::STRAFE_RIGHT_START => {
                        self.strafing.insert(m.identity.1, 1);
                    }
                    mao_net::n3::movement::STRAFE_LEFT_STOP | mao_net::n3::movement::STRAFE_RIGHT_STOP => {
                        self.strafing.remove(&m.identity.1);
                    }
                    _ => {}
                }
            }
            if kind == mao_net::n3::movement::JUMP {
                self.jumped.insert(m.identity.1, Instant::now());
            }
        }
    }

    /// Where a character stands, from its announcement or its movement message.
    fn stands(&mut self, m: &Message) {
        let position = m.position().or_else(|| m.movement().map(|(_, _, p)| p));
        // (a place that is no place of this world is not taken: some message read as carrying one gave numbers like 6e-39,
        // an integer's bytes, and the creature stood at the world's corner, unseen; `MAO_COMBAT_LOG=1` names the message)
        let position = position.filter(|p| {
            let sane = p.iter().all(|v| v.is_finite() && v.abs() < 1.0e6 && (*v == 0.0 || v.abs() > 1.0e-12));
            if !sane && std::env::var_os("MAO_COMBAT_LOG").is_some() {
                eprintln!("combat: message {:#x} of {:#x} carries no sane place: {p:?}", m.kind, m.identity.1);
            }
            sane
        });
        if let Some((mao_net::n3::movement::FULL, _, p)) = m.movement().filter(|_| m.identity.1 == self.own) {
            self.own_report = Some(p);
        }
        if m.identity.1 == self.own && position.is_some() && std::env::var("MAO_TRACE").is_ok_and(|v| v == "1") {
            eprintln!("own place from the server: {:#x} {:?} (movement {:?})", m.kind, position, m.movement().map(|x| x.0));
        }
        // (another character's movement message: its transition, and the drawn place left where it was to catch up with
        // the new one, as the original's CharDCMove handler does: `OtherMove`, `reconcile`)
        if let (Some((kind, _, _)), Some(p), true) = (m.movement(), position, m.identity.1 != self.own) {
            let id = m.identity.1;
            if let Some(&(at, _)) = self.entities.get(&id) {
                let drawn = self.drawn.get(&id).copied().unwrap_or(at);
                self.drawn.insert(id, drawn);
            }
            self.others_move.entry(id).or_default().heard(kind, p, Instant::now());
        }
        if let Some(p) = position {
            let e = self.entities.entry(m.identity.1).or_insert((p, 0));
            let moved = ((e.0[0] - p[0]).powi(2) + (e.0[2] - p[2]).powi(2)).sqrt();
            if moved > 0.05 {
                self.last_move.insert(m.identity.1, Instant::now());
                // (moving against the facing is backing: the run-back and walk-back animations)
                if let Some(q) = self.rotations.get(&m.identity.1) {
                    let h = 2.0 * q[1].atan2(q[3]);
                    let along = (p[0] - e.0[0]) * h.sin() + (p[2] - e.0[2]) * h.cos();
                    self.backing.insert(m.identity.1, along < -0.3 * moved);
                }
                if let Some(before) = self.last_seen.get(&m.identity.1) {
                    let speed = moved / before.elapsed().as_secs_f32().max(0.05);
                    let old = self.speeds.get(&m.identity.1).copied().unwrap_or(speed);
                    self.speeds.insert(m.identity.1, 0.6 * old + 0.4 * speed);
                }
            }
            self.last_seen.insert(m.identity.1, Instant::now());
            e.0 = p;
            e.1 += 1;
        }
    }
}
