//! What the network thread sent since the last frame: every update counts, and the last one's picture is drawn.
use super::*;

impl App {
    /// Takes in what came since the last frame.
    pub(super) fn take_updates(&mut self, event_loop: &ActiveEventLoop) {
        let Some(live) = &mut self.live else { return };
        // Every update counts; the last one's picture is drawn.
        let mut updates: Vec<Update> = live.overlays.try_iter().collect();
        // The game's connection thread ends with the connection: the server logged the character out, or
        // the thread failed, which is told once the window is gone.
        if matches!(live.overlays.try_recv(), Err(std::sync::mpsc::TryRecvError::Disconnected)) && !self.logged_out {
            self.logged_out = true;
            self.connection_failed = live.connection.take().and_then(crate::crash::panic_of);
            event_loop.exit();
        }
        for u in &mut updates {
            self.hud.target = u.target.take();
            self.hud.selected = u.selected;
            if let Some(bars) = u.target_bars.take() {
                self.hud.target_bars = bars;
            }
            if let Some(d) = u.destinations.take() {
                self.hud.destinations = Some(d);
            }
            self.update_windows(u);
            self.update_hud(u);
            self.update_effects(u);
            if let Some(labels) = u.labels.take() {
                self.hud.labels = labels.into_iter().map(|(p, text)| Label { world: mao_render::glam::Vec3::from(p), text }).collect();
            }
        }
        // (a scene, an environment or a daylight comes once, in one update: one that came before the last must
        // not be lost with it, or a zoning's new playfield is never drawn and the loading screen stays)
        let (mut scene, mut environment, mut daylight) = (None, None, None);
        // (a new camera unless every scene of the lot is the same playfield again)
        let mut keep_camera = true;
        for u in updates.iter_mut() {
            if let Some(s) = u.scene.take() {
                scene = Some(s);
                keep_camera &= u.keep_camera;
            }
            if let Some(e) = u.environment.take() {
                environment = Some(e);
            }
            if let Some(d) = u.daylight.take() {
                daylight = Some(d);
            }
        }
        let latest = updates.into_iter().last();
        if let Some(mut update) = latest {
            (update.scene, update.environment, update.daylight) = (scene, environment, daylight);
            update.keep_camera = keep_camera && update.scene.is_some();
            self.newest_hud(&mut update);
            self.newest_world(update);
        }
    }

    /// An update's news for the interface's windows.
    pub(super) fn update_windows(&mut self, u: &mut Update) {
        let Some(ui) = self.state.as_mut().and_then(|w| w.ui.as_mut()) else { return };
        if let Some(offers) = u.missions.take() {
            ui.mission.set_offers(offers);
        }
        if let Some(status) = u.mission_status.take() {
            ui.mission.status = status;
        }
        if std::mem::take(&mut u.mission_accepted) {
            ui.mission.accepted();
        }
        if let Some(entries) = u.mail_entries.take() {
            ui.mail.set_entries(entries);
        }
        if let Some(opened) = u.mail_opened.take() {
            ui.mail.opened = Some(opened);
        }
        for url in std::mem::take(&mut u.info_urls) {
            ui.info.show_url(&url);
        }
        for which in std::mem::take(&mut u.notices) {
            ui.notice(which);
        }
        for name in std::mem::take(&mut u.open_windows) {
            match name {
                // (the laser target's window is the orbital attack's or the airstrike's)
                "laser" => ui.laser.show_kind(false),
                "airstrike" => ui.laser.show_kind(true),
                _ => {
                    ui.set_window(name, true);
                }
            }
        }
        if let Some(request) = u.browser.take() {
            ui.browser.show_page(request);
        }
        if let Some(state) = u.shop.take() {
            ui.shop.set(state);
        }
        for change in std::mem::take(&mut u.shop_changes) {
            ui.shop.apply(change);
        }
        for what in std::mem::take(&mut u.mission_log) {
            ui.mission_log.arrived(what);
        }
        for id in std::mem::take(&mut u.missions_removed) {
            ui.mission_log.remove(id);
        }
        if !u.npc_chat.is_empty() {
            ui.npc_chat.own_name = self.hud.character_name.clone();
            for event in std::mem::take(&mut u.npc_chat) {
                ui.npc_chat.apply(event);
            }
        }
        if let Some((id, flags)) = u.mail_flags.take() {
            ui.mail.set_flags(id, flags);
        }
        if let Some(rows) = u.teleport.take() {
            ui.teleport.set(rows);
        }
        if let Some(place) = u.queue_place.take() {
            ui.signup.set_place(place);
        }
        if let Some(tags) = u.laser_tags.take() {
            ui.laser.set(tags);
        }
        for event in std::mem::take(&mut u.battle) {
            // (an arrival and an invitation close the signup terminal)
            if ui.battle.apply(event) {
                ui.signup.open = false;
            }
        }
        if let Some(flags) = u.checklist.take() {
            let line = ui.tower.set_flags(flags);
            ui.tower.pending.extend(line);
        }
        if let Some(session) = u.city.take() {
            ui.city_terminal.set(session);
        }
        if let Some(data) = u.city_map.take() {
            ui.city_terminal.set_map(data);
        }
        if let Some(n) = u.mail_count.take() {
            ui.mail.count = Some(n);
        }
    }

