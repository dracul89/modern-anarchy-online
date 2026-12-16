//! The target: by the keys and by the mouse.

use super::*;

impl Play {
    /// Targeting: Tab and friends step through the nearby ones, nearest first; F attacks.
    pub(super) fn target_keys(&mut self, keys: &Input) {
        for (slot, count) in keys.commands.iter().enumerate() {
            let presses = count.wrapping_sub(self.seen.commands[slot]);
            self.seen.commands[slot] = *count;
            if presses == 0 {
                continue;
            }
            // (dead: no attack and no use. The original's interface is told of the death, `DeadMessage`, and of the
            // life again, `AliveMessage`; the server went on taking a dead character's attacks in the live run of
            // 2026-11-11, which the original's player cannot send)
            if self.state.own_dead && matches!(slot, 4 | 6) {
                continue;
            }
            if slot == 6 {
                // E: use the target (talk to it, open it).
                // (nothing targeted: nothing happens and nothing is said)
                if let Some(t) = self.target {
                    self.uses += 1;
                    let (kind, t) = self.state.used(self.state.types.get(&t).copied().unwrap_or(n3::CHARACTER), t);
                    if std::env::var_os("MAO_COMBAT_LOG").is_some() {
                        let there = self.state.objects.get(&t).copied().or_else(|| self.state.entities.get(&t).map(|e| e.0));
                        eprintln!("combat: use ({kind:#x}, {t:#x}) at {there:?}, {:?} m away", there.map(|p| ((p[0] - self.position[0]).powi(2) + (p[1] - self.position[1]).powi(2) + (p[2] - self.position[2]).powi(2)).sqrt()));
                    }
                    // (an NPC is talked to: `KnubotOpenChatWindow`, as aosharp opens a conversation)
                    if kind == n3::CHARACTER && t != self.own && self.state.infos.get(&t).is_some_and(|i| !i.is_player()) {
                        let _ = self.connection.send(&n3::npc_chat_open(self.own, (kind, t)));
                    } else {
                        let _ = self.connection.send(&n3::use_object(self.own, self.uses, (kind, t)));
                    }
                    self.state.door_used(t);
                    self.state.opened_by_use(&self.db, kind, t);
                }
                continue;
            }
            // (a flyer cannot sit: the Sit/Stand action is among those fly mode marks unusable, `actions::fly_refuses`)
            if slot == 5 && self.state.own_flying {
                self.pending.messages.push(crate::feedback::plain("Feedback_ActionIsNotAvailable"));
                continue;
            }
            if slot == 5 {
                // X: sit down on the ground (`SwitchToSit`; a fight of one's own stops first), or stand up.
                // `N3Msg_SitToggle` (0x10028fcb) sits by the movement but stands by asking: in the sit mode (8),
                // sleeping or lounging (`WaitState` 0xf, 0x10) it sends `CharacterAction` 0x57, and the character
                // gets up (sits up, from sleeping or lounging) when the server's 0x57 comes back (`own_seat`). A
                // `/camp` under way is given up by the server (its 0x7a after the 0x57: the 2026-10-31 capture), not
                // by the client. Until 2026-12-05 this client sent the movement `LeaveSit` (0x25), which the original
                // never sends (none in the captures, against 16 sits and their 0x57s), and stood up at once.
                if self.sitting {
                    let _ = self.connection.send(&n3::action(self.own, n3::STAND));
                } else {
                    // (`N3Msg_StopAttack` sends nothing for a held character, +0x21d)
                    if self.state.fighting.contains_key(&self.own) && !self.state.own_held() {
                        let _ = self.connection.send(&n3::stop_fight(self.own));
                    }
                    self.sitting = true;
                    self.send_move(n3::movement::SIT);
                    self.state.seated.insert(self.own);
                }
                continue;
            }
            if slot == 4 {
                // The attack key (`N3Msg_DefaultAttack(selection, false)`): stop a fight, else attack the selection.
                let kind = self.state.attack_target(self.target);
                let pending = self.attack_sent.is_some_and(|t| t.elapsed() < Duration::from_secs(3));
                let decision = crate::combat::default_attack(self.state.fighting.get(&self.own).copied(), self.state.fighting.contains_key(&self.own), false, self.state.attacker(), pending, self.target, kind);
                if std::env::var_os("MAO_COMBAT_LOG").is_some() {
                    let there = self.target.and_then(|t| self.state.entities.get(&t).map(|e| e.0));
                    let distance = there.map(|p| ((p[0] - self.position[0]).powi(2) + (p[2] - self.position[2]).powi(2)).sqrt());
                    eprintln!("combat: attack key: target {target:?} {kind:?}, fighting {:?}, pending {pending} -> {decision:?}; own at {position:?}, target at {there:?}, {distance:?} m", self.state.fighting.get(&self.own), target = self.target, position = self.position);
                }
                if decision.stop {
                    let _ = self.connection.send(&n3::stop_fight(self.own));
                }
                if let Some((t, flag)) = decision.start {
                    crate::tips::trigger("OnStartingAttack", "");
                    let _ = self.connection.send(&n3::attack_flagged(self.own, t, flag));
                    self.attack_sent = Some(Instant::now());
                }
                self.pending.messages.extend(self.state.attack_lines(self.target, &decision));
                continue;
            }
            // Tab and friends (`N3Msg_GetCloseTarget`): the next character of the kind, by distance past the target's
            // (the living ones; a side the same as one's own is a friend's, and so is a team or raid member and one's pet)
            let list: Vec<crate::combat::Candidate> = self.state
                .infos
                .iter()
                .filter(|(id, _)| **id != self.own && !self.state.dead.contains_key(id) && self.state.in_play(**id))
                .filter_map(|(id, i)| {
                    Some(crate::combat::Candidate { id: *id, position: self.state.entities.get(id)?.0, side: i.side, mate: self.state.close_target_mate(*id, i.is_player()) })
                })
                .collect();
            // Only those in sight (`TargetSelector_t`, FUN_10025d12): the playfield as the special attack's line of
            // sight asks it (`camera::playfield_line_of_sight`).
            let known = list.len();
            let list = {
                let sight_terrain = self.land.terrain.clone().map(|t| (t, self.motion.offset));
                let sight_ground = self.land.zones.clone().map(|z| crate::vehicle::Ground { zones: z, terrain: self.land.terrain.clone().map(|t| {
                    let s = t.height_scale;
                    (t, s)
                }), offset: self.motion.offset });
                let sight = |a: [f32; 3], b: [f32; 3]| crate::camera::playfield_line_of_sight(sight_ground.as_ref(), sight_terrain.as_ref(), Some(&*self.land.collision), self.rooms.interior.as_deref(), &self.rooms.shown, None, a, b);
                crate::combat::in_sight(self.position, self.target, list, &sight)
            };
            let own_side = self.state.stats.get(&33).copied().unwrap_or(0) as u8;
            if std::env::var_os("MAO_COMBAT_LOG").is_some() {
                eprintln!("combat: command {slot}: count {count}, {presses} presses");
            }
            let picked = crate::combat::close_target(self.position, own_side, self.target, &list, slot % 2 == 0, slot >= 2);
            if std::env::var_os("MAO_COMBAT_LOG").is_some() {
                eprintln!("combat: tab key {slot}: own side {own_side}, {} characters in sight of {known}, from {target:?} to {picked:?} {:?}", list.len(), picked.and_then(|p| self.state.names.get(&p).map(|n| n.0.clone())), target = self.target);
            }
            let Some(id) = picked else { continue };
            self.target = Some(id);
            // Objects are targeted here only: the server's select names characters and creatures.
            if !self.state.objects.contains_key(&id) {
                let _ = self.connection.send(&n3::select_target(self.own, id));
                let _ = self.connection.send(&n3::set_target(self.own, id));
                let _ = self.connection.send(&n3::info_request(self.own, id));
            }
        }
    }

