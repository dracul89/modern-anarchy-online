//! The server moves the character: within the playfield, or to another.

use super::*;

impl Play {
    /// The server moved us within the playfield (`N3Teleport`, a generated mission's move): at the destination with its
    /// rotation at once, as `n3TeleportIIR_t::Activate` does (`SetRelPosRot`; the camera put back behind the character,
    /// FUN_10022b2d), nothing sent back.
    pub(super) fn set_down_within(&mut self) {
        if let Some((p, q)) = self.state.own_teleport.take() {
            eprintln!("[{:6.1}] the server moved us to {p:?}", self.clock.elapsed().as_secs_f32());
            self.position = p;
            self.heading = 2.0 * q[1].atan2(q[3]);
            self.motion.offset = ground_offset(&self.land.terrain, p);
            self.motion.base = p[1];
            self.motion.airborne = false;
            self.motion.rise = 0.0;
            self.motion.jumping = false;
            self.motion.body_reset = true;
            // (among rooms the destination's room is the character's now: the org headquarters' elevators go
            // between rooms no doorway joins, and the step after took the character back, 2026-11-15)
            self.rooms.placed = true;
        }
    }

    /// Zoning: the server announces the new playfield and where we arrive.
    pub(super) fn zone(&mut self) -> ControlFlow<()> {
        if let Some((playfield, arrival)) = self.state.arrival.take() {
            // (a playfield an `N3Teleport` stopped starts again: in the same playfield too, at the arrival point)
            if self.state.playfield_stopped.take().is_some() && playfield == self.current {
                self.position = arrival;
                self.motion.base = arrival[1];
                self.motion.airborne = false;
                self.motion.rise = 0.0;
                self.motion.jumping = false;
                self.motion.body_reset = true;
                self.rooms.placed = true;
                self.state.entities.insert(self.own, (self.position, 0));
                self.pending.camera = true;
            }
            if playfield != self.current {
                // (a zoning: `TeleportStartedMessage` says "ChangingArea" and the picture stays as it is until the new
                // playfield is drawn, `loading::freeze`; an arrival in the same playfield, as the playfield message at
                // login, draws no new one, so it must not freeze the window)
                self.state.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, crate::feedback::plain("ChangingArea")));
                crate::loading::freeze();
                eprintln!("zoning to playfield {playfield}");
                // (the character is a new one with no missions; the server tells them again)
                self.pending.mission_log.push(crate::missionlog::Arrived::Zoned);
                self.leave_playfield(playfield);
                self.booth_led_to(playfield);
                self.pending.location = Some(self.names.get(&playfield).cloned().unwrap_or_else(|| format!("playfield {playfield}")));
                // (the map's ground picture made from the ground alone, on a thread of its own while the playfield is
                // read: made after it, it held the new playfield back from the window by 0.05 to 0.8 s)
                let (loaded, ground) = std::thread::scope(|scope| {
                    let ground = scope.spawn(|| crate::load_terrain_data(&self.db, playfield).ok().and_then(|t| ground_of(&self.gear_textures, &self.tile_blocks, Some(&t))));
                    let loaded = load_area_with(&self.game_dir, &self.db, playfield, Some(&self.textures));
                    (loaded, ground.join().expect("the map's ground picture"))
                });
                self.enter_playfield(playfield, arrival, loaded);
                self.position = arrival;
                self.motion.offset = ground_offset(&self.land.terrain, arrival);
                self.map = crate::automap::MapBuilder::new(self.land.terrain.as_deref(), arrival, playfield).with_ground(ground.filter(|_| self.land.terrain.is_some()));
                self.pending.map = None;
                self.motion.base = arrival[1];
                self.motion.airborne = false;
                self.motion.rise = 0.0;
                self.state.entities.insert(self.own, (self.position, 0));
                self.state.swimming.clear();
                self.motion.body_reset = true;
                self.motion.jumping = false;
                // Ready again, as the original does after loading.
                if self.connection.send(&n3::ready(self.own)).is_err() {
                    return ControlFlow::Break(());
                }
                // (a new connection, a redirect, asks no stand-up either: the original sends none at a zoning)
            } else {
                // (set down in the playfield it was in: after a death, at the reclaim terminal. The original says it is
                // ready after every playfield message, 52 of the captures' 52, the one after its own death in the same
                // playfield among them; until it does the server takes no move of the character, sends none of its
                // stats and lets it do nothing. This client said so only for another playfield, and a character back
                // from its death in the playfield it died in stood there for the server until the next login: no
                // health told, no heal, no logging off. The user's Maowild, 2026-11-17, twice.)
                eprintln!("set down in the same playfield: ready");
                if self.connection.send(&n3::ready(self.own)).is_err() {
                    return ControlFlow::Break(());
                }
            }
        }
        ControlFlow::Continue(())
    }

    /// What goes with the old playfield.
    pub(super) fn leave_playfield(&mut self, playfield: u32) {
        // (nobody is followed into another playfield, and a walk begun in the old one is over: a target left
        // behind was still followed, to wherever its number stood in the new playfield; seen live 2026-11-10)
        self.travel.following = None;
        self.travel.goto = None;
        self.teleport_try = None;
        // (the server has declined an open shop's trade by then; its window never stays up in the next playfield)
        self.end_shop();
        self.state.bag_items.clear();
        self.state.offered_bags.clear();
        // (a trade's items: the server has declined it, and the new playfield's inventory is told whole)
        self.state.trade_items_gone();
        self.trade.their_items.drain();
        self.current = playfield;
        self.state.playfield = playfield;
        self.state.last_move.clear_all();
        self.state.jumped.clear_all();
        self.state.last_seen.clear_all();
        self.state.speeds.clear_all();
        self.state.names.clear_all();
        // (one's own appearance is kept: the server's full update in the new playfield replaces it, and until
        // that came, the playfield drawn first showed one's own character as the red stand-in box)
        let own_info = self.state.infos.remove(&self.own);
        self.state.infos.clear_all();
        if let Some(info) = own_info {
            self.state.infos.insert(self.own, info);
        }
        self.state.rotations.clear_all();
        self.state.entities.clear();
        self.state.props.clear();
        // (a screenshot's notes listed the last playfield's characters in the next one: seen 2026-11-15)
        crate::shotnotes::clear();
        // (the city's houses go with the playfield: `~PlayfieldAnarchy_t` empties the holder)
        self.state.houses.clear();
        self.state.houses_changed = false;
        // (and the controller's session with them: the window goes)
        self.state.city_changed |= self.state.city.take().is_some();
        self.houses_drawn = false;
        self.pending.keep_camera = false;
        // (the overflow goes with the character's object, made anew empty in the new playfield, and its
        // window with the other containers', FUN_1005aa4f)
        self.state.overflow.clear();
        // (a teleport closes every container window, one's own bags too: GUI.dll's `SlotTeleportStarted`
        // (0x100c7523) deletes each view and sends nothing. The server no longer counts a bag as open after
        // the zoning: an item of it is used only once the bag has been used, opened, again. Until 2026-11-23
        // the bags' windows stayed up and a reopening sent nothing, so a Shadowlands key out of a bag was
        // refused, or accepted to no effect, at the statues past the first zoning; the original's capture
        // uses the bag (inventory place 0x4d) a few seconds before each key.)
        if !self.state.loots.is_empty() {
            self.state.loots.clear();
            self.state.loot_changed = true;
        }
        if !self.state.bags.is_empty() {
            self.state.bags.clear();
            self.state.bags_changed = true;
        }
        self.state.silent_bags.clear();
        // (a new playfield makes the characters anew: their spell queues go and their state flags start again from
        // stat 224, FUN_1004496c)
        self.state.spell_queue = Default::default();
        self.state.state_flags.clear();
        self.state.flag_events.clear();
        self.state.control.clear();
        // (one's own character's PvP periods and district go with it, and the playfield's fight-mode changes with
        // the playfield; updates already sent for the new one wait for its districts)
        self.state.periods = Default::default();
        self.state.own_fight_mode = None;
        self.state.fight_handler = Default::default();
        self.state.fight_updates.retain(|u| u.playfield == playfield);
        self.state.others_stats.clear();
        self.state.in_play.clear();
        // (and their movement starts in its plain mode: whether the server runs a flyer's list again in the new
        // playfield was not seen; the running program or the worn item keeps one's own character flying)
        self.state.flying.clear();
        self.state.crafts.retain(|id, _| *id == self.own);
        self.state.others_nanos.clear();
        self.state.scale_mods.clear();
    }

    /// Zoned from a booth: that booth leads here.
    pub(super) fn booth_led_to(&mut self, playfield: u32) {
        if let Some((pf, booth, when)) = self.near_booth.take() {
            if when.elapsed() < Duration::from_secs(20) && pf != playfield {
                let to = self.names.get(&playfield).cloned().unwrap_or_else(|| format!("playfield {playfield}"));
                // (the sign's word against the server's: said in the log when they differ)
                if let Some(sign) = crate::whompah::sign_at(&self.land.booth_signs, booth[0], booth[2]).filter(|s| pf == self.land.playfield && s.playfield != playfield) {
                    eprintln!("Whom-Pah: the booth of {pf} at ({:.1}, {:.1}) has a sign to {} and led to {playfield}", booth[0], booth[2], sign.playfield);
                }
                // (the booth's destination remembered for the Whom-Pah window; nothing is said)
                if self.destinations.learn(pf, booth[0], booth[2], playfield) {
                    eprintln!("Whom-Pah: this booth leads to {to} (remembered)");
                }
            }
        }
    }

    /// The new playfield, read (or not to be read).
    pub(super) fn enter_playfield(&mut self, playfield: u32, arrival: [f32; 3], loaded: Result<Area, String>) {
        match loaded {
            Ok(area) => {
                (self.land.terrain, self.land.collision, self.land.teleportals, self.land.zones) = (area.terrain, Arc::new(area.collision), area.teleportals, area.zones);
                self.rooms.interior = area.interior.clone();
                self.rooms.state = Default::default();
                self.pending.interior = Some(self.rooms.interior.clone());
                self.rooms.shown = Vec::new();
                self.state.set_static_props(crate::static_props(&self.db, playfield));
                self.state.prop_textures.extend(crate::static_prop_textures(&self.db, playfield));
                self.state.prop_anim.extend(crate::static_prop_anims(&self.db, playfield).into_iter().map(|(k, (play, pos))| (k, (play, pos, Instant::now()))));
                self.state.approach_doors = crate::approach_doors(&self.db, playfield);
                self.state.door_stats = crate::door_stats(&self.db, playfield);
                self.state.door_sounds = table_door_sounds(&self.db, playfield);
                self.state.animated_statels = Arc::new(area.animated);
                self.state.table = crate::table_dynels(&self.db, playfield);
                self.state.table_meshes = crate::table_pick_meshes(&self.db, playfield);
                self.state.mission_kinds = crate::mission_terminals(&self.db, playfield);
                let mut scene = area.scene;
                if self.land.terrain.is_none() && crate::load_rooms(&self.db, playfield).is_none() {
                    // An interior: the floor isn't readable, so lay a plain one at the arrival height.
                    scene.parts.push(floor_part(arrival[0], arrival[2], arrival[1] - 0.03));
                    scene.instances.push((scene.parts.len() - 1, model::IDENTITY));
                }
                self.pending.scene = Some(scene);
                self.land.booths = area.booths;
                self.land.booth_signs = area.booth_signs;
                self.pending.falls = Some(area.falls);
                self.pending.statel_effects = Some(area.statel_effects);
                self.pending.lamps = Some(area.lamps);
                self.land.areas = area.areas;
                self.state.grid = is_grid(&self.land.areas);
                self.land.base_environment = area.base_environment;
                self.land.playfield = playfield;
                self.pending.labels = Some(booth_labels(playfield, &self.land.booths, &self.land.booth_signs, &self.destinations, &self.names));
                self.travel.goto = None;
            }
            Err(e) => {
                eprintln!("can't draw playfield {playfield}: {e}");
                (self.land.terrain, self.land.collision) = (None, Default::default());
                self.pending.scene = Some(Model::default());
                self.pending.falls = Some(Vec::new());
                self.pending.statel_effects = Some(Vec::new());
                self.pending.lamps = Some(Vec::new());
                self.land.booths = Vec::new();
                self.land.booth_signs = Vec::new();
                self.pending.labels = Some(Vec::new());
            }
        }
    }
}
