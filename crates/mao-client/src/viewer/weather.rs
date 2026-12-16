//! The weather and the client's own life in the air and on the ground: rain, snow and storms, the plants' wind,
//! confetti, motes, breath, footprints and the underwater look.
use super::*;
use super::effects::Drawn;

impl App {
    /// The weather's rain or snow and its storms round the eye, outdoors: `Environment_t`'s frame. The storms' lines follow
    /// the `UseStormParticles` preference; the rain and the storms' tints follow none. Under the "Modern" storms setting, the
    /// client's own storms in their place: `storms.rs`.
    pub(super) fn weather_lines(&mut self, frame_time: f32, drawn: &mut Drawn) {
        let Some(w) = self.state.as_mut() else { return };
        w.scene.storm = None;
        if self.ground.is_some() && self.settings.modern_storms {
            let (eye, forward) = (w.camera.eye(), (w.camera.target - w.camera.eye()).normalize_or_zero());
            let wind = self.wind.now();
            let ground = w.scene.player.map_or(eye.z - 1.7, |p| p.z);
            let storm = self.storms.frame(&self.environment.weather, eye, forward, [wind[0], wind[1]], self.daylight, ground, crate::prefs::on("UseStormParticles"));
            if !storm.shells.is_empty() && !w.renderer.has_sprite(crate::storms::STREAK_SHEET) {
                for (id, texture) in crate::storms::sheets() {
                    w.renderer.add_sprite(&w.gpu, id, &texture);
                }
            }
            w.scene.storm = storm.storm;
            drawn.shells.extend(storm.shells);
        } else if self.ground.is_some() {
            let (eye, forward) = (w.camera.eye(), (w.camera.target - w.camera.eye()).normalize_or_zero());
            let wind = self.wind.now();
            let sheets = self.weather_fx.frame(&self.environment.weather, [eye.x, eye.z, eye.y], [forward.x, forward.z, forward.y], [wind[0], wind[2], wind[1]], self.daylight, crate::prefs::on("UseStormParticles"));
            drawn.shells.extend(crate::precipitation::shell(sheets));
        }
        // (under the "Modern" wind setting, the plants sway in the wind outdoors: `sway.rs`)
        w.scene.plant_wind = None;
        if self.ground.is_some() && self.settings.modern_wind {
            let weather = self.settings.modern_storms.then_some(&self.environment.weather);
            w.scene.plant_wind = Some(self.sway.advance(&self.wind, weather, frame_time));
        }
    }

    /// The client's own confetti parades: in the cities on their days, and for ten minutes in the cities of the side that took
    /// a tower base (`victory.rs`), outdoors and out of the water, or held by `/fxscript confetti`; `confetti.rs`.
    pub(super) fn falling_confetti(&mut self, drawn: &mut Drawn) {
        let Some(w) = self.state.as_mut() else { return };
        let eye = w.camera.eye();
        let wanted = crate::confetti::held() || (self.settings.modern_confetti && (self.confetti.calendar(self.hud.playfield) || crate::victory::celebrating(self.hud.playfield)));
        let on = wanted && self.ground.is_some() && water_medium(eye).is_none();
        if on || self.confetti.active() {
            let forward = (w.camera.target - eye).normalize_or_zero();
            let wind = self.wind.now();
            let sun = w.scene.sun.unwrap_or_else(mao_render::sun);
            let falling = self.confetti.frame(on, eye, forward, [wind[0], wind[1]], sun, self.daylight);
            if !falling.is_empty() && !w.renderer.has_sprite(crate::confetti::PAPER_SHEET) {
                for (id, texture) in crate::confetti::sheets() {
                    w.renderer.add_sprite(&w.gpu, id, &texture);
                }
            }
            drawn.shells.extend(falling);
        }
    }

    /// The client's own ambient particles: fireflies, pollen and leaves among the plants outdoors, dust indoors; `motes.rs`.
    pub(super) fn floating_motes(&mut self, drawn: &mut Drawn) {
        let Some(w) = self.state.as_mut() else { return };
        let eye = w.camera.eye();
        let key = (self.hud.playfield, w.scene.part_count());
        if self.settings.modern_ambient && self.motes.wants_plants(key) {
            self.motes.set_plants(key, w.scene.plants());
        }
        if self.settings.modern_ambient || self.motes.active() {
            let wind = self.wind.now();
            let input = crate::motes::Input {
                outdoors: self.ground.is_some() && water_medium(eye).is_none(),
                eye,
                forward: (w.camera.target - eye).normalize_or_zero(),
                ground: w.scene.player.map_or(eye.z - 1.7, |p| p.z),
                wind: [wind[0], wind[1]],
                sun: w.scene.sun.unwrap_or_else(mao_render::sun),
                light: self.daylight,
                weather: self.environment.weather,
            };
            let motes = self.motes.frame(self.settings.modern_ambient && water_medium(eye).is_none(), &input);
            if !motes.is_empty() && !w.renderer.has_sprite(crate::motes::GLOW_SHEET) {
                for (id, texture) in crate::motes::sheets() {
                    w.renderer.add_sprite(&w.gpu, id, &texture);
                }
            }
            drawn.shells.extend(motes);
        }
    }

