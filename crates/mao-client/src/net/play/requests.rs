//! The windows' questions to the server: the slider, the duels, the pets, the perks, the grid and the queues.

use super::*;

impl Play {
    /// The AGG/DEF slider (GUI.dll FUN_1006f283 → `N3Msg_SetAggDef` → `N3Msg_SetStat(51)`): a `SetStat` to the server.
    pub(super) fn slider_and_market(&mut self, keys: &Input) {
        if keys.aggdef.0 != self.seen.aggdef {
            self.seen.aggdef = keys.aggdef.0;
            let _ = self.connection.send(&n3::set_stat(self.own, 51, keys.aggdef.1.clamp(-100, 100)));
        }
        // (the web pages' headers, for the pages the menus open: kept up to date every few seconds)
        if self.headers_made.elapsed() > Duration::from_secs(3) {
            self.headers_made = Instant::now();
            let ticket = mao_net::session::last_ticket();
            let stats = &self.state.stats;
            crate::browser::set_game_headers(crate::browser::headers(self.own, ticket.as_ref(), self.state.server_id, &|s| stats.get(&s).copied().unwrap_or(0)));
        }
        // "Deposit to Market"'s Send (`N3Msg_SendMarketItem`): the items from the backpack and the credits, sent with
        // no line of the client's own.
        if keys.market.0 != self.seen.market {
            self.seen.market = keys.market.0;
            let d = keys.market.1;
            let items: Vec<(u32, u32)> = d.slots[..d.count as usize].iter().map(|&s| (0x68, s)).collect();
            let _ = self.connection.send(&n3::market_send(self.own, d.credits, &items));
        }
        if self.state.fighting.contains_key(&self.own) || std::mem::take(&mut self.state.attack_refused) {
            self.attack_sent = None;
        }
    }

    /// The duels, the pets and the perks: what their windows and commands ask for.
    /// `/duel`: a challenge to the targeted player (GUI.dll's handler says so in its own words when no player is targeted), or
    /// an answer to one.
    pub(super) fn duels_and_pets(&mut self, keys: &Input) {
        if keys.duel.0 != self.seen.duel {
            self.seen.duel = keys.duel.0;
            let what = keys.duel.1;
            if what == 0 {
                match self.target.filter(|t| *t != self.own && self.state.infos.get(t).is_some_and(|i| i.is_player())) {
                    Some(t) => {
                        let _ = self.connection.send(&n3::duel(self.own, Some(t), 0, 0));
                    }
                    None => self.pending.messages.push("A duel needs a player as the target.".into()),
                }
            } else {
                // (the high byte: the second parameter, 1 for the refusal the client sends by itself)
                let _ = self.connection.send(&n3::duel(self.own, None, what & 0xff, what >> 8));
            }
        }
        // `/petduel` (GUI.dll FUN_100b8d78): a challenge to the targeted character, or an answer to one. The
        // original asks only that the target is a character (the selection's type 50000, one's own self too); what
        // comes of it is the server's to say.
        if keys.pet_duel.0 != self.seen.pet_duel {
            self.seen.pet_duel = keys.pet_duel.0;
            let what = keys.pet_duel.1;
            match (what, self.target.filter(|t| self.state.types.get(t).copied().unwrap_or(n3::CHARACTER) == n3::CHARACTER)) {
                (0, None) => self.pending.messages.push("A pet duel needs a player as the target.".into()),
                (_, t) => {
                    let _ = self.connection.send(&n3::pet_duel(self.own, t, what));
                }
            }
        }
        if keys.pet.0 != self.seen.pet {
            self.seen.pet = keys.pet.0;
            let _ = self.connection.send(&n3::pet_command(self.own, keys.pet.1));
        }
        // (the perks window's Train and Untrain: the server's echo changes the owned ranks)
        if keys.train_perk.0 != self.seen.train_perk {
            self.seen.train_perk = keys.train_perk.0;
            let _ = self.connection.send(&n3::train_perk(self.own, keys.train_perk.1, keys.train_perk.2));
        }
    }

    /// The teleport target window's answer (`N3Msg_GridDestinationSelected`, Gamecode 0x100181e3): the row picked
    /// with the list's token, and after it the answer that says none, which the window's close request sends each
    /// time it closes, after a "Go!" too (GUI.dll FUN_100fffb8 and FUN_100ffedf).
    pub(super) fn grid_and_signup(&mut self, keys: &Input) {
        if keys.grid.0 != self.seen.grid {
            self.seen.grid = keys.grid.0;
            if let Some(pick) = keys.grid.1 {
                eprintln!("grid: row {} picked (playfield {}, {:x}:{:x})", pick.0, pick.1, pick.2.0, pick.2.1);
                let _ = self.connection.send(&mao_net::grid::selected(self.own, &self.state.grid_token, Some(pick)));
            }
            let _ = self.connection.send(&mao_net::grid::selected(self.own, &self.state.grid_token, None));
        }
        // The battlestation's signup terminal (`signup.rs`): how the character stands, the side set and the queue
        // joined, the queue left.
        if keys.signup.0 != self.seen.signup {
            self.seen.signup = keys.signup.0;
            eprintln!("battlestation queue: {:?}", keys.signup.1);
            match keys.signup.1 {
                crate::signup::Ask::Info => {
                    let _ = self.connection.send(&n3::queue_action(self.own, n3::QUEUE_INFO, 0));
                }
                crate::signup::Ask::Join(side) => {
                    let _ = self.connection.send(&n3::set_stat(self.own, 0x29c, side as i32));
                    let _ = self.connection.send(&n3::queue_action(self.own, n3::QUEUE_JOIN, side));
                }
                crate::signup::Ask::Leave => {
                    let _ = self.connection.send(&n3::queue_action(self.own, n3::QUEUE_LEAVE, 0));
                }
                crate::signup::Ask::None => {}
            }
        }
    }

    /// A running nano cancelled: asked of the server and taken off the NCU window at once. One whose end the client has
    /// lists to run for (a stun's, which gives the character its movement back) stays until the server takes it off, its
    /// `Buff`: taken off here first, the `Buff` would find it gone and run nothing.
    pub(super) fn cancel_nano(&mut self, keys: &Input) {
        if keys.cancel.0 != self.seen.cancel {
            self.seen.cancel = keys.cancel.0;
            let nano = keys.cancel.1;
            let _ = self.connection.send(&n3::cancel_nano(self.own, nano));
            if self.state.program(nano).is_some_and(|p| !p.end.is_empty()) {
                return;
            }
            self.state.nano_times.retain(|t| t.0 != nano);
            self.state.nanos.retain(|n| *n != nano);
            self.state.nano_list_changed = true;
            self.state.mods_dirty = true;
        }
    }
}