    /// An update's lists for the heads-up display.
    pub(super) fn update_hud(&mut self, u: &mut Update) {
        let Some(w) = self.state.as_mut() else { return };
        if let Some((name, stats, parts)) = u.stats.take() {
            self.hud.character_name = name;
            self.hud.stats = stats;
            self.hud.stat_parts = parts;
        }
        if let (Some(patch), Some(ui)) = (u.map.take(), w.ui.as_mut()) {
            if let Some(pf) = patch.playfield {
                self.hud.playfield = pf;
            }
            ui.automap.apply(patch);
        }
        if let Some(ui) = w.ui.as_mut() {
            for line in std::mem::take(&mut u.chat_lines) {
                ui.chat.log = true;
                ui.chat.push(line);
            }
        }
        if let Some(loot) = u.loot.take() {
            self.hud.loot = loot;
        }
        if let Some(bags) = u.bags.take() {
            self.hud.bags = bags;
        }
        if let Some(perks) = u.perk_list.take() {
            self.hud.perk_state = perks;
        }
        if let Some(programs) = u.programs.take() {
            self.hud.programs = programs;
        }
        if let Some(perks) = u.perk_actions.take() {
            crate::actions::set_perks(&perks);
            self.hud.perk_actions = perks;
        }
        for (what, flag, name) in u.duel.drain(..) {
            // (a challenge puts its box up: received, or one's own sent; anything else takes it down)
            self.hud.duel = (self.hud.duel.0.wrapping_add(1), (what == 0).then(|| (flag == 0, name.clone())));
        }
        if let Some(specials) = u.specials.take() {
            self.hud.specials = Some(specials);
        }
        if let Some(friends) = u.friends.take() {
            self.hud.friends = friends;
        }
        if let Some(items) = u.gear.take() {
            self.hud.gear = items;
        }
        if let Some(flying) = u.flying.take() {
            self.hud.flying = flying;
            if !flying {
                self.keys.pitch = 0.0;
            }
        }
        if let Some((name, items)) = u.inspected.take() {
            self.hud.inspected = (self.hud.inspected.0 + 1, name, items);
        }
        if let Some(nanos) = u.nanos.take() {
            self.hud.nanos = nanos;
        }
        if let Some(lists) = u.target_nanos.take() {
            self.hud.target_nanos = lists;
        }
        if let Some(name) = u.location.take() {
            self.hud.location = name;
        }
        if let Some(p) = u.pickables.take() {
            self.hud.pickables = p;
        }
        if let Some(ui) = w.ui.as_mut() {
            let now = ui.now();
            for (stat, seconds) in std::mem::take(&mut u.special_cooldowns) {
                ui.hotbars.set_special_cooldown(stat, seconds as f64, now);
                crate::actions::set_lock(stat, seconds);
            }
        }
        if let Some(auras) = u.auras.take() {
            self.auras = auras;
        }
    }

