//! What the player does, and what the windows and the typed lines ask for.

use super::*;

impl Play {
    /// What the player's input is now, less what the character's state does not let it do.
    pub(super) fn player_input(&mut self) -> Input {
        // (Bounded: the newest state is what counts, and a flood of them must not starve the connection.)
        for _ in 0..256 {
            match self.from_window.input.try_recv() {
                Ok(k) => self.raw = k,
                Err(_) => break,
            }
        }
        let mut keys = self.raw;
        // (while the mouse steers, the turn keys step sideways: `N3Msg_MovementChanged` 0x10018bc4 makes 12 a 7, 9 a
        // 5 and their stops 8 and 6 while its mouse-look flag is up)
        if keys.looking && keys.turn != 0 {
            keys.strafe = (keys.strafe + keys.turn).clamp(-1, 1);
            keys.turn = 0;
        }
        // (dead: no moving, as the original clears its movement input mode, until health comes back or a playfield is entered)
        if self.state.own_dead && self.state.stats.get(&27).is_some_and(|&h| h > self.state.dead_health.max(0)) {
            self.state.own_dead = false;
            self.state.dead.remove(&self.own);
            crate::whiteout::clear();
        }
        // (the death's course: the white once the death has played out, and three seconds on the word to the server,
        // which sets the character down where it comes back to life)
        // (dead, the original takes no input at all: `INPUT_STOPPED`)
        INPUT_STOPPED.store(self.state.own_dead, std::sync::atomic::Ordering::Relaxed);
        match self.own_death.step(self.state.own_dead, self.characters.as_ref().and_then(|c| c.death_played(self.own)), Instant::now()) {
            DeathStep::Whiten => crate::whiteout::begin(),
            DeathStep::Tell => {
                eprintln!("[{:7.2}] the death has played out: telling the server (action 0x98)", self.clock.elapsed().as_secs_f32());
                let _ = self.connection.send(&n3::action(self.own, n3::DIE));
            }
            DeathStep::Nothing => {}
        }
        // (the playfield stopped for a zoning: the character stands still until the playfield message, as the original
        // stays stopped (StopPlayfield, no timer); until 2026-11-19 the client let it go after 30 s)
        // (stunned by a spell list: no movement action is started and the mouse does not turn the character while neither
        // state flag 2 nor 4 is set, FUN_1006bd94 and `N3Msg_MouseMovement`)
        self.state.tick_spells();
        if self.state.own_dead || self.state.playfield_stopped.is_some() || self.state.own_stunned() {
            (keys.forward, keys.back, keys.jump, keys.turn, keys.strafe, keys.face) = (false, false, false, 0, 0, None);
            self.travel.goto = None;
        }
        // (dead: nobody is followed either; the attack and use keys do nothing, below)
        if self.state.own_dead {
            self.travel.following = None;
        }
        keys
    }

