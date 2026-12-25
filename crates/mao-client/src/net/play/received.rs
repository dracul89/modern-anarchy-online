//! What the server says: the messages as they come, and what the loop itself takes from them before `World::add` has them.

use super::*;

impl Play {
    /// The next message, if one has come; `true` when more are waiting and the frame's own work has to wait.
    pub(super) fn receive(&mut self) -> ControlFlow<(), bool> {
        // MAO_FAKE_REDIRECT=<seconds>: behave as if the server sent a redirect then (to test the hop without a zone line).
        let fake_due = !self.fake_done && std::env::var("MAO_FAKE_REDIRECT").ok().and_then(|v| v.parse::<u64>().ok()).is_some_and(|s| self.clock.elapsed() > Duration::from_secs(s));
        let received = if fake_due {
            self.fake_done = true;
            Ok(system::redirect_frame([37, 18, 193, 19], 7509))
        } else if let Some(frame) = self.stash.take() {
            Ok(frame)
        } else {
            let started = Instant::now();
            let r = self.connection.receive();
            crate::prof::add(if r.is_ok() { "net-receive-got" } else { "net-receive-wait" }, started.elapsed());
            r
        };
        match received {
            Ok(frame) => {
                if self.handle(frame)? {
                    return ControlFlow::Continue(true);
                }
            }
            Err(session::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
            Err(e) => {
                // (with the time and the playfield, to place it against the chat log's lines)
                eprintln!("[{:7.2}] connection ended in playfield {current}: {e}", self.clock.elapsed().as_secs_f32(), current = self.current);
                return ControlFlow::Break(());
            }
        }
        // (more already here: handled first, unless a zoning is to be done, which clears the old playfield's state)
        if self.burst < BURST && self.state.arrival.is_none() {
            if let Ok(Some(frame)) = self.connection.try_receive() {
                self.stash = Some(frame);
                self.burst += 1;
                return ControlFlow::Continue(true);
            }
        }
        ControlFlow::Continue(false)
    }

    /// A message of the server's; `true` when it sent the game to another of its servers, which is joined.
    pub(super) fn handle(&mut self, frame: frame::Frame) -> ControlFlow<(), bool> {
        // The server's pings are answered (or it ends the connection).
        if let Some(reply) = frame::ping_reply(&frame, self.own, 70_000_000 + self.clock.elapsed().as_millis() as u32) {
            if self.connection.send(&reply).is_err() {
                return ControlFlow::Break(());
            }
        }
        if let Some(target) = system::redirect(&frame) {
            return self.follow_redirect(&target);
        }
        // (also once the setting is turned on in the game: `/setoption log_messages on`)
        if self.tracing || crate::settings::LOG_MESSAGES.load(std::sync::atomic::Ordering::Relaxed) {
            trace(&frame, self.clock);
        }
        self.mail_message(&frame);
        self.npc_chat_message(&frame);
        self.tradeskill_message(&frame);
        self.shop_stock(&frame);
        self.trade_message(&frame);
        self.trade_partner_item(&frame);
        self.journal_message(&frame);
        self.mission_refused(&frame);
        self.mission_offers(&frame);
        if let Some(m) = Message::parse(&frame).filter(|m| matches!(m.kind, 0x5c436609 | 0x465a4061 | 0x212c487a | 0x333b2867 | 0x36284f6e | 0x58362220 | 0x50544d19 | 0x206b4b73 | 0x5f4b442a)) {
            match mao_net::schema::Schema::global().parse_n3(m.kind, &m.data) {
                Ok(p) if m.kind != 0x333b2867 => eprintln!("[{:6.1}] {} identity ({:x},{:x}) left {}{}", self.clock.elapsed().as_secs_f32(), p.name, m.identity.0, m.identity.1, p.left, p.value.pretty()),
                // Mail is shown raw too: the schema only models sending.
                _ => eprintln!("[{:6.1}] kind {:08x} identity ({:x},{:x}) {} bytes: {}", self.clock.elapsed().as_secs_f32(), m.kind, m.identity.0, m.identity.1, m.data.len(), m.data.iter().map(|b| format!("{b:02x}")).collect::<String>()),
            }
        }
        self.state.add(&frame);
        self.state.refresh_mods(&self.db);
        if let Some(list) = self.state.destinations.take() {
            self.pending.destinations = Some(list);
        }
        if let Some(list) = self.state.grid_list.take() {
            self.pending.teleport = Some(crate::teleport::rows(&list, &self.names));
        }
        if std::mem::take(&mut self.state.city_changed) {
            self.pending.city = Some(self.state.city.clone());
        }
        if let Some(entries) = self.state.inventory.take() {
            self.state.city_map_due |= self.state.city.is_some();
            self.state.worn = entries.clone();
            if !std::mem::replace(&mut self.backpack_logged, true) {
                backpack_line(&entries);
            }
            if std::env::var_os("MAO_COMBAT_LOG").is_some() {
                for e in entries.iter().filter(|e| e.slot >= inventory::BACKPACK_FIRST) {
                    eprintln!("combat: inventory place {:#x}: {:x} {}", e.slot, e.low_id, template_name(e.low_id).unwrap_or_default());
                }
            }
            self.state.mods_dirty = true;
            self.pending.gear = Some(crate::gear::from_entries(&self.db, &self.gear_textures, &entries, self.state.stats.get(&0x36).copied().unwrap_or(1)));
        }
        ControlFlow::Continue(false)
    }

    /// The server sends the game to another of its servers.
    pub(super) fn follow_redirect(&mut self, target: &str) -> ControlFlow<(), bool> {
        eprintln!("the server sends us to {target}");
        // The old session must be gone first, or the login is refused (the character is still logged in).
        self.connection.close();
        // (the waits of a login again go to the log: the original's player sees the loading screen only)
        let say = |text: String| eprintln!("{text}");
        // (straight to the new server with the session key; logging in again is the fallback)
        let hopped = hop_direct(target, self.own, self.session_key).or_else(|e| {
            eprintln!("the direct hop failed ({e}); logging in again");
            std::thread::sleep(Duration::from_millis(1500));
            hop(&self.game_dir, target, self.own, &say)
        });
        match hopped.and_then(|mut c| c.set_timeout(Duration::from_millis(12)).map(|_| c).map_err(|e| e.to_string())) {
            Ok(next) => {
                self.connection = next;
                // The new playfield is loaded even if its number repeats.
                self.current = u32::MAX;
                ControlFlow::Continue(true)
            }
            Err(e) => {
                eprintln!("can't follow the redirect: {e}");
                ControlFlow::Break(())
            }
        }
    }

    /// The mission journal.
    pub(super) fn journal_message(&mut self, frame: &frame::Frame) {
        // The mission journal (`missionlog.rs`): `QuestFullUpdate` adds its missions to the list (it is not the
        // whole list: an accepted mission comes alone), `Quest` action 1 is a deletion.
        if let Some(m) = Message::parse(frame).filter(|m| m.kind == 0x465a4061 || m.kind == 0x212c487a) {
            if let Ok(p) = mao_net::schema::Schema::global().parse_n3(m.kind, &m.data) {
                // (FUN_100acfde adds the missions to the list of the character the message names, a
                // character's (type 50000) only; the journal is the player's own: SetMainDynel 0x10019fdf
                // sets that character's +0x140, the other condition of FUN_10056cdd's line)
                if m.kind == 0x465a4061 && m.identity == (n3::CHARACTER, self.own) {
                    let icon = |id: u32| self.gear_textures.get(mao_formats::item::ICON_TYPE, id).map(|t| std::sync::Arc::new(crate::gear::Icon { id, width: t.width as usize, height: t.height as usize, rgba: t.rgba }));
                    // (the message's last byte, the schema's `Unknown28`: the missions are new. The original
                    // then says so for each, Gamecode FUN_10056cdd, and the journal uploads the place.)
                    let new = p.value.get("Unknown28").and_then(mao_net::schema::Value::as_int).unwrap_or(0) != 0;
                    let mut missions = crate::missionlog::missions_from(&p.value, &icon);
                    // (for this client's step list: the places' names, the place of the terminal an item
                    // goes back to, from its playfield's own table, and the reward items)
                    let terminal = |playfield: u32, instance: u32| crate::table_dynels(&self.db, playfield).into_iter().find(|d| d.0 == crate::missionlog::TERMINAL_TYPE && d.1 == instance).map(|d| d.2);
                    let reward = |low: u32| {
                        let template = self.db.get(mao_formats::resource::Id { kind: mao_formats::item::TEMPLATE, instance: low }).ok().flatten().and_then(|d| mao_formats::item::Item::parse(&d))?;
                        Some((template.name.clone(), template.icon().and_then(icon)))
                    };
                    crate::missionlog::fill(&mut missions, &self.names, &terminal, &reward);
                    if new {
                        for _ in &missions {
                            self.state.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, crate::feedback::plain("Feedback_YouGotANewMission")));
                        }
                    }
                    self.pending.mission_log.push(crate::missionlog::Arrived::Missions(missions, new));
                } else if m.kind == 0x212c487a && p.value.get("Action").and_then(mao_net::schema::Value::as_int) == Some(1) {
                    let id = p.value.get("Mission").map(|i| (i.get("Type").and_then(mao_net::schema::Value::as_int).unwrap_or(0) as u32, i.get("Instance").and_then(mao_net::schema::Value::as_int).unwrap_or(0) as u32));
                    self.pending.missions_removed.extend(id);
                }
            }
        }
    }

    /// The server's `Feedback` soon after missions were asked for is the answer.
    pub(super) fn mission_refused(&mut self, frame: &frame::Frame) {
        if let Some(m) = Message::parse(frame).filter(|m| m.kind == 0x50544d19 && m.identity.1 == self.own && self.mission.asked.is_some_and(|t| t.elapsed() < Duration::from_secs(5))) {
            if let Ok(p) = mao_net::schema::Schema::global().parse_n3(m.kind, &m.data) {
                let int = |f: &str| p.value.get(f).and_then(mao_net::schema::Value::as_int).unwrap_or(0) as i32;
                if let Some(text) = crate::feedback::texts().and_then(|t| t.get(int("CategoryId"), int("MessageId"))).filter(|t| !t.is_empty()) {
                    self.pending.mission_status = Some(text.to_string());
                }
            }
        }
    }

    /// The mission terminal's offers.
    pub(super) fn mission_offers(&mut self, frame: &frame::Frame) {
        if let Some(m) = Message::parse(frame).filter(|m| m.kind == 0x5c436609) {
            self.mission.asked = None;
            if let Ok(p) = mao_net::schema::Schema::global().parse_n3(m.kind, &m.data) {
                let item = |low: i64| {
                    let template = self.db.get(mao_formats::resource::Id { kind: mao_formats::item::TEMPLATE, instance: low as u32 }).ok().flatten().and_then(|d| mao_formats::item::Item::parse(&d))?;
                    let icon = template.icon().and_then(|id| self.gear_textures.get(mao_formats::item::ICON_TYPE, id).map(|t| std::sync::Arc::new(crate::gear::Icon { id, width: t.width as usize, height: t.height as usize, rgba: t.rgba })));
                    Some((template.name, icon))
                };
                let icon = |id: u32| self.gear_textures.get(mao_formats::item::ICON_TYPE, id).map(|t| std::sync::Arc::new(crate::gear::Icon { id, width: t.width as usize, height: t.height as usize, rgba: t.rgba }));
                let mut offers = crate::mission::offers_from(&p.value, &item, &icon);
                // (each offer's place by its name, for the window's lines and the helper's lists)
                for offer in &mut offers {
                    offer.playfield = self.names.get(&offer.destination.0).cloned().unwrap_or_default();
                }
                // (GUI.dll FUN_100d0e71, run at every change of the offers: the window's list is emptied
                // first, and for no offers a line is said in the chat. Its sentence is a literal of GUI.dll's,
                // in no text file: here in this client's words. Until 2026-11-18 the old offers stayed in the
                // window and the words stood in its status line.)
                if offers.is_empty() {
                    self.state.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, "The terminal has no missions just now; try again later."));
                }
                self.pending.missions = Some(offers);
            }
        }
    }

    /// The NPC chat.
    pub(super) fn npc_chat_message(&mut self, frame: &frame::Frame) {
        // The NPC chat (`npcchat.rs`): the window opened with the NPC's name, its lines and answers.
        if let Some(event) = Message::parse(frame).and_then(|m| crate::npcchat::event(m.kind, &m.data)) {
            let npc = match &event {
                crate::npcchat::Event::Open(n, _) | crate::npcchat::Event::Text(n, ..) | crate::npcchat::Event::Answers(n, _) | crate::npcchat::Event::Close(n) | crate::npcchat::Event::StartTrade(n, ..) => *n,
            };
            let name = self.state.names.get(&npc.1).map(|n| n.0.clone()).or_else(|| self.state.infos.get(&npc.1).map(|i| i.name.clone())).unwrap_or_default();
            if std::env::var_os("MAO_COMBAT_LOG").is_some() {
                eprintln!("npc chat: {event:?}");
            }
            match event {
                crate::npcchat::Event::Open(..) => {
                    self.chat_npc = Some(npc);
                    self.pending.npc_chat.push(crate::npcchat::Event::Open(npc, name));
                }
                crate::npcchat::Event::Close(_) => {
                    if self.chat_npc == Some(npc) {
                        self.chat_npc = None;
                    }
                    self.pending.npc_chat.push(event);
                }
                event => {
                    if self.chat_npc != Some(npc) {
                        self.chat_npc = Some(npc);
                        self.pending.npc_chat.push(crate::npcchat::Event::Open(npc, name));
                    }
                    self.pending.npc_chat.push(event);
                }
            }
        }
    }

    /// The tradeskill window's answers.
    pub(super) fn tradeskill_message(&mut self, frame: &frame::Frame) {
        // The tradeskill window's answers (`tradeskill.rs`): the result's name and icon from its low template.
        if let Some((action, first, params)) = Message::parse(frame).filter(|m| m.identity.1 == self.own).as_ref().and_then(n3::tradeskill_reply) {
            let event = match action {
                0xdf => crate::tradeskill::Event::Source(params.1 as i32),
                0xe0 => crate::tradeskill::Event::Target(params.1 as i32),
                0xe1 => crate::tradeskill::Event::NotValid,
                0xe2 => crate::tradeskill::Event::OutOfRange(params.1 as i32),
                0xe3 => crate::tradeskill::Event::Requirement(params.0, params.1 as i32),
                _ => {
                    let (low, high) = (params.1, first.1);
                    let template = [low, high].into_iter().find_map(|t| self.db.get(mao_formats::resource::Id { kind: mao_formats::item::TEMPLATE, instance: t }).ok().flatten().and_then(|d| mao_formats::item::Item::parse(&d)));
                    let icon = template.as_ref().and_then(|t| t.icon()).and_then(|id| self.gear_textures.get(mao_formats::item::ICON_TYPE, id).map(|x| std::sync::Arc::new(crate::gear::Icon { id, width: x.width as usize, height: x.height as usize, rgba: x.rgba })));
                    let name = template.map_or_else(|| format!("Item #{low:x}"), |t| t.name);
                    crate::tradeskill::Event::Result { min: params.0 as i32, max: first.0 as i32, low, high, name, icon }
                }
            };
            crate::tradeskill::push_event(event);
        }
    }

    /// The server's own copy of one's movement messages (it sends each back): the original leaves the character where it
    /// is, whatever place one names (FUN_1006c20f: for the client's own dynel a message not "to be passed on", one
    /// from the server, is cleared and CharDCMoveIIR_t's activation FUN_1006bd94 does nothing). Until 2026-11-19 the
    /// client went back to a full report far from it that was none of its own; now that is only logged.
    /// (kept a minute, for that log; only the last 4 s count as our own reports' echoes)
    pub(super) fn own_reports_echoed(&mut self) {
        while self.reports.told.front().is_some_and(|t| t.1.elapsed() > Duration::from_secs(60)) {
            self.reports.told.pop_front();
        }
        if let Some(p) = self.state.own_report.take() {
            let far = |a: [f32; 3], b: [f32; 3]| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
            if far(p, self.position) > 5.0 && !self.reports.told.iter().any(|t| t.1.elapsed() < Duration::from_secs(4) && far(t.0, p) < 1.0) {
                eprintln!("the server names us at {p:?} (we are at {position:?}, and stay); our reports of the last minute:", position = self.position);
                for (at, when) in &self.reports.told {
                    eprintln!("  {:5.1}s ago ({:.2}, {:.2}, {:.2}){}", when.elapsed().as_secs_f32(), at[0], at[1], at[2], if far(*at, p) < 1.0 { "  <- the place it names" } else { "" });
                }
            }
        }
    }
}
