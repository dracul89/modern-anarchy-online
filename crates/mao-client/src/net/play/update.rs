//! What the window is told, some thirty times a second.

use super::*;

impl Play {
    /// The world as it stands, for the window; the loop ends when there is no window any more.
    pub(super) fn tell_window(&mut self, keys: &Input, step: &Step) -> ControlFlow<()> {
        let Step { walk, .. } = *step;
        self.last_overlay = Instant::now();
        let built = Instant::now();
        self.leave_containers();
        self.state.tick_shock(Instant::now());
        self.others_programs();
        self.effects_made();
        // (characters farther than the setting are not drawn; 0 draws all)
        let reach = keys.char_distance;
        // (by the distance in all three directions, as `n3VisualDynel_t::Run` measures it, N3.dll 0x100199c0)
        let near = |id: u32| reach <= 0.0 || self.state.entities.get(&id).is_none_or(|e| ((e.0[0] - self.position[0]).powi(2) + (e.0[1] - self.position[1]).powi(2) + (e.0[2] - self.position[2]).powi(2)).sqrt() <= reach);
        let (mut model, mut casters, character_parts) = overlay_model(&self.state, &self.state.props, &mut self.characters, &|id| id != self.own && near(id), true, keys.view.as_ref());
        let (own_model, own_casters, _) = overlay_model(&self.state, &self.state.props, &mut self.characters, &|id| id == self.own, false, None);
        self.shown_for = keys.view;
        // (a character that came into sight is drawn when its textures are decoded, beside the game: `newcomers`. What one
        // already drawn puts on is decoded here, on every core, as is everything of one's own character and of the
        // characters of a playfield just entered, behind the loading picture)
        let decoding = Instant::now();
        self.newcomers.keep(|id| self.state.entities.contains_key(&id) || self.state.remains.contains_key(&id));
        let mut decoded = self.textures.prefetch_new(&own_model);
        if self.pending.scene.is_some() {
            self.newcomers.all_drawn(&character_parts);
            decoded += self.textures.prefetch_new(&model);
        } else {
            decoded += self.newcomers.settle(&mut model, &character_parts, &self.textures);
        }
        if decoded > 0 {
            crate::prof::add("net-decode-ahead", decoding.elapsed());
        }
        self.frame_sounds(self.motion.airborne);
        casters.extend(own_casters);
        // (each body's size as it stands, for its name tag and the mouse: `blobshadow::Size`)
        let sizes: std::collections::HashMap<u32, crate::blobshadow::Size> = casters.iter().filter(|c| c.id != 0).map(|c| (c.id, c.size)).collect();
        let bodies: std::collections::HashMap<u32, (crate::blobshadow::Body, Arc<crate::picking::BodyMesh>)> = casters
            .iter()
            .filter(|c| c.id != 0 && c.body.lo != c.body.hi)
            .map(|c| (c.id, (c.body, Arc::new(crate::picking::BodyMesh { posed: c.surface.clone() }))))
            .collect();
        self.tag_heights.retain(|id, _| *id == self.own || self.state.entities.contains_key(id));
        for (id, size) in &sizes {
            crate::nametag::steady_height(&mut self.tag_heights, *id, Some(size.height));
        }
        let mut deforms_landed = Vec::new();
        let (own_velocity, own_turn) = self.own_pace(keys, walk);
        if self.profile && built.elapsed() > Duration::from_millis(4) {
            eprintln!("[profile] overlay_model {:?} ({} parts, {} instances)", built.elapsed(), model.parts.len(), model.instances.len());
        }
        if self.state.stats_changed && std::env::var_os("MAO_STATS").is_some() {
            self.log_stats();
        }
        // (the server's `CastNanoSpell` has no line in the original: its handler, FUN_1007284f → FUN_10051c98, only
        // starts the cast)
        self.state.casts.clear();
        self.state.prune_nanos();
        self.state.tick_lines();
        self.state.tick_timers();
        self.state.refresh_mods(&self.db);
        // (an inspection: the items for the inspect window, the original's `WearView_c` with the identity)
        let inspected_now = self.state.inspected.take().map(|(who, items)| {
            let name = self.state.names.get(&who).map_or_else(String::new, |n| n.0.clone());
            let entries: Vec<mao_net::inventory::Entry> = items.iter().map(|it| mao_net::inventory::Entry { slot: it.slot, flags: 1, count: 1, container: (0, 0), low_id: it.low_id, high_id: it.high_id, quality: it.ql, extra: 0 }).collect();
            (name, crate::gear::from_entries(&self.db, &self.gear_textures, &entries, self.state.stats.get(&0x36).copied().unwrap_or(1)))
        });
        self.save_look();
        let mut chat_lines_now: Vec<crate::chatwindow::Line> = std::mem::take(&mut *CHAT_LINES.lock().unwrap_or_else(|e| e.into_inner()));
        chat_lines_now.extend(std::mem::take(&mut self.state.game_lines));
        // (the feedback lines of the loop's own, in the chat window as the original writes its feedback)
        chat_lines_now.extend(self.pending.messages.drain(..).map(|text| crate::chatwindow::Line::new(crate::chatwindow::Kind::System, text)));
        let friends_now = {
            let buddies = BUDDIES.lock().unwrap_or_else(|e| e.into_inner());
            (buddies.0 != self.seen.friends).then(|| {
                self.seen.friends = buddies.0;
                buddies.1.iter().map(|(&id, (name, online, recent))| crate::friends::Friend { id, name: name.clone(), online: *online, recent: *recent }).collect::<Vec<_>>()
            })
        };
        self.pet_programs();
        let target_nanos = self.target_nanos();
        // (a bag that became the character's after its list came is its own bag, not another's container)
        self.state.claim_own_bags();
        let update = crate::viewer::Update {
            target_nanos,
            keep_camera: std::mem::take(&mut self.pending.keep_camera) && self.pending.scene.is_some(),
            scene: self.pending.scene.take(),
            // (grouped by template and by the colour and size of their own, each with the effect itself when
            // the effects' file has it)
            statel_effects: self.pending.statel_effects.take().map(|list| group_statel_effects(list, self.gfx.as_ref())),
            lamps: self.pending.lamps.take(),
            falls: self.pending.falls.take().map(|feet| (feet, self.gfx.as_ref().and_then(|g| g.visual(0x30d6)))),
            interior: self.pending.interior.take(),
            rooms_shown: self.pending.rooms_shown.take(),
            new_camera: std::mem::take(&mut self.pending.camera),
            model,
            own_model,
            own_velocity,
            own_turn,
            own_steerable: !(self.state.own_dead || self.state.playfield_stopped.is_some() || self.state.own_stunned()),
            own_time: Some(self.last_tick),
            own_floor: self.motion.airborne.then(|| self.floor_under()).flatten(),
            casters,
            character_parts,
            map: self.pending.map.take(),
            stats: std::mem::take(&mut self.state.stats_changed).then(|| {
                let parts = crate::derived::breakdown(&self.state.stats, &self.state.mods_by_source[0], &self.state.mods_by_source[1], &self.state.mods_by_source[2], &self.state.mods_by_source[3]);
                (self.state.names.get(&self.own).map(|n| n.0.clone()).unwrap_or_default(), crate::derived::totals(&parts), parts)
            }),
            towers: std::mem::take(&mut self.state.towers_changed).then(|| self.state.towers.get(&self.state.tower_playfield).cloned().unwrap_or_default()),
            land_map: std::mem::take(&mut self.state.land_map_changed).then(|| self.state.land_map.clone()),
            lc_district: std::mem::take(&mut self.state.lc_district_changed).then(|| self.state.lc_district.clone()),
            map_dots: self.map_dots(),
            // (the playfield map's characters: within 500 of the character, N3Msg_GetMapCharacters)
            pf_dots: self.pf_dots(),
            special_cooldowns: std::mem::take(&mut self.state.special_events),
            auras: Some(self.auras()),
            bursts: Some(self.bursts()),
            shots: Some(self.shots(&mut deforms_landed)),
            strikes: std::mem::take(&mut self.state.strikes),
            jolts: std::mem::take(&mut self.state.jolts),
            landings: std::mem::take(&mut self.state.landings),
            gun_fired: std::mem::take(&mut self.state.gun_fired),
            blade_struck: std::mem::take(&mut self.state.blade_struck),
            special_struck: std::mem::take(&mut self.state.special_struck),
            special_charged: std::mem::take(&mut self.state.special_charged),
            sky_frame: self.state.sky_frame.take(),
            placed_gone: {
                let gone = self.scripts.universal.iter().filter(|u| !u.1.alive()).map(|u| u.0).collect();
                self.scripts.universal.retain(|u| u.1.alive());
                gone
            },
            // (each where its object is now and how it is turned, its frame's x and z axes (`RunFunction` gives the
            // effect's locator the object's `Position` and `Rotation`); the effect itself goes with the first of them)
            placed: self.placed(),
            bolts: std::mem::take(&mut self.state.tower_bolts),
            flares: self.state
                .placed_effects
                .iter()
                .filter_map(|&(id, at, _)| Some(([at[0], at[2], at[1]], mao_formats::gfx::Flare::read(self.gfx.as_ref()?.get(id)?)?)))
                .collect(),
            // (a kind-1006 flare, `_GfxControlFlare1_t`, with the colour SetColor gave it, FUN_100dde25)
            flare1s: std::mem::take(&mut self.state.placed_effects)
                .into_iter()
                .filter_map(|(id, at, colour)| {
                    let mut f = mao_formats::gfx::Flare1::read(self.gfx.as_ref()?.get(id)?)?;
                    if let Some(c) = colour {
                        f.set_colour(c);
                    }
                    Some(([at[0], at[2], at[1]], f))
                })
                .collect(),
            // (the fight lines' floating texts, over their characters: one's own at `position`)
            combat_texts: std::mem::take(&mut self.state.combat_texts)
                .into_iter()
                .filter_map(|(id, text, colour)| {
                    let at = if id == self.own { self.position } else { self.state.shown_place(id)? };
                    Some(([at[0], at[2], at[1]], text, colour, id == self.own))
                })
                .collect(),
            // (`TargetingModule_t`'s tags: the selection's and the attack's indicators, everyone's with `ShowAllNames`)
            nameplates: self.nameplates(),
            ground: self.land.terrain.clone().map(|t| (t, self.motion.offset)),
            zones: self.land.zones.clone(),
            collision: Some(self.land.collision.clone()),
            own: Some(self.position),
            environment: Some(crate::environment::compute(&self.land.areas, self.land.base_environment.as_ref(), self.position, self.state.game_clock.day(), self.state.game_clock.seconds(), self.state.game_clock.day_intensity())),
            daylight: Some(self.state.game_clock.day_intensity()),
            location: self.pending.location.take(),
            labels: self.pending.labels.take(),
            // (what the mouse can point at: `picking`. A built-in object by its mesh, a character by what it wears and
            // holds and by the box its posed CAT mesh fills, an announced object by the model it is drawn with, a
            // moving one in the pose it is drawn in; what has none here is an upright post of its kind's size. An
            // item that is not there for this player (`item_visible`) is left out)
            pickables: Some(self.pickables(&bodies, &sizes)),
            info_urls: std::mem::take(&mut self.state.info_urls),
            open_windows: std::mem::take(&mut self.state.open_windows),
            notices: std::mem::take(&mut self.state.notices),
            browser: self.state.browser.take(),
            chat_lines: chat_lines_now,
            friends: friends_now,
            loot: std::mem::take(&mut self.state.loot_changed).then(|| {
                self.state.loots.iter().map(|l| crate::loot::LootView { own: false, opened: self.state.loot_opened.get(&l.identity).copied().unwrap_or(0), title: self.state.names.get(&l.identity.1).map(|n| n.0.clone()).filter(|n| !n.starts_with("Object ")).unwrap_or_else(|| crate::loot::title(l.identity.0).to_string()), identity: l.identity, handle: l.handle, items: crate::gear::from_entries(&self.db, &self.gear_textures, &l.entries, self.state.stats.get(&0x36).copied().unwrap_or(1)) }).collect()
            }),
            bags: std::mem::take(&mut self.state.bags_changed).then(|| self.own_bags()),
            perk_list: std::mem::take(&mut self.state.perks_changed).then(|| {
                let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
                crate::perks::PerkState { catalog: crate::perks::catalog(&self.db), owned: self.state.perks.clone(), server_offset: self.state.game_clock.server_time() as i64 - unix }
            }),
            programs: std::mem::take(&mut self.state.programs_changed).then(|| crate::nanoprograms::describe(&self.db, &self.gear_textures, &self.state.program_ids)),
            duel: std::mem::take(&mut self.state.duel_events)
                .into_iter()
                .map(|(what, flag, other)| (what, flag, self.state.names.get(&other).map(|n| n.0.clone()).or_else(|| self.state.infos.get(&other).map(|i| i.name.clone())).unwrap_or_default()))
                .collect(),
            specials: {
                let now = self.state.special_numbers();
                (std::mem::take(&mut self.state.specials_changed) | (now != self.state.specials_told)).then(|| {
                    self.state.specials_told = now;
                    crate::actions::describe_specials(&self.db, &self.gear_textures, self.state.specials_told.as_deref().unwrap_or_default())
                })
            },
            perk_actions: std::mem::take(&mut self.state.perk_actions_changed).then(|| {
                let now = Instant::now();
                let locks: BTreeMap<u32, (Instant, f32)> = self.state.perk_locks.iter().filter(|l| l.1.0 > now).map(|(&k, &v)| (k, v)).collect();
                crate::actions::describe_perks(&self.db, &self.gear_textures, &self.state.perk_actions, &locks)
            }),
            gear: self.pending.gear.take(),
            flying: (self.state.own_flying != self.shown.flying).then(|| {
                self.shown.flying = self.state.own_flying;
                self.shown.flying
            }),
            inspected: inspected_now,
            nanos: std::mem::take(&mut self.state.nano_list_changed).then(|| crate::ncu::describe(&self.db, &self.gear_textures, &self.state.nano_times, self.state.nano_times_at.unwrap_or_else(Instant::now))),
            missions: self.pending.missions.take(),
            mission_status: self.pending.mission_status.take(),
            mission_accepted: std::mem::take(&mut self.pending.mission_accepted),
            mail_count: self.pending.mail_count.take(),
            mail_entries: self.pending.mail_entries.take(),
            mail_opened: self.pending.mail_opened.take(),
            shop: self.pending.shop.take(),
            shop_changes: std::mem::take(&mut self.pending.shop_changes),
            npc_chat: std::mem::take(&mut self.pending.npc_chat),
            mission_log: std::mem::take(&mut self.pending.mission_log),
            missions_removed: std::mem::take(&mut self.pending.missions_removed),
            mail_flags: self.pending.mail_flags.take(),
            teleport: self.pending.teleport.take(),
            queue_place: self.state.queue_place.take(),
            laser_tags: self.state.laser_tags.take(),
            battle: std::mem::take(&mut self.state.battle_events),
            checklist: self.state.checklist.take(),
            city: self.pending.city.take(),
            city_map: self.pending.city_map.take(),
            destinations: self.pending.destinations.take(),
            heading: Some(self.heading),
            // (the control center's two target bars, `CCTargetControl_c`'s update FUN_10074349: the friendly one the
            // selection unless it is the one fought, the hostile one the one fought)
            target_bars: Some(self.target_bars()),
            selected: self.target,
            target: self.target.and_then(|t| Some(format!("{}{}  ({:.0} m)", self.state.names.get(&t)?.0, self.state.health.get(&t).map(|(hp, max)| format!("  HP {hp}/{max}")).or_else(|| self.state.last_hp.get(&t).map(|hp| format!("  HP {hp}"))).unwrap_or_default(), ((self.state.position_of(t)?[0] - self.position[0]).powi(2) + (self.state.position_of(t)?[2] - self.position[2]).powi(2)).sqrt()))),
        };
        for (target, d) in deforms_landed {
            self.state.deforms.insert(target, (d, Instant::now()));
        }
        if self.tx.send(update).is_err() {
            return ControlFlow::Break(());
        }
        ControlFlow::Continue(())
    }