    /// What the windows ask for.
    pub(super) fn window_commands(&mut self) {
        self.tell_team_and_pets();
        // The tradeskill window's source, target and Build (`CharacterAction` 0xdc, 0xdd, 0xde).
        // The research window's request (`3115534d`) and its sliders' and goals' `SetStat`s (263 to 266).
        for command in crate::research::take_commands() {
            let _ = match command {
                crate::research::Command::Request => self.connection.send(&n3::research_request(self.own)),
                crate::research::Command::SetStat(stat, value) => self.connection.send(&n3::set_stat(self.own, stat, value)),
            };
        }
        // The laser target window, the battlestation's view and the tower build menu (`mao_net::notum`).
        for command in crate::laser::take_commands() {
            eprintln!("notum: laser target {command:?}");
            let own_identity = (n3::CHARACTER, self.own);
            let _ = match command {
                crate::laser::Command::Refresh => self.connection.send(&n3::character_action(self.own, mao_net::notum::REFRESH_LASER_TAGS, own_identity, (0, 0))),
                crate::laser::Command::Attack(airstrike, tag) => {
                    self.connection.send(&n3::character_action(self.own, if airstrike { mao_net::notum::AIRSTRIKE } else { mao_net::notum::ORBITAL_ATTACK }, own_identity, (mao_net::notum::LASER_TAG, tag)))
                }
            };
        }
        for command in crate::battlestation::take_commands() {
            eprintln!("notum: battlestation {command:?}");
            let _ = match command {
                crate::battlestation::Command::Points => self.connection.send(&n3::character_action(self.own, mao_net::notum::POINT_LOCATIONS, (n3::CHARACTER, self.own), (0, 0))),
                crate::battlestation::Command::Accept(identity) => self.connection.send(&mao_net::notum::accept(self.own, identity)),
                crate::battlestation::Command::Leave => self.connection.send(&mao_net::notum::leave(self.own)),
                // (going away on a battlestation leaves the battle, `SetAFK` 0x10087669)
                crate::battlestation::Command::Away if crate::combat::battlestation(self.state.playfield) => self.connection.send(&mao_net::notum::leave(self.own)),
                crate::battlestation::Command::Away => Ok(()),
            };
        }
        for check in crate::towerbuild::take_checks() {
            eprintln!("notum: checklist asked for {check:?}");
            let _ = self.connection.send(&n3::character_action(self.own, mao_net::notum::REQUEST_CHECKLIST, (check.low, check.high), (check.quality, 0)));
        }
        // The vehicles window's request for the global research and its orders (`SpawnMech`).
        for command in crate::vehicles::take_commands() {
            eprintln!("vehicles: {command:?}");
            let _ = match command {
                crate::vehicles::Command::Research => self.connection.send(&n3::research_request(self.own)),
                crate::vehicles::Command::Spawn(vehicle) => self.connection.send(&n3::spawn_mech(self.own, vehicle)),
            };
        }
        for command in crate::tradeskill::take_commands() {
            let item = |place: Option<u32>| place.map_or((0, 0), |p| (0x68, p));
            let _ = match command {
                crate::tradeskill::Command::Source(place) => self.connection.send(&n3::tradeskill(self.own, 0xdc, (0, 0), item(place))),
                crate::tradeskill::Command::Target(place) => self.connection.send(&n3::tradeskill(self.own, 0xdd, (0, 0), item(place))),
                crate::tradeskill::Command::Build(ql) => self.connection.send(&n3::tradeskill(self.own, 0xde, (0, ql.max(0) as u32), (0, 0))),
            };
        }
        for (pet, command, text) in crate::pets::take_commands() {
            if !text.is_empty() {
                eprintln!("[{:6.1}] pet {:x}: command {command} {text:?}", self.clock.elapsed().as_secs_f32(), pet.1);
            }
            let _ = self.connection.send(&n3::pet_command_full(self.own, 0, command, 0, &[pet], self.state.pet_is_tower(pet.1), &text));
        }
        // (`/pet`, Gamecode FUN_1003fe10 and FUN_100542ad: with no pet the game's line and nothing sent; else the pets
        // named, `pets_named`, the command, its value and its text, the first word 1 as the typed line's)
        for line in std::mem::take(&mut *PET_LINES.lock().unwrap_or_else(|e| e.into_inner())) {
            if self.state.pets.is_empty() {
                self.state.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, crate::feedback::plain("Feedback_YouHaveNoPet")));
                continue;
            }
            if let Some(pets) = self.state.pets_named(&line.names, self.target, line.command) {
                eprintln!("[{:6.1}] pet command {} ({}) to {pets:x?} {:?}", self.clock.elapsed().as_secs_f32(), line.command, line.value, line.text);
                let _ = self.connection.send(&n3::pet_command_full(self.own, 1, line.command, line.value, &pets, false, &line.text));
            }
        }
        for rest in std::mem::take(&mut *TOWER_LINES.lock().unwrap_or_else(|e| e.into_inner())) {
            let tower_selected = self.target.is_some_and(|t| self.state.is_tower(t));
            match tower_step(&rest, tower_selected, !self.state.pets.is_empty()) {
                TowerStep::Server(text) => {
                    let at = self.target.map_or((0, 0), |t| (self.state.types.get(&t).copied().unwrap_or(n3::CHARACTER), t));
                    eprintln!("[{:6.1}] server command {text:?}", self.clock.elapsed().as_secs_f32());
                    let _ = self.connection.send(&n3::server_command(self.own, 0, at, text));
                }
                TowerStep::Say(name) => self.state.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, crate::feedback::plain(name))),
                TowerStep::Command(line) => {
                    if let Some(pets) = self.state.pets_named(&line.names, self.target, line.command) {
                        eprintln!("[{:6.1}] tower command {} ({}) to {pets:x?} {:?}", self.clock.elapsed().as_secs_f32(), line.command, line.value, line.text);
                        let _ = self.connection.send(&n3::pet_command_full(self.own, 1, line.command, line.value, &pets, true, &line.text));
                    }
                }
            }
        }
        // The team window's answers.
        // (the server tells the other members' health and nano, `TeamMemberInfo`; none came for oneself in the live
        // team of 2026-11-10, so one's own bars are filled from the character's own stats: this client's reading, the
        // original's member view was not read for it)
        crate::team::with(|t| {
            t.own = self.own;
            if let Some(me) = t.members.iter_mut().find(|m| m.id == self.own) {
                let stat = |k: u32| self.state.stats.get(&k).copied().unwrap_or(0);
                (me.health, me.nano) = ((stat(27), stat(1)), (stat(214), stat(221)));
            }
        });
        // (`/inspect <number>`, the info page's "Inspect Equipment": what that character wears is asked for)
        for who in crate::charinfo::take_equipment_asks() {
            let _ = self.connection.send(&n3::inspect_request(self.own, who));
        }
        self.team_commands();
        // Skills raised in the Skills window.
        for raises in crate::skills::take_raises() {
            if !raises.is_empty() {
                let _ = self.connection.send(&n3::raise_skills(self.own, &raises));
            }
        }
        // A skill reset confirmed there (or all of them: 0).
        for stat in crate::skills::take_resets() {
            eprintln!("[{:6.1}] skill reset {stat}", self.clock.elapsed().as_secs_f32());
            let _ = self.connection.send(&n3::reset_skill(self.own, stat));
        }
    }

    /// The team and the pets, for their windows.
    pub(super) fn tell_team_and_pets(&mut self) {
        // Vicinity speech: a text message to the server, at the current target (a character's; none for an object or nobody).
        // The pet window: the pets as they are now, and its buttons' commands to one pet (`N3Msg_SendPetCommand`).
        // (the team's and the raid's members that are here, for the corpse's Looter menu)
        crate::team::set_present(crate::team::with(|t| t.members.iter().chain(t.others.iter().flatten()).map(|m| m.id).filter(|id| *id == self.own || self.state.entities.contains_key(id)).collect()));
        // (and how far each is, for the healer window)
        if let Some(&(at, _)) = self.state.entities.get(&self.own) {
            let far = |p: [f32; 3]| ((p[0] - at[0]).powi(2) + (p[1] - at[1]).powi(2) + (p[2] - at[2]).powi(2)).sqrt();
            crate::healer::set_distances(crate::team::with(|t| t.members.iter().chain(t.others.iter().flatten()).filter_map(|m| self.state.entities.get(&m.id).map(|e| (m.id, far(e.0)))).collect()));
        }
        // (and what runs on each that is in sight, for the buff watch: a character's programs are known while it is seen)
        crate::buffwatch::set_team(crate::team::with(|t| {
            t.members.iter().chain(t.others.iter().flatten()).filter(|m| m.id != self.own && self.state.entities.contains_key(&m.id)).map(|m| (m.id, self.state.nanos_on(m.id).into_iter().map(|n| n.0).collect())).collect()
        }));
        let pet_nanos = self.state.pet_nanos();
        crate::pets::set(self.state.pets.values().map(|&pet| crate::pets::Pet {
            id: pet,
            name: self.state.names.get(&pet.1).map(|n| n.0.clone()).unwrap_or_default(),
            health: self.state.health.get(&pet.1).copied().unwrap_or((0, 0)),
            in_play: self.state.entities.contains_key(&pet.1),
            selected: self.target == Some(pet.1),
            family: self.state.infos.get(&pet.1).and_then(|i| i.family),
            pet_type: self.state.infos.get(&pet.1).and_then(|i| i.pet_type),
            flash: self.state.pet_flashes.get(&pet.1).map_or(-1, |&(count, since)| crate::pets::flash_value(count, since.elapsed())),
            nano: pet_nanos.get(&pet.1).copied(),
        }).collect());
    }

    /// The team window's and the team menu's commands.
    pub(super) fn team_commands(&mut self) {
        for command in crate::team::take_commands() {
            let _ = match command {
                crate::team::Command::Reply(who, join) => self.connection.send(&n3::team_reply(self.own, who, join)),
                crate::team::Command::Leave => self.connection.send(&n3::action(self.own, n3::LEAVE_TEAM)),
                // A member's view (GUI.dll FUN_1007a23a): clicked, the member is the target; its menu's info, and
                // the leader's two (Gamecode sends neither for oneself).
                crate::team::Command::Select(who) => {
                    self.target = Some(who);
                    let _ = self.connection.send(&n3::select_target(self.own, who));
                    self.connection.send(&n3::set_target(self.own, who))
                }
                crate::team::Command::Info(who) => {
                    self.state.inspecting = Some(who);
                    self.connection.send(&n3::info_request(self.own, who))
                }
                crate::team::Command::Lead(who) if who != self.own => self.connection.send(&n3::team_leader(self.own, who)),
                crate::team::Command::Kick(who) if who != self.own => self.connection.send(&n3::team_kick(self.own, who)),
                crate::team::Command::Lead(_) | crate::team::Command::Kick(_) => Ok(()),
                // The Recruit button (GUI.dll FUN_100782b2): the target is asked to join, with a line saying so; no
                // target and oneself each have their text; one already in the team is not asked (Gamecode
                // `N3Msg_TeamJoinRequest` sends nothing for a character marked as a team mate).
                crate::team::Command::Invite => {
                    let text = |category: i32, name: &str, own_words: &str| crate::gui::xml::ldb_named(category, name, own_words);
                    let line = match self.target {
                        None => Some(text(10000, "MustSelectChar2Join", "Select the character to ask first.")),
                        Some(t) if t == self.own => Some(text(10000, "CantInviteSelf", "You cannot ask yourself.")),
                        Some(t) if crate::team::with(|team| team.members.iter().any(|m| m.id == t)) => None,
                        Some(t) => {
                            let _ = self.connection.send(&n3::team_invite(self.own, t));
                            let name = self.state.names.get(&t).map(|n| n.0.clone()).or_else(|| self.state.infos.get(&t).map(|i| i.name.clone())).unwrap_or_default();
                            Some(format!("{}{name}", text(100, "JoinTeamRequestSentTo", "Asked to join your team: ")))
                        }
                    };
                    if let Some(line) = line {
                        self.state.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, line));
                    }
                    Ok(())
                }
                // (the looking-for-team window's invitation, GUI.dll FUN_100f08c8: the request by the character's
                // id and the same line; `N3Msg_TeamJoinRequest` sends nothing, and the window says nothing, for
                // one already in the team)
                crate::team::Command::Ask(id, name) => {
                    if id != self.own && !crate::team::with(|team| team.members.iter().any(|m| m.id == id)) {
                        let _ = self.connection.send(&n3::team_invite(self.own, id));
                        let said = crate::gui::xml::ldb_named(100, "JoinTeamRequestSentTo", "Asked to join your team: ");
                        self.state.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, format!("{said}{name}")));
                    }
                    Ok(())
                }
            };
        }
    }

    /// What the typed commands and the menus ask for.
    pub(super) fn typed_commands(&mut self) {
        // (the claims: asked for when the daily rewards' window goes, and by the menu's "Pending Rewards"; held
        // back while the lock 0x8c runs, `World::claims_refusal`)
        // `/assist` (`N3Msg_AssistFight`, Gamecode 0x100274xx): the one meant has to be in a fight
        // (`Feedback_TargetIsNotInFight` else); its opponent is selected and attacked. A name is one of the
        // characters here (`N3Msg_NameToID`), else "Can't find target >name<."
        for name in std::mem::take(&mut *ASSISTS.lock().unwrap_or_else(|e| e.into_inner())) {
            let who = match &name {
                Some(n) => self.state.names.iter().find(|(_, v)| v.0.eq_ignore_ascii_case(n)).map(|(id, _)| *id),
                None => self.target,
            };
            match (who, &name) {
                (None, Some(n)) => self.pending.messages.push(format!("Can't find target >{n}<.")),
                (None, None) => {}
                (Some(who), _) => match self.state.fighting.get(&who).copied().filter(|&t| t != 0 && t != self.own) {
                    None => self.pending.messages.push(crate::feedback::plain("Feedback_TargetIsNotInFight")),
                    // (a player fighting a player, and a tower: nothing, and not a word)
                    Some(opponent) if self.state.assist_is_nothing(who, opponent) => {}
                    Some(opponent) => {
                        self.target = Some(opponent);
                        let _ = self.connection.send(&n3::select_target(self.own, opponent));
                        let _ = self.connection.send(&n3::set_target(self.own, opponent));
                        let _ = self.connection.send(&n3::attack(self.own, opponent));
                    }
                },
            }
        }
        for id in std::mem::take(&mut self.state.team_seen) {
            let _ = self.connection.send(&n3::character_action(self.own, 0x80, (n3::CHARACTER, id), (0, 0)));
        }
        for _ in 0..BANK_CLOSES.swap(0, std::sync::atomic::Ordering::Relaxed) {
            eprintln!("[{:6.1}] the bank's window shut: told the server (action 0x6a)", self.clock.elapsed().as_secs_f32());
            let _ = self.connection.send(&n3::character_action(self.own, 0x6a, (0, 0), (0, 0)));
            self.state.bank_anchor = None;
        }
        for check in std::mem::take(&mut *CLAIM_REQUESTS.lock().unwrap_or_else(|e| e.into_inner())) {
            if let Some(text) = self.state.claims_refusal() {
                eprintln!("[{:6.1}] claims not asked for: their lock runs", self.clock.elapsed().as_secs_f32());
                self.state.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, text));
                continue;
            }
            eprintln!("[{:6.1}] claims asked for ({})", self.clock.elapsed().as_secs_f32(), if check { "the check for what is waiting" } else { "what was claimed" });
            let _ = self.connection.send(&n3::claims(self.own, check));
        }
        // (the chat window's number is 0 here, as for the server commands below)
        for (action, value) in std::mem::take(&mut *TEXT_COMMANDS.lock().unwrap_or_else(|e| e.into_inner())) {
            eprintln!("[{:6.1}] text command {action:#x} ({value})", self.clock.elapsed().as_secs_f32());
            let _ = self.connection.send(&n3::text_command(self.own, action, 0, value));
        }
        // (`/rp`: the stat's value with its bit turned over, as the original sends it; the server sets the stat)
        for _ in 0..ROLE_PLAYS.swap(0, std::sync::atomic::Ordering::Relaxed) {
            let value = self.state.stats.get(&(n3::ROLE_PLAY_STAT as _)).copied().unwrap_or(0) as u32 ^ n3::ROLE_PLAY_BIT;
            eprintln!("[{:6.1}] /rp: stat {} to {value:#x}", self.clock.elapsed().as_secs_f32(), n3::ROLE_PLAY_STAT);
            let _ = self.connection.send(&n3::text_command(self.own, n3::ROLE_PLAY, 0, value));
        }
        for (command, at, text, flag) in std::mem::take(&mut *ORG_COMMANDS.lock().unwrap_or_else(|e| e.into_inner())) {
            let at = match at {
                crate::orgboxes::At::Nobody => (0, 0),
                crate::orgboxes::At::Target => self.target.map_or((0, 0), |t| (self.state.types.get(&t).copied().unwrap_or(n3::CHARACTER), t)),
                crate::orgboxes::At::Identity(identity) => identity,
            };
            // (the yes to an invitation waits for the character's lock 5: `N3Msg_OrgInvitationAccepted` 0x1001ac33
            // asks FUN_1006414f(5) and says the wait line that names nothing instead, FUN_10064847)
            if command == 0xf
                && let Some(left) = self.state.skill_lock_left(5)
            {
                self.state.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, crate::feedback::unable_to_perform_plain(left)));
                continue;
            }
            eprintln!("[{:6.1}] organization command {command:#x} at {:x}:{:x} {text:?} {flag}", self.clock.elapsed().as_secs_f32(), at.0, at.1);
            let _ = self.connection.send(&n3::org_command(self.own, command, at, 0, &text, flag));
        }
        for (command, ids) in std::mem::take(&mut *RAID_COMMANDS.lock().unwrap_or_else(|e| e.into_inner())) {
            eprintln!("[{:6.1}] raid command {command} {ids:x?}", self.clock.elapsed().as_secs_f32());
            let _ = self.connection.send(&n3::raid_command(self.own, command, ids));
        }
        for text in std::mem::take(&mut *SERVER_COMMANDS.lock().unwrap_or_else(|e| e.into_inner())) {
            let at = self.target.map_or((0, 0), |t| (self.state.types.get(&t).copied().unwrap_or(n3::CHARACTER), t));
            eprintln!("[{:6.1}] server command {text:?}", self.clock.elapsed().as_secs_f32());
            let _ = self.connection.send(&n3::server_command(self.own, 0, at, &text));
        }
        for (kind, text, record) in std::mem::take(&mut *SPEECH.lock().unwrap_or_else(|e| e.into_inner())) {
            let object = match kind {
                1 => 2,
                2 => 4,
                _ => 3,
            };
            let at = self.target.filter(|t| !self.state.objects.contains_key(t)).map_or((0, 0), |t| (n3::CHARACTER, t));
            if let Some(data) = n3::vicinity_data(&text, kind, &record) {
                let _ = self.connection.send(&n3::text_message(self.own, object, at, &data));
            }
        }
    }

    /// A selection or an inspection asked for other than by a click.
    pub(super) fn selection_commands(&mut self) {
        // (a test script's target: the character with that id, selected as a click on it would)
        if self.raw.select_id.0 != self.seen.select_id {
            self.seen.select_id = self.raw.select_id.0;
            let id = self.raw.select_id.1;
            self.target = Some(id);
            let _ = self.connection.send(&n3::select_target(self.own, id));
            let _ = self.connection.send(&n3::set_target(self.own, id));
        }
        // `/selectself`: the character is its own target.
        if self.raw.select_self != self.seen.select_self {
            self.seen.select_self = self.raw.select_self;
            self.target = Some(self.own);
            let _ = self.connection.send(&n3::select_target(self.own, self.own));
            let _ = self.connection.send(&n3::set_target(self.own, self.own));
        }
        // `/inspect`: ask for the target's info packet, whose page the info view shows when it comes.
        if self.raw.inspect != self.seen.inspect {
            self.seen.inspect = self.raw.inspect;
            let kind = self.target.and_then(|t| self.state.types.get(&t).copied());
            let table = self.target.and_then(|t| self.state.table.iter().find(|d| Some(d.0) == kind && d.1 == t));
            match self.target {
                // (a built-in terminal or booth: its item template's description, `itemid://` in the original)
                Some(_) if table.is_some() => {
                    let template = table.map_or(0, |d| d.3);
                    self.state.info_urls.push(format!("itemref://{template}/{template}/1"));
                }
                Some(t) if self.state.objects.contains_key(&t) => {
                    let name = self.state.names.get(&t).map_or_else(|| "Object".to_string(), |n| n.0.clone());
                    self.state.info_urls.push(format!("text://<font color=#ffffff>{name}</font>"));
                }
                Some(t) => {
                    self.state.inspecting = Some(t);
                    let _ = self.connection.send(&n3::info_request(self.own, t));
                }
                // (nothing targeted: nothing is asked and nothing said)
                None => {}
            }
        }
    }
}
