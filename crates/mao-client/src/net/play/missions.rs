//! The mission terminal and the journal's window.

use super::*;

impl Play {
    /// The mission journal's commands.
    pub(super) fn journal_commands(&mut self) {
        while let Ok(command) = self.from_window.mission_log.try_recv() {
            match command {
                crate::missionlog::Command::Delete(id) => {
                    let _ = self.connection.send(&n3::quest_delete(self.own, id));
                }
                crate::missionlog::Command::UpdateTeamMembers(id) => {
                    eprintln!("[{:6.1}] update team members of mission {:#x}", self.clock.elapsed().as_secs_f32(), id.1);
                    let _ = self.connection.send(&n3::give_quest_to_members(self.own, id.1));
                }
            }
        }
    }

    /// The mission window: ask the nearest booth for missions, or accept an offer.
    pub(super) fn mission_window(&mut self) {
        if self.raw.mission.0 != self.seen.mission {
            self.seen.mission = self.raw.mission.0;
            let cmd = self.raw.mission.1;
            if cmd.what == 1 {
                // (the booth last used, else the nearest of the playfield's own (its dynel table's `0xdac1`s))
                let near = |p: &[f32; 3]| ((p[0] - self.position[0]).powi(2) + (p[2] - self.position[2]).powi(2)).sqrt();
                let nearest = self.mission.booth
                    .and_then(|b| self.state.table.iter().find(|d| d.0 == 0xdac1 && d.1 == b))
                    .filter(|d| near(&d.2) < 40.0)
                    .or_else(|| self.state.table.iter().filter(|d| d.0 == 0xdac1 && near(&d.2) < 40.0).min_by(|a, b| near(&a.2).total_cmp(&near(&b.2))))
                    .map(|d| (near(&d.2), d.1));
                // (what the original's button checks before it asks: the credits, FUN_100d09cb; and the terminal's
                // own rule again, for a window left open while the team went)
                let carried = self.state.worn.iter().filter(|e| e.slot >= inventory::BACKPACK_FIRST).count();
                let refused = crate::mission::request_refused(self.state.stats.get(&54).copied().unwrap_or(1), self.state.stats.get(&61).copied().unwrap_or(i64::MAX))
                    .or_else(|| crate::mission::slots_refused(carried))
                    .or_else(|| nearest.and_then(|(_, serial)| crate::mission::use_refused(self.state.mission_kinds.get(&serial).copied(), crate::team::with(|t| !t.members.is_empty()))));
                if let Some(text) = &refused {
                    crate::chrome::alert(text.clone());
                    self.pending.mission_status = Some(String::new());
                }
                match nearest.filter(|_| refused.is_none()) {
                    Some((_, serial)) => {
                        let booth = self.state.used(0xdac1, serial);
                        // (the original's button sends the request and nothing else: the terminal was used to open
                        // the window. This client's own: a window opened another way uses the terminal first.)
                        if self.mission.booth != Some(serial) {
                            self.uses += 1;
                            self.send_move(movement::HEADING);
                            let _ = self.connection.send(&n3::use_object(self.own, self.uses, booth));
                            self.mission.booth = Some(serial);
                        }
                        // (the request names the terminal's own kind of mission: `MissionGenerateInfo_t`'s eighth
                        // number, which `N3Msg_GenerateMissions` 0x10016276 sends on. It was always 5, the clan
                        // terminal's of the capture, whatever the terminal.)
                        let scope = std::env::var("MAO_MISSION_SCOPE").ok().and_then(|v| v.parse().ok()).or_else(|| self.state.mission_kinds.get(&serial).copied()).unwrap_or(crate::mission::DEFAULT_SCOPE);
                        let _ = self.connection.send(&n3::quest_alternative(self.own, cmd.sliders, scope, booth));
                        eprintln!("missions: asked ({:#x}, {:#x}) for kind {scope} with {:?}", booth.0, booth.1, cmd.sliders);
                        self.mission.asked = Some(Instant::now());
                    }
                    None if refused.is_some() => {}
                    None => self.pending.mission_status = Some("No mission booth in reach (walk up to one).".into()),
                }
            } else if cmd.what == 2 {
                // (FUN_100d0c61: accepting wants the two free places too)
                match crate::mission::slots_refused(self.state.worn.iter().filter(|e| e.slot >= inventory::BACKPACK_FIRST).count()) {
                    Some(text) => {
                        crate::chrome::alert(text);
                        self.pending.mission_status = Some(String::new());
                    }
                    None => {
                        let _ = self.connection.send(&n3::create_quest(self.own, cmd.mission));
                        // (the original's button deletes its window after the sending, FUN_100d0c61)
                        self.pending.mission_accepted = true;
                    }
                }
            }
        }
    }

    /// `MAO_MISSION`: the terminal used and asked for missions.
    pub(super) fn mission_test(&mut self) {
        // The mission request goes out a second after the walk ends (or 6 s into a session without one).
        if self.mission.request.is_some() && self.mission.wait.is_none() && self.travel.goto.is_none() && self.clock.elapsed() > Duration::from_secs(6) {
            self.mission.wait = Some(Instant::now());
        }
        if let (Some(t), Some((kind, id, scope, sliders))) = (self.mission.wait, self.mission.request) {
            if t.elapsed() > Duration::from_secs(1) && !self.mission.used {
                // The original uses the terminal first (the server echoes it), then asks for missions.
                self.mission.used = true;
                self.mission.wait = Some(Instant::now());
                eprintln!("using mission terminal ({kind:#x}, {id:#x})");
                self.uses += 1;
                let _ = self.connection.send(&n3::use_object(self.own, self.uses, (kind, id)));
            } else if t.elapsed() > Duration::from_secs(2) && self.mission.used {
                self.mission.request = None;
                eprintln!("asking mission terminal ({kind:#x}, {id:#x}) for missions");
                let _ = self.connection.send(&n3::quest_alternative(self.own, sliders, scope, (kind, id)));
            }
        }
    }
}