    /// How fast the character moves and how fast the turn keys turn it.
    pub(super) fn own_pace(&mut self, keys: &Input, walk: i8) -> ([f32; 3], f32) {
        // (the speed over the time the position itself took: the position is the last step's, `last_tick`, not this
        // moment's, which comes some milliseconds later, after the characters are posed; and the window is told that
        // time too, `own_time`. Timed by the clock as they were built and as they arrived, the character jumped a few
        // centimetres on or back with every update, more the faster it ran, and the camera with it)
        // (and how fast it rises, for its height between the updates: until 2026-12-20 only the way over the ground was
        // carried on, and a jump's height went in the updates' steps; `owntween::rise_pace`)
        let own_velocity = if walk == 0 && keys.strafe == 0 && !self.motion.airborne {
            self.own_rise = 0.0;
            [0.0; 3]
        } else {
            let dt = self.last_tick.duration_since(self.last_own.1).as_secs_f32().max(0.001);
            let free = self.motion.airborne || self.state.own_flying || self.state.swimming.contains(&self.own);
            self.own_rise = crate::owntween::rise_pace(self.own_rise, (self.position[1] - self.last_own.0[1]) / dt, dt, free);
            [(self.position[0] - self.last_own.0[0]) / dt, self.own_rise, (self.position[2] - self.last_own.0[2]) / dt]
        };
        self.last_own = (self.position, self.last_tick);
        // (and how fast the turn keys turn it, for the window to turn the body and the camera on between updates as
        // it moves them on; the mouse's steering it reads itself, `Update::own_steerable`)
        let own_turn = if keys.turn == 0 || keys.face.is_some() {
            0.0
        } else {
            let dt = self.last_tick.duration_since(self.last_own_heading.1).as_secs_f32().max(0.001);
            ((self.heading - self.last_own_heading.0 + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI) / dt
        };
        self.last_own_heading = (self.heading, self.last_tick);
        (own_velocity, own_turn)
    }

    /// The ground under the character, for the window to end a fall at between two updates (`Update::own_floor`): the
    /// playfield's surfaces as the character's vehicle has them; where it has none, a generated dungeon, the tile-map's
    /// ground and the floors of the props' meshes.
    pub(super) fn floor_under(&self) -> Option<f32> {
        const DEPTH: f32 = 50.0;
        let p = self.position;
        match self.land.zones.clone() {
            Some(zones) => {
                let surface = crate::vehicle::Ground { zones, terrain: self.land.terrain.clone().map(|t| {
                    let s = t.height_scale;
                    (t, s)
                }), offset: 0.0 };
                surface.line(p, [p[0], p[1] - DEPTH, p[2]]).map(|(hit, _)| hit[1])
            }
            None => {
                let tiles = self.land.terrain.as_ref().map(|t| t.height_at(p[0], p[2], t.height_scale)).filter(|h| (p[1] - DEPTH..=p[1]).contains(h));
                tiles.into_iter().chain(self.land.collision.floor(p[0], p[2], p[1], 0.0, DEPTH)).reduce(f32::max)
            }
        }
    }

    /// `MAO_STATS`: the character's numbers, for the log.
    pub(super) fn log_stats(&self) {
        let shown = crate::derived::shown(&self.state.stats, &self.state.item_mods);
        let pick = |ids: &[u32]| ids.iter().map(|i| format!("{i:#x}={}", shown.get(i).map_or("-".to_string(), |v| v.to_string()))).collect::<Vec<_>>().join(" ");
        eprintln!("stored: {:?} mods: {:?} perks {} nanos {:?} org {}", [1u32, 0x1b, 0xd6, 0xdd, 0x10, 0x11, 0x12, 0x13, 0x14, 0x15].map(|i| (i, self.state.stats.get(&i).copied())), [1u32, 0xdd, 0x10, 0x12].map(|i| (i, self.state.item_mods.get(&i).copied())), self.state.perks.len(), self.state.nanos, self.state.org_benefits.len());
        for (title, group) in crate::skills::GROUPS {
            eprintln!("skills {title}: {}", crate::skills::rows(group, &shown, "").iter().map(|(_, n, v)| format!("{n}={}", v.map_or("-".to_string(), |v| v.to_string()))).collect::<Vec<_>>().join(", "));
        }
        {
            let parts = crate::derived::breakdown(&self.state.stats, &self.state.mods_by_source[0], &self.state.mods_by_source[1], &self.state.mods_by_source[2], &self.state.mods_by_source[3]);
            for stat in [16u32, 18, 100, 122, 152] {
                eprintln!("parts {stat}: {:?}", parts.get(&stat));
            }
        }
        for e in self.state.worn.iter().filter(|e| !e.is_bag() && e.slot < 64) {
            for action in crate::derived::actions(&self.db, e).iter().filter(|a| matches!(a.kind, 3 | 6 | 8)) {
                let lines = crate::gear::requirement_lines(&action.criteria, &shown);
                let unmet: Vec<_> = lines.iter().filter(|l| l.1 == Some(false)).map(|l| l.0.clone()).collect();
                let unknown = lines.iter().filter(|l| l.1.is_none()).count();
                eprintln!("requirements slot {} item {} action {}: {} conditions, unmet {:?}, unjudged {}", e.slot, e.low_id, action.kind, lines.len(), unmet, unknown);
            }
        }
        eprintln!("running nanos (id, ms left): {:?}; NCU {:?} of {:?}", self.state.nano_times, shown.get(&180), shown.get(&181));
        eprintln!("worn: {:?}", self.state.worn.iter().map(|e| (e.slot, e.low_id, e.high_id, e.quality)).collect::<Vec<_>>());
        eprintln!("stats: {} stored, {} modifiers; {}", self.state.stats.len(), self.state.item_mods.len(), pick(&[0x1b, 0x01, 0xd6, 0xdd, 0x36, 0x34, 0x39, 0x15e, 0x28, 0xb2, 0xa9, 0x5b]));
    }

    /// What the character looks like is written down for the character screen.
    pub(super) fn save_look(&mut self) {
        if let (Some(info), Some(name)) = (self.state.infos.get(&self.own), self.state.names.get(&self.own).map(|n| n.0.clone()).filter(|n| !n.is_empty())) {
            let look = crate::look::Look { name, breed: info.breed, sex: info.sex, clothes: info.clothes.clone(), textures: info.textures.clone(), gear: self.state.equipment.get(&self.own).cloned().unwrap_or_default() };
            if self.saved_look.as_ref() != Some(&look) {
                crate::look::save(&look);
                self.saved_look = Some(look);
            }
        }
    }
}
