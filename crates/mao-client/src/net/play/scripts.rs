//! The effect scripts (`fxs`).

use super::*;

impl Play {
    /// The effect scripts (`fxs`): the playfield's tweaks once it is current (PlayfieldInit FUN_100b2478: FUN_100b1e95's
    /// `LoadPFTweakData` with the environment the playfield's own environment data names, `playfield::sky_scripts` —
    /// then the automatic-run objects), Notum Wars merged in (FUN_100b1f3c: `SetExpansion` of stat 389 once), the script events
    /// (FUN_10130a1b), then the frame (`VisualEnvFX_t::FrameProcess` from FUN_100b05b4: FXS's frame, then the game
    /// interface's variables: the day time is the clock's seconds over its pace, the server's clock, the character's
    /// place as the eye's; no storm, precipitation or wind) and the sounds it played.
    pub(super) fn effect_scripts(&mut self, dt: f32) {
        if self.scripts.playfield != Some(self.current) {
            // (the old playfield's objects die with it: FUN_100b2972's `FXS_t::DeleteInstance`)
            if self.scripts.playfield.is_some() {
                crate::fxs::reset();
                self.scripts.expansion = false;
            }
            self.scripts.playfield = Some(self.current);
            self.scripts.visuals.clear();
            crate::fxs::set_data_path(&Path::new(&self.game_dir).join("cd_image"));
            let sky = mao_formats::playfield::sky_scripts(self.land.terrain.is_some(), self.land.base_environment.map_or(0, |e| e[18]));
            crate::fxs::load_playfield(sky.playfield.unwrap_or(self.current), sky.environment);
            crate::fxs::start_automatic();
        }
        if self.state.expansion && !self.scripts.expansion {
            self.scripts.expansion = true;
            crate::fxs::set_expansion(self.state.stats.get(&389).copied().unwrap_or(0) as u32);
        }
        for iir in std::mem::take(&mut self.state.script_events) {
            let now = self.state.game_clock.server_time();
            let start = self.state.music_overrides.script(&iir, now, crate::fxs::has_event());
            let text = mao_formats::ldb::format(&iir.script, &[mao_formats::ldb::Arg::Int(iir.length as i64), mao_formats::ldb::Arg::Int(start as i64)]);
            if iir.kind != 3 {
                crate::fxs::script_event(iir.kind, &text, iir.place, self.position, now, &mut self.scripts.rand);
            }
        }
        // (`/fxscript`: the typed lines, each through the scripts' signal as the original's command sends it; nothing
        // is said of what came of it)
        for line in std::mem::take(&mut *FXS_COMMANDS.lock().unwrap_or_else(|e| e.into_inner())) {
            crate::fxs::command(line.as_bytes());
        }
        crate::fxs::frame_process();
        let (system_time, system_second) = self.state.game_clock.server_clock();
        // (FUN_100b8cf3's suns at the clock's seconds into the day; the weather's clouds and storm as FUN_100becbe gives
        // them the frame block: +0xf0 the strongest precipitation, +0xf4 entry 0, +0x114 entry 2, +0x1134)
        let (sun1, sun2) = crate::fxs::sun::rotations(self.state.game_clock.seconds());
        let w = self.ambience.weather;
        let (wind, base) = self.scripts.wind.raw();
        let high_wind = [0.004 * (wind[0] + base[0]) * dt * 0.5, 0.004 * (wind[2] + base[2]) * dt * 0.5];
        self.scripts.wind.advance(w[7], dt);
        // (FUN_100b8e6f, with Notum Wars: the eye's offset on the planet from the headquarters)
        let offset_from_hq = if self.state.expansion { crate::fxs::planet::offset_from_hq(self.current, self.position) } else { [0.0; 2] };
        self.state.game_clock.publish();
        crate::fxs::set_game(&crate::fxs::Game {
            delta_time: dt,
            day_time: self.state.game_clock.seconds() / crate::gametime::PACE,
            system_time,
            system_second,
            camera_position: self.position,
            camera_rotation: [0.0, 1.0, 0.0, 0.0],
            storm: w[3].max(w[4]).max(w[5]).max(w[6]),
            precipitation: w[0],
            thick_clouds: w[2],
            cloud_transparency: 1.0 - w[2] / 2.333,
            high_wind,
            offset_from_hq,
            sun1,
            sun2,
            ..Default::default()
        });
        for s in crate::fxs::take_sounds() {
            let r = crate::fxs::math::round;
            crate::audio::with(|m| m.play_game_sound(s.id, s.pos, s.f10, s.volume, s.i18, s.f1c, r(s.f20), r(s.f24), r(s.f28) as u16 as u32, s.vel));
        }
        let started = crate::fxs::take_started();
        if std::env::var_os("MAO_FXS").is_some() {
            for (fxid, o) in &started {
                eprintln!("fxs: effect {fxid} started ({:x})", o.name);
            }
        }
        self.universal_effects(&started);
        self.scripts.visuals.start(started);
        // (the frame block the single clouds read: the eye — the character's place here —, `GameSunDirection` toward the two
        // suns together, the storm and the clouds)
        let (s1, s2) = crate::fxs::sun::places(self.state.game_clock.seconds());
        let sky = crate::fxs::clouds::Sky {
            camera: self.position,
            sun_direction: crate::fxs::math::with_len(&crate::fxs::math::add(&s1, &s2), 1.0),
            storm: w[3].max(w[4]).max(w[5]).max(w[6]),
            thick_clouds: w[2],
            ground: None,
            wind: [high_wind[0], 0.0, high_wind[1]],
        };
        self.state.sky_frame = Some(self.scripts.visuals.frame(&sky));
        for m in crate::fxs::take_messages() {
            if std::env::var_os("MAO_FXS").is_some() {
                eprintln!("fxs: {m}");
            }
        }
    }

    /// A mesh object's universal effects: `universal_effects`. Each goes with its object from then on, as the
    /// original's stays on its connector while `RunFunction` gives it the object's `Position` every frame, and
    /// ends with the object. The connector's own place on the mesh is not taken: the meshes that carry one are
    /// small.
    pub(super) fn universal_effects(&mut self, started: &[(u32, crate::fxs::Obj)]) {
        for (fxid, o) in started {
            if *fxid != 4 {
                continue;
            }
            let Some(mesh) = o.variable_named("Mesh").and_then(|v| crate::fxs::string_of(&v)) else { continue };
            let effects = self.scripts.mesh_effects.entry(mesh.clone()).or_insert_with(|| self.scripts.index.as_ref().map_or(Vec::new(), |index| universal_effects(&self.db, index, &mesh)));
            if effects.is_empty() {
                continue;
            }
            let at = o.variable_named("Position").map_or(self.position, |v| crate::fxs::vector_of(&v));
            for effect in effects.iter() {
                if std::env::var_os("MAO_FXS").is_some() {
                    eprintln!("fxs: universal effect {effect} of {mesh} at {at:?}");
                }
                if let Some(g) = self.gfx.as_ref() {
                    for s in crate::sounds::effect_sounds(g, *effect) {
                        crate::audio::with(|m| m.play_sound_command(s.id, at, s.velocity, s.volume, s.range, s.delay, s.defer, s.pitch));
                    }
                }
                self.scripts.universal_next += 1;
                self.scripts.universal.push((self.scripts.universal_next, o.clone(), *effect, false));
            }
        }
    }
}