    /// A click on something in the world selects it; a double click uses it.
    pub(super) fn pick(&mut self, keys: &Input) {
        if keys.pick.0 != self.seen.pick {
            self.seen.pick = keys.pick.0;
            let (_, kind, id, deed) = keys.pick;
            // (a right click, a double click and a Shift + click leave the target as it is: `picking::Deed`)
            if deed.selects() {
                self.target = Some(id);
            }
            // (a table dynel's instance can be another's too: the kind picked is the one meant)
            self.state.types.insert(id, kind);
            if let Some(d) = self.state.table.iter().find(|d| d.0 == kind && d.1 == id) {
                let name = if d.4.is_empty() { format!("Terminal {:x}", id & 0xffff) } else { d.4.clone() };
                self.state.names.insert(id, (name, false));
            }
            if deed.selects() && kind == n3::CHARACTER {
                let _ = self.connection.send(&n3::select_target(self.own, id));
                let _ = self.connection.send(&n3::set_target(self.own, id));
                let _ = self.connection.send(&n3::info_request(self.own, id));
            }
            // (the tips of selecting: a player, a creature or NPC by its name, anything else by its name)
            if deed.selects() && id != self.own {
                let name = self.state.names.get(&id).map(|n| n.0.clone()).unwrap_or_default();
                match kind {
                    n3::CHARACTER if self.state.infos.get(&id).is_some_and(|i| i.is_player()) => crate::tips::trigger("OnSelectingPlayer", &name),
                    n3::CHARACTER => crate::tips::trigger("OnSelectingNPC", &name),
                    _ => crate::tips::trigger("OnSelecting", &name),
                }
            }
            // (Shift + click, FUN_1002cfac: the page of what was clicked, `charid://` for a character and `itemid://` for
            // anything else; a built-in object's by its template, as `/inspect` shows one)
            if deed == crate::picking::Deed::Info {
                match self.state.table.iter().find(|d| d.0 == kind && d.1 == id) {
                    Some(d) => self.state.info_urls.push(format!("itemref://{0}/{0}/1", d.3)),
                    None if kind == n3::CHARACTER => {
                        self.state.inspecting = Some(id);
                        let _ = self.connection.send(&n3::info_request(self.own, id));
                    }
                    None => {
                        let name = self.state.names.get(&id).map_or_else(|| "Object".to_string(), |n| n.0.clone());
                        self.state.info_urls.push(format!("text://<font color=#ffffff>{name}</font>"));
                    }
                }
            }
            // (Ctrl + click on a character: `N3Msg_SwitchTarget`)
            if deed == crate::picking::Deed::Switch {
                let aim = self.state.attack_target(Some(id));
                let pending = self.attack_sent.is_some_and(|t| t.elapsed() < Duration::from_secs(3));
                let decision = crate::combat::default_attack(self.state.fighting.get(&self.own).copied(), self.state.fighting.contains_key(&self.own), true, self.state.attacker(), pending, Some(id), aim);
                if decision.stop {
                    let _ = self.connection.send(&n3::stop_fight(self.own));
                }
                if let Some((t, flag)) = decision.start {
                    crate::tips::trigger("OnStartingAttack", "");
                    let _ = self.connection.send(&n3::attack_flagged(self.own, t, flag));
                    self.attack_sent = Some(Instant::now());
                }
                self.pending.messages.extend(self.state.attack_lines(Some(id), &decision));
            }
            let can = self.state.table.iter().find(|d| d.0 == kind && d.1 == id).and_then(|d| template_stat(d.3, 30));
            if crate::picking::uses(deed, kind == n3::CHARACTER, id == self.own, can) {
                self.uses += 1;
                // (the original reports where it stands with every use, a heading update: the server checks a
                // terminal's reach against it)
                self.send_move(movement::HEADING);
                let table_id = id;
                let (kind, id) = self.state.used(self.state.types.get(&id).copied().unwrap_or(n3::CHARACTER), id);
                // (a team's mission terminal used by someone in no team: an error box, and the terminal is not used,
                // Gamecode FUN_10086b3e)
                let refused = (kind == 0xdac1).then(|| crate::mission::use_refused(self.state.mission_kinds.get(&table_id).copied(), crate::team::with(|t| !t.members.is_empty()))).flatten();
                if let Some(text) = &refused {
                    crate::chrome::alert(text.clone());
                } else if kind == n3::CHARACTER && id != self.own && self.state.infos.get(&id).is_some_and(|i| !i.is_player()) {
                    let _ = self.connection.send(&n3::npc_chat_open(self.own, (kind, id)));
                } else if kind == n3::CHARACTER && id != self.own && self.state.infos.get(&id).is_some_and(|i| i.is_player()) && !self.state.fighting.contains_key(&self.own) {
                    // (another player: the default action on them is a trade, `N3Msg_DefaultActionOnDynel` ->
                    // `N3Msg_TradeStart`, an Open naming them; the server echoes it. Not when the two bodies are
                    // more than 5 m apart: FUN_1005a1e7, told `Feedback_TargetOutsideRangeForTrade`)
                    let mut sphere_of = |who: u32, scale: f32| {
                        self.characters.as_mut().zip(self.state.infos.get(&who)).and_then(|(c, i)| {
                            (c.build, c.robe) = (self.state.fatness(who), i.robe.unwrap_or(0) as i32);
                            c.ensure_body(i.breed, i.sex);
                            let packed = c.bodies.get(&(i.breed, i.sex, c.build, c.robe))?.as_ref()?.0.colour;
                            Some(crate::hazards::body_sphere(packed, scale))
                        })
                    };
                    let own_sphere = sphere_of(self.own, self.state.stats.get(&360).map_or(1.0, |&s| s as f32 / 100.0)).unwrap_or(NO_MESH_SPHERE);
                    let their_sphere = sphere_of(id, 1.0).unwrap_or(NO_MESH_SPHERE);
                    // (in a dungeon, two rooms apart, through an open door only: FUN_1005a1e7's `PosToRoom`,
                    // `FindDoorIDFromRoomLink` and `IsDoorOpenBetweenRooms`)
                    let now = Instant::now();
                    let open = |n: u8| self.state.doors_open.get(&n).is_some_and(|until| *until > now);
                    // (`PosToRoom` of the two spheres' centres)
                    let rooms_join = |at: [f32; 3]| {
                        let (own_centre, centre) = ([self.position[0], self.position[1] + own_sphere.0, self.position[2]], [at[0], at[1] + their_sphere.0, at[2]]);
                        self.rooms.interior.as_ref().is_none_or(|i| self.rooms.state.rooms_reach(i, own_centre, centre, &open))
                    };
                    if self.state.position_of(id).is_some_and(|at| !trade_in_reach(self.position, own_sphere, at, their_sphere) || !rooms_join(at)) {
                        self.state.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, crate::feedback::plain("Feedback_TargetOutsideRangeForTrade")));
                    } else {
                        let _ = self.connection.send(&n3::trade(self.own, 0, [n3::CHARACTER, id, 0, 0]));
                    }
                } else {
                    let _ = self.connection.send(&n3::use_object(self.own, self.uses, (kind, id)));
                }
                self.state.door_used(id);
                // (a mail terminal opens the mail window on the inbox, as its own button does; a mission booth the
                // mission window, which is the client's own: the server only echoes the use)
                if kind == 0xc773 {
                    self.inbox_due = Some(Instant::now() + Duration::from_millis(900));
                    self.state.open_windows.push("mail");
                }
                if kind == 0xdac1 && refused.is_none() {
                    // (by its table id, which the request finds it by)
                    self.mission.booth = Some(table_id);
                    self.state.open_windows.push("missionselection");
                }
                self.state.opened_by_use(&self.db, kind, id);
            }
        }
    }
}