    /// An update's effects: the shots, casts, flares, strikes and the playfield's own.
    pub(super) fn update_effects(&mut self, u: &mut Update) {
        // (each effect made only while its category is on: Gamecode's `isEffectInCategoryActive`, the
        // option panel's Effects switches; a shot's trail and flash are the tracers', a cast's the nano
        // effects', a lone flare and a landing others', a strike the environment's)
        let shown = crate::prefs::effect_category_active;
        for shot in u.shots.take().unwrap_or_default() {
            if shown(crate::prefs::TRACERS) {
                // (a wreck in its hit is made as the hit lands, at its own start in the hit's sequence)
                let flight = if shot.from != shot.to { crate::effects::FLIGHT } else { 0.0 };
                for (wreck, start) in shot.hit.as_ref().map(crate::effects::visual_wrecks).unwrap_or_default() {
                    self.wrecks_due.push((std::time::Instant::now() + std::time::Duration::from_secs_f32((flight + start).max(0.0)), shot.to, wreck.clone()));
                }
                self.shots.push((std::time::Instant::now(), shot));
            }
        }
        for cast in u.bursts.take().unwrap_or_default() {
            if shown(crate::prefs::NANO) {
                self.bursts.push((std::time::Instant::now(), cast));
            }
        }
        for bolt in std::mem::take(&mut u.bolts) {
            if shown(crate::prefs::TRACERS) {
                self.bolts.push(bolt);
            }
        }
        for (at, flare) in std::mem::take(&mut u.flares) {
            if shown(crate::prefs::OTHERS) {
                self.flares.push((std::time::Instant::now(), at, flare));
            }
        }
        for (at, flare) in std::mem::take(&mut u.flare1s) {
            if shown(crate::prefs::OTHERS) {
                let salt = at.iter().fold(self.flare1s.len() as u32, |h, v| h.rotate_left(7) ^ v.to_bits());
                self.flare1s.push((std::time::Instant::now(), at, flare, salt));
            }
        }
        if let Some(lamps) = u.lamps.take() {
            self.lamps = lamps;
        }
        if let Some(list) = u.statel_effects.take() {
            self.statel_effects = list.into_iter().map(|(visual, places)| (std::time::Instant::now(), visual, places)).collect();
        }
        if let Some((feet, visual)) = u.falls.take() {
            self.falls = visual.filter(|_| !feet.is_empty()).map(|v| (std::time::Instant::now(), feet.into_iter().map(|p| [p[0], p[2], p[1]]).collect(), v));
        }
        let ground = self.ground.clone();
        for (mut at, seed) in std::mem::take(&mut u.strikes) {
            if shown(crate::prefs::ENVIRONMENT) {
                // (the client's own lightning: struck nearer the character, and half the time a second
                // strike close by a moment later, `crate::fxtest::queue`)
                if self.settings.modern_lightning {
                    let o = self.own_base;
                    at = [o[0] + (at[0] - o[0]) * MODERN_NEARER, at[1], o[2] + (at[2] - o[2]) * MODERN_NEARER];
                    let u = |k: u32| crate::lightning::unit(seed, k);
                    if u(90) < 0.55 {
                        let next = [at[0] + (u(92) - 0.5) * 300.0, at[1], at[2] + (u(93) - 0.5) * 300.0];
                        crate::fxtest::queue(0.35 + 1.4 * u(91), crate::fxtest::Place::At(next), seed ^ 0x5bd1_e995);
                    }
                }
                self.sky.strike(at, seed, &|x, z| ground.as_ref().map(|(t, o)| t.height_at(x, z, t.height_scale) + o));
            }
        }
        if let Some(f) = u.sky_frame.take() {
            self.fxs_frame = Some(f);
        }
        for (key, at, turn, visual) in std::mem::take(&mut u.placed) {
            match (self.placed.get_mut(&key), visual) {
                (Some(p), _) => (p.1, p.3) = (at, turn),
                (None, Some(visual)) => {
                    self.placed.insert(key, (std::time::Instant::now(), at, visual, turn));
                }
                (None, None) => {}
            }
        }
        for key in std::mem::take(&mut u.placed_gone) {
            self.placed.remove(&key);
            self.placed_trails.remove(&key);
        }
        // (a gun's rounds: kept while either of their switches is on; each part is hidden by its own as it is drawn)
        let rounds = std::mem::take(&mut u.gun_fired);
        if shown(crate::prefs::MUZZLE) || shown(crate::prefs::TRACERS) {
            self.gun_fired.extend(rounds);
        }
        // (the melee energy weapons' hits: their sparks go with the tracers)
        let struck = std::mem::take(&mut u.blade_struck);
        if shown(crate::prefs::TRACERS) {
            self.blade_struck.extend(struck);
        }
        // (the melee specials' blows go with the tracers too, Dimach's gathering light with the muzzle flashes)
        let blows = std::mem::take(&mut u.special_struck);
        if shown(crate::prefs::TRACERS) {
            self.special_struck.extend(blows);
        }
        let lights = std::mem::take(&mut u.special_charged);
        if shown(crate::prefs::MUZZLE) {
            let now = std::time::Instant::now();
            self.special_charges.extend(lights.into_iter().map(|(id, seed)| (now, id, seed)));
        }
        for at in std::mem::take(&mut u.landings) {
            if shown(crate::prefs::OTHERS) {
                self.sky.landing(at, &|x, z| ground.as_ref().map(|(t, o)| t.height_at(x, z, t.height_scale) + o));
            }
        }
        // (a strike near shakes the view, as the original's does, unless the setting says not to)
        for level in std::mem::take(&mut u.jolts) {
            if self.settings.lightning_shake {
                self.quake.jolt(level);
            }
        }
    }

