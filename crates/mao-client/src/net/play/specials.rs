//! The Action window's and the hotbar's actions.

use super::*;

/// A line for the chat window, in the game's own words.
fn told(text: String, lines: &mut Vec<crate::chatwindow::Line>) {
    lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, text));
}

impl Play {
    /// The Action window and the hotbar: special actions and social actions.
    pub(super) fn special_action(&mut self, keys: &Input) {
        if keys.special.0 != self.seen.special {
            self.seen.special = keys.special.0;
            let id = keys.special.1;
            let name = crate::actions_data::ACTIONS.iter().find(|a| a.0 == id).map_or("that action", |a| a.2);
            // (the special attacks, Reload and Search by their numbers, as `N3Msg_PerformSpecialAction` does them,
            // FUN_100427d6 and FUN_10042fc9: one that is not in the character's list is not available; a skill the
            // server has locked gets the game's wait line and nothing is sent; `World::special_refusal`)
            let number = crate::actions::number_of(id);
            let numbered = number.filter(|n| crate::actions::ATTACKS.contains(n) || *n == crate::actions::RELOAD || *n == crate::actions::SEARCH);
            if let Some(n) = numbered {
                self.numbered_special(n);
            }
            // (the Sit/Stand, Walk/Run, Sneak and Crawl tiles do nothing in fly mode but say so)
            let grounded_only = self.state.own_flying && number.is_some_and(crate::actions::fly_refuses);
            if grounded_only {
                told(crate::feedback::plain("Feedback_ActionIsNotAvailable"), &mut self.state.game_lines);
            }
            // (the tiles whose doing a key has: FUN_100427d6 calls for them what the keys call, so the tile
            // presses the key. Use is `N3Msg_UseItem` on the selection (E); Start and End Combat both
            // `N3Msg_DefaultAttack` (the attack key: it stops a fight, else attacks the selection); Sit and Stand
            // both `N3Msg_SitToggle` (X); Walk and Run the pace's switch; Suspended Animation
            // `N3Msg_StartCamping` (`/camp`), and with a camp under way its other side, Disrupt,
            // `N3Msg_StopCamping`: `CharacterAction` 0x79 and nothing else, the server's 0x7a ends the bar and
            // says the line. Until 2026-11-18 Use, Walk and Suspended Animation said "not captured", Stand only
            // stood a sleeper up and Start Combat could not stop a fight; Pick-Up and Crawl did until 2026-11-19.)
            let camping = crate::ui::CAMP.lock().unwrap_or_else(|e| e.into_inner()).is_some();
            let keyed = !grounded_only && self.tile_presses_key(number, camping);
            match name {
                _ if numbered.is_some() || grounded_only || keyed => {}
                // (Pick-Up, `N3Msg_GetItem` 0x10027d76 on the selection: with no free place in the inventory from 0x40
                // on `Feedback_InventoryFull` and nothing sent; else `ClientGetItemIIR_t` with the selection, also an
                // empty one, as there. Not ported: an item's own answer first, `SimpleItem_t`'s +0xc4 (FUN_10088a73:
                // can't carry, unique item already had, a fixture of another's building) and its byte +0x130, and the
                // pick-up's animation, FUN_100823be)
                _ if number == Some(1) => {
                    let room = (inventory::BACKPACK_FIRST..inventory::BACKPACK_FIRST + crate::gear::PACK_SLOTS).any(|s| !self.state.worn.iter().any(|e| e.slot == s));
                    if room {
                        let selection = self.target.map_or((0, 0), |t| (self.state.types.get(&t).copied().unwrap_or(n3::CHARACTER), t));
                        let _ = self.connection.send(&n3::client_get_item(self.own, selection));
                    } else {
                        told(crate::feedback::plain("Feedback_InventoryFull"), &mut self.state.game_lines);
                    }
                }
                // (Crawl and its pair, `N3Msg_CrawlToggle` 0x10027a45: nothing while swimming (the movement's mode 4);
                // crawling (`WaitState` 0xe) it leaves the crawl, the movement 0x28; a polymorphed character (stat 359,
                // `MonsterData`) is told `Feedback_YouCantBePolymorphed`; else it starts to crawl, 0x1b)
                _ if matches!(number, Some(0x14 | 0x8d)) => match crate::actions::crawl_toggle(self.state.swimming.contains(&self.own), self.state.own_crawling, self.state.stats.get(&359).copied().unwrap_or(0)) {
                    crate::actions::Crawl::Nothing => {}
                    crate::actions::Crawl::Polymorphed => told(crate::feedback::plain("Feedback_YouCantBePolymorphed"), &mut self.state.game_lines),
                    crate::actions::Crawl::Movement(kind) => {
                        self.send_move(kind);
                        self.state.own_crawling = kind == crate::actions::START_CRAWL;
                    }
                },
                // (either half of the pair: the tile shows Stop Sneaking while sneaking)
                _ if matches!(number, Some(0x13 | 0x4f)) => {
                    // (`N3Msg_TryEnterSneakMode`, 0x10029581: not in a vehicle; one who sneaks already leaves it, the
                    // toggled entry's movement action 0x24)
                    if self.state.sneaking.contains(&self.own) {
                        self.send_move(0x24);
                    } else if self.state.stats.get(&0x296).copied().unwrap_or(0) != 0 {
                        told(crate::feedback::plain("Feedback_YouCantSneakInVehicle"), &mut self.state.game_lines);
                    } else {
                        let _ = self.connection.send(&n3::action(self.own, 0xa3));
                    }
                }
                // (a perk action the server listed: `N3Msg_PerformSpecialAction`'s 0xc78e case, FUN_100427d6, a `UsePerk`)
                // (one whose lock runs is not used: FUN_100427d6 says the perk's wait line, FUN_10052fc4, and
                // sends nothing)
                _ if self.state.perk_actions.iter().any(|p| p.0 == id) => {
                    let &(_, number, code) = self.state.perk_actions.iter().find(|p| p.0 == id).unwrap();
                    match self.state.perk_lock_left(id) {
                        Some(left) => {
                            let name = template_name(id).unwrap_or_default();
                            told(crate::feedback::unable_to_perform_perk(&name, left), &mut self.state.game_lines);
                        }
                        None => {
                            let _ = self.connection.send(&n3::use_perk(self.own, number, code));
                        }
                    }
                }
                other => match crate::actions_data::ACTIONS.iter().find(|a| a.0 == id && a.1 == crate::actions::Kind::Perk && a.3.len() == 4) {
                    // A perk: its id and its four-letter hash name it (the server uses the current target).
                    Some(&(_, _, _, hash, perk_id)) => {
                        let h: [u8; 4] = hash.as_bytes().try_into().unwrap_or([0; 4]);
                        let _ = self.connection.send(&n3::use_perk(self.own, perk_id, h));
                    }
                    None => eprintln!("action {other}: its network message is not captured yet"),
                },
            }
        }
    }

