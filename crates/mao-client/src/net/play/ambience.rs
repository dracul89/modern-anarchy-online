//! The sound of the place: its music, its weather and the combat music.

use super::*;

impl Play {
    /// The sound system's frame (AFCM's frame processor: `SandyInterfaceModule_t::FrameProcess`), heard from the
    /// character (FUN_100b1f3c: `SetListenerRotPos` with the controlled dynel's global position).
    pub(super) fn sound_frame(&mut self, dt: f32) {
        crate::audio::with(|m| {
            m.set_listener(self.position);
            m.frame_process(dt);
        });
    }

    /// The district's music and the environment's sounds, and the fight's report for the combat music.
    pub(super) fn ambience(&mut self) {
        // (the district's music each second: FUN_100b72bf → `ActivateEnvZone`)
        if self.ambience.tick.elapsed() >= Duration::from_secs(1) {
            self.ambience.tick = Instant::now();
            if self.ambience.districts.as_ref().is_none_or(|d| d.0 != self.current) {
                // (a new playfield: its own overrides)
                if self.ambience.districts.is_some() {
                    self.state.music_overrides.clear();
                }
                self.ambience.districts = Some((self.current, crate::sounds::DistrictMap::load(&self.db, self.current).map(std::sync::Arc::new)));
                self.state.district_map = self.ambience.districts.as_ref().and_then(|d| d.1.clone());
                // (FUN_1011f406: the land-control map is read with the area and district info)
                let object = self.db.get(mao_formats::resource::Id { kind: mao_formats::landcontrolmap::KIND, instance: self.current }).ok().flatten();
                self.state.land_map = object.and_then(|o| mao_formats::landcontrolmap::parse(&o)).map(std::sync::Arc::new);
                self.state.land_map_changed = true;
            }
            // (the district info under the map's land-control view, which GUI.dll's FUN_100eb04b asks for twice a second)
            let info = self.ambience.districts.as_ref().and_then(|d| d.1.as_ref()).and_then(|d| d.land_control_info(self.position, self.rooms.state.current));
            if info != self.state.lc_district {
                self.state.lc_district = info;
                self.state.lc_district_changed = true;
            }
            // (the fight mode of the district the character stands in, through the playfield's handler: a change tells the
            // district's suppression line and starts or ends the PvP periods, FUN_1003f6e6 → FUN_1003f5b2 → FUN_1003f4a3)
            let own_district = self.ambience.districts.as_ref().and_then(|d| d.1.as_ref()).and_then(|d| d.district_at(self.position, self.rooms.state.current));
            self.state.apply_fight_updates(self.current, self.ambience.districts.as_ref().and_then(|d| d.1.as_deref()), own_district);
            let mode = own_district.map(|found| self.state.district_fight_mode(found));
            self.state.own_land_control = own_district.is_some_and(|d| d.control.0 > 0);
            if mode != self.state.own_fight_mode {
                let old = self.state.own_fight_mode.unwrap_or(-1);
                self.state.own_fight_mode = mode;
                self.state.own_fight_mode_changed(old, mode.unwrap_or(-1));
            }
            // (the grace's and the disgrace's timed flags, FUN_10059e90)
            let ended = self.state.periods.tick(Instant::now());
            self.state.feedback_lines(ended);
            self.ambience.weather = crate::environment::compute(&self.land.areas, self.land.base_environment.as_ref(), self.position, self.state.game_clock.day(), self.state.game_clock.seconds(), self.state.game_clock.day_intensity()).weather;
            // (FUN_100b1f3c: the expansion flag, set once the character's stat 389 has bit 0)
            self.state.expansion |= self.state.stats.get(&389).is_some_and(|s| s & 1 != 0);
            let expansion = self.state.expansion;
            let (overrides, now) = (&mut self.state.music_overrides, self.state.game_clock.server_time());
            let over = |name: &str| {
                // (FindLayerID of a named override, when the sound system is up)
                let o = overrides.get(name, now).filter(|o| !o.is_empty())?;
                crate::audio::with(|m| m.find_layer(&o))
            };
            let music = self.ambience.districts.as_ref().and_then(|d| d.1.as_ref()).and_then(|d| d.music(self.position, self.rooms.state.current, self.state.game_clock.time().0, &self.ambience.weather, expansion, over));
            if let Some((district, layer)) = music {
                crate::audio::with(|m| m.activate_env_zone(district, layer));
            }
            self.ambience.district = music.map(|m| m.0);
        }
        // (the environment's sounds each frame, FUN_100becbe: the district's background by the time of day, the rain)
        if let Some(district) = self.ambience.district {
            for id in crate::ambience::background(self.state.game_clock.seconds(), district) {
                crate::ambience::play(id, 1.0);
            }
        }
        let (rain, volume) = crate::ambience::rain(&self.ambience.weather);
        crate::ambience::play(rain, volume);
        // (the lightning's thunder, FUN_100b9da8: `PlayEnvSound(NearLightning, origin, 0, volume, 0, deferral, 100)`)
        {
            let zone_side = self.ambience.districts.as_ref().and_then(|d| d.1.as_ref()).and_then(|d| d.zone_side());
            let now = self.state.game_clock.seconds();
            let thunder = self.ambience.lightning.get_or_insert_with(|| crate::ambience::Lightning::new(now)).frame(&self.ambience.weather, now, self.position, zone_side);
            for t in thunder {
                let id = mao_formats::sound::sound_id("SM_Sandy_Env_NearLightning");
                crate::audio::with(|m| m.play_env_sound(id, [0.0; 3], 0.0, t.volume, 0, t.defer, 100));
                self.state.strikes.push((t.at, t.seed));
                self.state.jolts.extend(t.jolt);
            }
        }
        // (the fight's report for the combat music, FUN_10059c7d: the character's health in percent of its maximum, at
        // least 1 while alive, its stat 421, side (33), instance, not an NPC, and level (54))
        {
            let stat = |s: u32| self.state.stats.get(&s).copied().unwrap_or(0);
            let (health, max) = (stat(27), stat(1));
            if max != 0 {
                let mut percent = ((health as f64 / max as f64) * 100.0) as i64;
                percent = percent.min(100);
                if percent < 1 && health > 0 {
                    percent = 1;
                }
                crate::audio::with(|m| m.combat_update(true, percent as i32, stat(421) as i32, stat(33) as i32, self.own as i32, false, stat(54) as i32));
            }
        }
    }
}