    /// The last update's news for the heads-up display.
    pub(super) fn newest_hud(&mut self, update: &mut Update) {
        // (the first world update after logging in: the world is in, and the loading screen goes once
        // the window shows it, `StartClosingLoadscreenMessage`: see `LOAD_CLOSED`; the login's playfield
        // was drawn before the window opened, so no scene comes with it)
        self.world_in = true;
        self.hud.position = update.own;
        self.hud.heading = self.heading;
        self.hud.map_dots = std::mem::take(&mut update.map_dots);
        self.hud.pf_dots = std::mem::take(&mut update.pf_dots);
        if let Some(towers) = update.towers.take() {
            self.hud.towers = towers;
        }
        if let Some(map) = update.land_map.take() {
            self.hud.land_map = map;
        }
        if let Some(info) = update.lc_district.take() {
            self.hud.lc_district = info;
        }
        self.hud.nameplates = std::mem::take(&mut update.nameplates);
        self.own_tag_height = self.hud.nameplates.iter().find(|t| t.own).map(|t| t.at[2]);
        let now = std::time::Instant::now();
        for (at, text, colour, own) in std::mem::take(&mut update.combat_texts) {
            self.hud.combat_texts.push(crate::ui::CombatText { world: mao_render::glam::Vec3::from(at), text, colour, own, born: now });
        }
        self.hud.combat_texts.retain(|t| t.born.elapsed().as_secs_f32() < crate::ui::COMBAT_TEXT_LIFE);
        self.hud.first_person = self.steering.is_first_person();
    }