    /// A special attack, Reload or Search.
    pub(super) fn numbered_special(&mut self, n: u32) {
        // (while fighting the special goes at the one fought, not at the selection: 0x100281fc)
        let aim = self.state.fighting.get(&self.own).copied().or(self.target);
        // (the playfield as the viewer's camera asks it, `camera::playfield_line_of_sight`)
        let sight_terrain = self.land.terrain.clone().map(|t| (t, self.motion.offset));
        let sight_ground = self.land.zones.clone().map(|z| crate::vehicle::Ground { zones: z, terrain: self.land.terrain.clone().map(|t| {
            let s = t.height_scale;
            (t, s)
        }), offset: self.motion.offset });
        let sight = |a: [f32; 3], b: [f32; 3]| crate::camera::playfield_line_of_sight(sight_ground.as_ref(), sight_terrain.as_ref(), Some(&*self.land.collision), self.rooms.interior.as_deref(), &self.rooms.shown, None, a, b);
        self.state.selected = self.target;
        match self.state.special_refusal(n, aim, &sight) {
            Some(lines) => {
                for text in lines {
                    told(text, &mut self.state.game_lines);
                }
            }
            None if n == crate::actions::RELOAD => {
                let _ = self.connection.send(&n3::action(self.own, 0xd2));
            }
            None if n == crate::actions::SEARCH => {
                // (FUN_1003fc96: the game's line, then `CharacterAction` 0x42; the effect 0xb01c on the
                // character is not drawn. Until 2026-11-15 this sent 0x66, which no capture had shown.)
                told(crate::feedback::plain("Feedback_SearchingForHiddenObjects"), &mut self.state.game_lines);
                let _ = self.connection.send(&n3::action(self.own, 0x42));
            }
            None => {
                // (FUN_10072d55: the target's own identity, an attackable item's too)
                if let Some(t) = aim {
                    let _ = self.connection.send(&n3::special_attack(self.own, (self.state.types.get(&t).copied().unwrap_or(n3::CHARACTER), t), n));
                }
            }
        }
    }

    /// A tile whose doing a key has presses that key; `false` when the tile is none of these.
    pub(super) fn tile_presses_key(&mut self, number: Option<u32>, camping: bool) -> bool {
        match number {
            Some(3) => {
                self.seen.commands[6] = self.seen.commands[6].wrapping_sub(1);
                true
            }
            Some(0xb | 0x4e) => {
                self.seen.commands[4] = self.seen.commands[4].wrapping_sub(1);
                true
            }
            Some(0x4c | 0x4d) => {
                self.seen.commands[5] = self.seen.commands[5].wrapping_sub(1);
                true
            }
            Some(0x11 | 0x12) => {
                self.seen.walk_toggle = self.seen.walk_toggle.wrapping_sub(1);
                true
            }
            Some(0x51 | 0x52) if camping => {
                let _ = self.connection.send(&n3::action(self.own, n3::STOP_LOGOUT));
                true
            }
            Some(0x51) => {
                self.seen.camp = self.seen.camp.wrapping_sub(1);
                true
            }
            _ => false,
        }
    }

    /// A social action (Gamecode's `N3Msg_DoSocialAction`, 0x10026b4f): none while swimming (the movement's mode 4,
    /// "Feedback_CantDoSocialActionsWhileSwimming"), lounging and sleeping (0x45, 0x44) only sitting
    /// ("Feedback_MustSitToLoungeOrSleep"), else a `SocialActionCmd_t` of the character to the server.
    pub(super) fn social_action(&mut self, keys: &Input) {
        if keys.social.0 != self.seen.social {
            self.seen.social = keys.social.0;
            let id = keys.social.1;
            if let Some(refusal) = crate::actions::social_refusal(self.state.swimming.contains(&self.own), self.sitting, id) {
                self.pending.messages.push(crate::feedback::plain(refusal));
            } else {
                let _ = self.connection.send(&n3::social_action(self.own, id));
            }
        }
    }
}