    /// The client's own breath in the cold: puffs of vapour from the characters' mouths among snow and ice or in falling
    /// snow, outdoors and out of the water; `breath.rs`.
    pub(super) fn cold_breath(&mut self, frame_time: f32, drawn: &mut Drawn) {
        let Some(w) = self.state.as_mut() else { return };
        let eye = w.camera.eye();
        let on = self.settings.modern_breath && self.ground.is_some() && water_medium(eye).is_none();
        if on || self.breath.active() {
            let snow = crate::storms::Weather::of(&self.environment.weather).snow;
            let cold = crate::breath::coldness(&crate::breath::cold_spots(), eye, snow);
            let follow = self.follow_shift;
            // (each body's head: its attractor, the server's frame, moved on with the own character as its parts are)
            let heads: Vec<crate::breath::Head> = self
                .casters
                .iter()
                .filter_map(|c| {
                    let m = c.attractors.iter().find(|(n, _)| n == "Attractor01_head")?.1;
                    let by = if c.own { follow } else { [0.0; 3] };
                    let head = mao_render::glam::Vec3::new(m[12] + by[0], m[14] + by[1], m[13] + by[2]);
                    Some(crate::breath::Head::of(if c.own { u32::MAX } else { c.id }, head, &c.body.place, 0.0))
                })
                .collect();
            let wind = self.wind.now();
            let input = crate::breath::Input { on, eye, heads: &heads, cold, wind: [wind[0], wind[1]] };
            self.breath.step(frame_time.min(0.5), &input);
            self.breath.particles(self.daylight, &mut drawn.sparks);
        }
    }

    /// The client's own footprints and splashes: prints where the characters walk on the open ground, rings and drops where
    /// they wade, outdoors with the eye out of the water; `footprints.rs`.
    pub(super) fn walked_ground(&mut self, frame_time: f32, drawn: &mut Drawn) {
        let Some(w) = self.state.as_mut() else { return };
        let eye = w.camera.eye();
        let on = self.settings.modern_footprints && self.ground.is_some() && water_medium(eye).is_none();
        if on || self.footprints.active() {
            let follow = self.follow_shift;
            let feet: Vec<crate::footprints::Foot> = self
                .casters
                .iter()
                .map(|c| {
                    let by = if c.own { follow } else { [0.0; 3] };
                    let at = [c.translation[0] + by[0], c.translation[1] + by[1], c.translation[2] + by[2]];
                    crate::footprints::Foot { who: if c.own { u32::MAX } else { c.id }, at, height: c.size.top }
                })
                .collect();
            let height = self.ground.as_ref().map(|(t, o)| (t.clone(), *o));
            let ground = |x: f32, y: f32| height.as_ref().map(|(t, o)| t.height_at(x, y, t.height_scale) + o);
            let water = |p: [f32; 3]| crate::footprints::water_at(p);
            let weather = crate::storms::Weather::of(&self.environment.weather);
            let spots = crate::footprints::snow_spots();
            let input = crate::footprints::Input {
                on,
                eye,
                forward: (w.camera.target - eye).normalize_or_zero(),
                light: self.daylight,
                wet: weather.rain.max(weather.snow),
                ground: &ground,
                water: &water,
                snow: &spots,
            };
            self.footprints.step(&feet, &input, frame_time.min(0.5));
            let marks = self.footprints.shells(&input);
            if !marks.is_empty() && !w.renderer.has_sprite(crate::footprints::PRINT_SHEET) {
                for (id, texture) in crate::footprints::sheets() {
                    w.renderer.add_sprite(&w.gpu, id, &texture);
                }
            }
            drawn.shells.extend(marks);
        }
    }

    /// The client's own underwater look: silt round the eye under a water surface, and the breath bubbles from the
    /// character's head while it is under one: `underwater.rs`.
    pub(super) fn below_water(&mut self, frame_time: f32, drawn: &mut Drawn) {
        let Some(w) = self.state.as_mut() else { return };
        if w.renderer.modern_underwater {
            let head = w.scene.player.map(|p| p + mao_render::glam::Vec3::Z * 1.65);
            let breathing = head.and_then(|h| water_medium(h).map(|m| (h, m.surface)));
            self.underwater.step(frame_time.min(0.5), breathing);
            let eye = w.camera.eye();
            let medium = water_medium(eye);
            if medium.is_some() || self.underwater.has_bubbles() {
                if !w.renderer.has_sprite(crate::underwater::BUBBLE_SHEET) {
                    w.renderer.add_sprite(&w.gpu, crate::underwater::BUBBLE_SHEET, &crate::underwater::bubble_texture());
                }
            }
            if let Some(m) = medium {
                self.underwater.silt(eye, m.surface, self.daylight, &mut drawn.sparks);
            }
            self.underwater.particles(eye, self.daylight, &mut drawn.sparks);
        }
    }
}
