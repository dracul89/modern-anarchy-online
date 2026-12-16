//! Walking by itself: after someone or to a place; and the camp.

use super::*;

impl Play {
    /// Follow (`/follow`): walk after the target; a movement key of the player's own stops it. What is said is the
    /// original's (Gamecode FUN_1003fe10's `follow`: `FollowingX` with the name, `Feedback_CantFollow` when it
    /// cannot); a stop says nothing.
    pub(super) fn follow(&mut self) {
        if self.raw.follow != self.seen.follow {
            self.seen.follow = self.raw.follow;
            if self.travel.following.take().is_some() {
                self.travel.goto = None;
            } else if let Some(t) = self.target.filter(|t| self.state.entities.contains_key(t)) {
                self.travel.following = Some(t);
                self.pending.messages.push(crate::feedback::following(self.state.names.get(&t).map_or("", |n| n.0.as_str())));
            } else {
                self.pending.messages.push(crate::feedback::plain("Feedback_CantFollow"));
            }
        }
        if self.travel.following.is_some() && (self.raw.forward || self.raw.back || self.raw.strafe != 0 || self.raw.turn != 0 || self.raw.jump) {
            self.travel.following = None;
        }
        if let Some(id) = self.travel.following {
            match self.state.entities.get(&id) {
                Some((p, _)) => {
                    let distance = ((p[0] - self.position[0]).powi(2) + (p[2] - self.position[2]).powi(2)).sqrt();
                    // (the one fought is followed into reach: 3.5 m is past a fist's, where the server only says "too far")
                    let near = if self.state.fighting.get(&self.own) == Some(&id) { 2.0 } else { 3.5 };
                    // (stopped, it starts again only a metre past that: else it would start and stop every step at the edge,
                    // the character now taking half a second to reach its speed)
                    if distance > near + if self.travel.goto.is_some() { 0.0 } else { 1.0 } {
                        // (the progress watch only restarts when a walk starts: the target keeps moving)
                        if self.travel.goto.is_none() {
                            (self.travel.best, self.travel.progress, self.travel.detour, self.travel.detours) = (f32::MAX, Instant::now(), None, 0);
                            if std::env::var_os("MAO_COMBAT_LOG").is_some() {
                                eprintln!("combat: following {id:x}: it is at ({:.2}, {:.2}), {distance:.2} m from ({:.2}, {:.2})", p[0], p[2], self.position[0], self.position[2]);
                            }
                        }
                        self.travel.goto = Some([p[0], p[2]]);
                    } else {
                        if self.travel.goto.is_some() && std::env::var_os("MAO_COMBAT_LOG").is_some() {
                            eprintln!("combat: following {id:x}: near enough at {distance:.2} m, at ({:.2}, {:.2})", self.position[0], self.position[2]);
                        }
                        self.travel.goto = None;
                    }
                }
                None => {
                    self.travel.following = None;
                    self.travel.goto = None;
                }
            }
        }
    }

    /// Go (the Whom-Pah window) and `/waypoint`: walk to a place; any movement key of the player's own stops it.
    pub(super) fn go(&mut self, keys: &mut Input) {
        if self.raw.goto.0 != self.seen.goto {
            self.seen.goto = self.raw.goto.0;
            self.travel.goto = Some(self.raw.goto.1);
            // (the later order wins: a target followed until now is let go, or the walk never left its side)
            self.travel.following = None;
            (self.travel.best, self.travel.progress, self.travel.detour, self.travel.detours) = (f32::MAX, Instant::now(), None, 0);
        }
        if self.travel.goto.is_some() && (self.raw.forward || self.raw.back || self.raw.strafe != 0 || self.raw.turn != 0 || self.raw.jump) {
            self.travel.goto = None;
        }
        if let Some(g) = self.travel.goto {
            let distance = ((g[0] - self.position[0]).powi(2) + (g[1] - self.position[2]).powi(2)).sqrt();
            if distance < 1.2 {
                self.travel.goto = None;
                self.mission.wait = Some(Instant::now());
            } else {
                if distance < self.travel.best - 0.5 {
                    (self.travel.best, self.travel.progress) = (distance, Instant::now());
                }
                // No progress for a second: turn away from the line for a moment, trying one side then the other.
                if self.travel.detour.is_none() && self.travel.progress.elapsed() > Duration::from_millis(900) {
                    let turns = [1.2f32, -1.2, 2.0, -2.0, 0.6, -0.6];
                    self.travel.detour = Some((turns[self.travel.detours % turns.len()], Instant::now() + Duration::from_millis(1600)));
                    self.travel.detours += 1;
                }
                if self.travel.detour.is_some_and(|d| Instant::now() > d.1) {
                    self.travel.detour = None;
                    self.travel.progress = Instant::now();
                }
                if self.travel.detours > 12 {
                    self.travel.goto = None;
                }
                keys.face = Some((g[0] - self.position[0]).atan2(g[1] - self.position[2]) + self.travel.detour.map_or(0.0, |d| d.0));
                keys.forward = true;
            }
        }
    }

    /// One's own sitting as the server has it: the login's full update (sitting after a `/camp`), a zoning's, and
    /// the server's sitting down and standing up (`World::own_seat`).
    pub(super) fn camp(&mut self, keys: &Input) {
        if let Some(seat) = self.state.own_seat.take() {
            self.sitting = seat;
        }
        // `/camp` (`FlowControlModule_t::StartQuitToLoginMessage` → `N3Msg_StartCamping`, Gamecode 0x1001c9c6): not while
        // anyone fights the character ("Feedback_CantLogOutInAFight"); an attack of one's own stops; the character sits and
        // the server is told to log it out (CharacterAction 0x78), and the logout bar starts (`CampStartedMessage`).
        if keys.camp != self.seen.camp {
            self.seen.camp = keys.camp;
            if self.state.fighting.iter().any(|(&who, &whom)| whom == self.own && who != self.own) {
                self.pending.messages.push(crate::feedback::plain("Feedback_CantLogOutInAFight"));
            } else if self.state.own_flying && !self.sitting {
                // (one who does not sit is asked whether it may: a flyer may not, and no logout starts)
                self.pending.messages.push(crate::feedback::plain("Feedback_YouMustBeSitting"));
            } else if crate::ui::CAMP.lock().unwrap_or_else(|e| e.into_inner()).is_none() {
                // (`N3Msg_StopAttack` sends nothing for a held character, +0x21d)
                if self.state.fighting.contains_key(&self.own) && !self.state.own_held() {
                    let _ = self.connection.send(&n3::stop_fight(self.own));
                }
                // (one already seated stays so: the original sits only a character not sitting)
                if !self.sitting {
                    self.sitting = true;
                    self.send_move(n3::movement::SIT);
                    self.state.seated.insert(self.own);
                }
                let _ = self.connection.send(&n3::action(self.own, n3::LOGOUT));
                // (for the log: the logout the player asked for, so a server's close 30 s later is not taken for a fault)
                eprintln!("[{:7.2}] logout asked (camp): CharacterAction 0x78 sent", self.clock.elapsed().as_secs_f32());
                *crate::ui::CAMP.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
                self.pending.messages.push(crate::feedback::gui("LogoutStartedXseconds", &[mao_formats::ldb::Arg::Int(30)]));
            }
        }
    }
}