    /// The last update's world: the playfield when it is a new one, the characters, and where the player's own stands.
    pub(super) fn newest_world(&mut self, mut update: Update) {
        let Some(w) = self.state.as_mut() else { return };
        if let Some(h) = update.heading {
            self.heading = h;
            if !self.behind_set {
                self.behind_set = true;
                w.camera.yaw = yaw_behind(h);
            }
        }
        self.ground = update.ground.take();
        self.zones = update.zones.take();
        if let Some(c) = update.collision.take() {
            self.collision = Some(c);
        }
        if let Some(interior) = update.interior.take() {
            self.interior = interior;
            self.room_hint = None;
            self.rooms_shown = Vec::new();
            self.steering.attractor = None;
        }
        if let Some(shown) = update.rooms_shown.take() {
            self.rooms_shown = shown;
        }
        if let Some(e) = update.environment.take() {
            self.environment = e;
        }
        if let Some(d) = update.daylight.take() {
            self.daylight = d;
        }
        if let Some(model) = &update.scene {
            let uploading = std::time::Instant::now();
            w.scene = w.renderer.upload(&w.gpu, model, &mut |k, i| self.textures.get_for_upload(k, i));
            profile!("[profile] area scene upload {:?} ({} parts)", uploading.elapsed(), model.parts.len());
            w.scene.fog = fog_for(self.settings.view_distance);
            // (the world is in: the loading screen goes, `StartClosingLoadscreenMessage`)
            crate::loading::done();
        }
        let own_started = std::time::Instant::now();
        // (into the last update's buffers where the parts kept their sizes: `Renderer::reupload`)
        w.renderer.reupload_follow(&w.gpu, &mut w.scene, &update.own_model, &mut |k, i| self.textures.get_for_upload(k, i));
        crate::prof::add("upload-own", own_started.elapsed());
        // (shown from the next frame on as what the window had, on its way to this pose: `owntween`; not a body in
        // another playfield or set down elsewhere)
        let fresh = update.scene.is_some() || update.new_camera;
        self.own_tween.arrive(std::mem::take(&mut update.own_model), update.own_time, own_started, fresh);
        self.casters = std::mem::take(&mut update.casters);
        self.character_parts = std::mem::take(&mut update.character_parts);
        // (a playfield entered, the first one too: the original makes a new camera behind the character;
        // the same when the server sets the character down elsewhere in the playfield it is in, which is
        // the playfield's message again and so the original's `SetMainDynel` again: until 2026-11-11 the
        // old camera was left to find its way from where the character died)
        // (the wrecks standing in the playfield left are not this one's)
        if update.scene.is_some() && !update.keep_camera {
            self.wrecks.clear();
            self.wrecks_due.clear();
        }
        if let (true, Some(p)) = ((update.scene.is_some() && !update.keep_camera) || update.new_camera, update.own) {
            self.steering.create(p, self.heading);
        }
        if let Some(p) = update.own {
            self.own_base = p;
            self.own_velocity = update.own_velocity;
            (self.own_turn, self.own_steerable) = (update.own_turn, update.own_steerable);
            // (from when the character was there, not from when the update is read, a frame or two later:
            // see `Update::own_time`)
            self.own_at = update.own_time.unwrap_or_else(std::time::Instant::now);
            // (and its height: what the update gives for this moment, for the height shown to meet)
            self.own_floor = update.own_floor;
            self.own_height.arrive(crate::owntween::carried(p[1], update.own_velocity[1], self.own_at.elapsed().as_secs_f32().min(0.12), update.own_floor), fresh);
        }
        let uploading = std::time::Instant::now();
        w.renderer.reupload_overlay(&w.gpu, &mut w.scene, &update.model, &mut |k, i| self.textures.get_for_upload(k, i));
        crate::prof::add("upload-overlay", uploading.elapsed());
        if std::env::var_os("MAO_PROFILE").is_some() && uploading.elapsed() > std::time::Duration::from_millis(2) {
            eprintln!("[profile] overlay upload {:?}", uploading.elapsed());
        }
    }
}
