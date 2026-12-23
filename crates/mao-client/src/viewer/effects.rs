//! The effects of a frame: the running nano programs, the casts, shots and hits, the wrecks, what the playfield and
//! its statels burn and smoke, the lightning, and the sky.
use super::*;

/// What a frame's effects draw, gathered one kind after another.
#[derive(Default)]
pub(super) struct Drawn {
    /// The eye as the last frame had it (Z up).
    pub eye: [f32; 3],
    pub sparks: Vec<mao_render::Particle>,
    pub shells: Vec<mao_render::Shell>,
    /// The effect meshes: where each stands, its age, and whether an Atrox wears it.
    pub meshes: Vec<(mao_formats::gfx::EffectMesh, crate::effects::Locator, f32, bool)>,
    /// The thrown rocks: from where, their age, and the seed of their flight.
    pub rocks: Vec<(mao_formats::gfx::VulcanRocks, [f32; 3], f32, u32)>,
    pub shaking: f32,
}

/// The highlight effects' tints on the bodies: by character, the tint, whether it is the player's own and whether only
/// its items are tinted.
pub(super) type Tints = std::collections::HashMap<u32, ([f32; 4], bool, bool)>;

impl App {
    /// Gathers what the effects draw this frame, where they are now (the character's own glide with it).
    pub(super) fn gather_effects(&mut self) {
        let time = self.fx_clock.elapsed().as_secs_f32();
        let frame_time = self.wind_and_quake();
        let ahead = self.own_at.elapsed().as_secs_f32().min(0.12);
        let own_motion = turned_motion(self.own_velocity, self.follow_turn);
        let own_feet = [self.own_base[0] + own_motion[0] * ahead, self.own_base[2] + own_motion[2] * ahead, self.own_base[1] + self.follow_shift[2]];
        let mut drawn = Drawn { eye: self.state.as_ref().map_or([0.0; 3], |w| w.camera.eye().to_array()), ..Drawn::default() };
        self.lightning(frame_time, &mut drawn);
        let tints = self.running_programs(time, own_feet, &mut drawn);
        self.tint_bodies(time, tints);
        self.shake.0 = drawn.shaking;
        // (a trail that did not run this frame has ended)
        self.trails.retain(|_, (_, ran)| std::mem::take(ran));
        self.casts_and_flares(&mut drawn);
        self.placed_effects(&mut drawn);
        self.environment_effects(&mut drawn);
        self.standing_wrecks(&mut drawn);
        self.shots_and_hits(&mut drawn);
        self.gun_fire(&mut drawn);
        self.blades(&mut drawn);
        self.effect_mesh_shells(&mut drawn);
        let Some(w) = self.state.as_mut() else { return };
        // (the shells' sheets too)
        let sheets: Vec<mao_render::Particle> = drawn.shells
            .iter()
            .map(|s: &mao_render::Shell| mao_render::Particle { sprite: s.sprite, ..mao_render::Particle::dot([0.0; 3], 0.0, [0.0; 4]) })
            .collect();
        load_sprites(&mut w.renderer, &w.gpu, &self.textures, &sheets, &mut self.tried_sprites);
        load_sprites(&mut w.renderer, &w.gpu, &self.textures, &drawn.sparks, &mut self.tried_sprites);
        self.script_sky(&mut drawn);
        self.weather_lines(frame_time, &mut drawn);
        self.falling_confetti(&mut drawn);
        self.floating_motes(&mut drawn);
        self.cold_breath(frame_time, &mut drawn);
        self.walked_ground(frame_time, &mut drawn);
        self.below_water(frame_time, &mut drawn);
        let Some(w) = self.state.as_mut() else { return };
        w.scene.particles = drawn.sparks;
        w.scene.shells = drawn.shells;
        // (an interior's rooms the character cannot see into are not drawn: `n3RoomMonitor_t`)
        w.scene.hidden.clear();
        if let Some(interior) = &self.interior
            && self.rooms_shown.len() == interior.parts.len()
        {
            for (range, _) in interior.parts.iter().zip(&self.rooms_shown).filter(|(_, shown)| !**shown) {
                w.scene.hidden.extend(range.clone());
            }
        }
    }

    /// The wind run on from the weather's wind and the environment's quake; gives the time since the last frame.
    pub(super) fn wind_and_quake(&mut self) -> f32 {
        // (the wind run on from the weather's wind, entry 7, and handed to the effects that it pushes)
        let frame_time = self.wind_at.elapsed().as_secs_f32();
        // (the "Storm intensity" setting, for the network thread's reading of the weather: `precipitation::tame`)
        crate::precipitation::set_intensity(self.settings.storm_intensity);
        self.wind.advance(self.environment.weather[7], frame_time);
        // (the quake: its sound, or stopped, and the eye's shake)
        let (quake, offset) = self.quake.step(self.environment.weather[12], frame_time.min(0.5));
        let quake_id = mao_formats::sound::sound_id("SM_Sandy_Env_Quake");
        match quake {
            Some(volume) => crate::ambience::play(quake_id, volume),
            None if self.quake_offset != [0.0; 3] => {
                crate::audio::with(|m| m.stop_sample(quake_id));
            }
            None => {}
        }
        self.quake_offset = offset;
        // (the winds' sounds, FUN_100bff68, at the weather's shares and the gust)
        for (id, volume) in crate::ambience::winds(&self.environment.weather, self.wind.gust_length()) {
            crate::ambience::play(id, volume);
        }
        self.wind_at = std::time::Instant::now();
        crate::effects::set_wind(self.wind.now(), self.wind.smooth());
        frame_time
    }

    /// The lightning's flashes and bolts, with the environment's textures 0 and 7 as their sheets; the flashes turned down
    /// or steadied by the client's own settings, and with its own lightning their light on the world.
    pub(super) fn lightning(&mut self, frame_time: f32, drawn: &mut Drawn) {
        let Some(w) = self.state.as_mut() else { return };
        self.sky.dim = 1.0 - self.settings.lightning_flash.clamp(0.0, 1.0);
        self.sky.steady = self.settings.soft_flashes;
        self.sky.modern = self.settings.modern_lightning;
        let terrain_ground = self.ground.clone();
        // (strikes come due from `/fxscript strike` and the client's own second strikes: placed, thundering)
        for (place, seed) in crate::fxtest::due() {
            let o = self.own_base;
            let at = match place {
                crate::fxtest::Place::Ahead { ahead, right } => {
                    let (e, t) = (w.camera.eye(), w.camera.target);
                    let f = (t - e).truncate().normalize_or_zero();
                    [t.x + f.x * ahead + f.y * right, t.z + 30.0, t.y + f.y * ahead - f.x * right]
                }
                crate::fxtest::Place::At(p) => p,
            };
            crate::fxtest::thunder(((at[0] - o[0]).powi(2) + (at[2] - o[2]).powi(2)).sqrt());
            self.sky.strike(at, seed, &|x, z| terrain_ground.as_ref().map(|(t, o)| t.height_at(x, z, t.height_scale) + o));
        }
        self.sky.step(frame_time.min(0.5), &|x, z| terrain_ground.as_ref().map(|(t, o)| t.height_at(x, z, t.height_scale) + o));
        if !self.sky.is_empty() {
            if !w.renderer.has_sprite(crate::lightning::LINE_SHEET) {
                w.renderer.add_sprite(&w.gpu, crate::lightning::LINE_SHEET, &crate::lightning::line_texture());
            }
            for (id, name) in [(BOLT_SHEET, "newsun_frame01.png"), (CLOUD_SHEET, "dustcloud.png")] {
                if !w.renderer.has_sprite(id) && self.tried_sprites.insert(id) {
                    if let Some(texture) = self.textures.sheet(name) {
                        w.renderer.add_sprite(&w.gpu, id, &texture);
                    }
                }
            }
            drawn.shells.extend(self.sky.shells(BOLT_SHEET, CLOUD_SHEET, w.camera.eye().to_array(), game_clip(self.settings.view_distance).1));
            drawn.shells.extend(self.sky.splash_shells());
        }
        w.scene.flash = self.sky.flash().filter(|_| self.settings.modern_lightning).map(|(at, level)| strike_flash([at[0], at[2], at[1]], level, self.daylight, w.camera.eye()));
    }

    /// The running nano programs' visuals on the characters; gives the highlight effects' tints on the bodies this frame.
    pub(super) fn running_programs(&mut self, time: f32, own_feet: [f32; 3], drawn: &mut Drawn) -> Tints {
        // (a character's posed mesh: the caster standing nearest a point, and the feet it stands on)
        let follow = self.follow_shift;
        let body_at = |point: [f32; 3]| posed_body(&self.casters, follow, point);
        let own_shown = self.own_shown();
        self.pulses.begin_frame();
        let mut tints = Tints::new();
        let terrain = self.ground.clone();
        let ground = |x: f32, y: f32| terrain.as_ref().map(|(t, o)| t.height_at(x, y, t.height_scale) + o);
        let toggle_playfield = self.toggle_playfield();
        for (id, own, at, heading, body, auras) in &self.auras {
            let feet = if *own && self.hud.position.is_some() { own_feet } else { *at };
            let heading = if *own { self.heading + self.follow_turn } else { *heading };
            // (moving forward: over a tenth of a second at least, faster than 0.5 a second along the facing, as
            // FUN_10112580 asks the vehicle for a speed above 0 forwards)
            let motion = forward_motion(self.motions.entry(*id).or_insert((feet, time, Default::default())), feet, heading, time);
            // (the character's posed body, found once: its surface for the shells, its attractors for the meshes on them)
            let mut posed: Option<Option<crate::blobshadow::Caster>> = None;
            // (the running nano programs' visuals on the characters: the buffs, while `BuffsFX` is on)
            let buffs = crate::prefs::effect_category_active(crate::prefs::BUFFS);
            for (nano, aura) in auras.iter().filter(|_| buffs) {
                let (period, life, plays) = crate::effects::pulse_timing(aura);
                if let Some(age) = self.pulses.tick(*id, *nano, period, life, plays, time) {
                    // (its toggles started by the vehicle's motion, the times as the effect's)
                    let motion = crate::effects::Motion { moving: motion.moving, started: motion.started.map(|s| age - (time - s)) };
                    let resolved = crate::effects::resolve_toggles(aura, age, &motion, toggle_playfield);
                    let aura = &resolved;
                    let c = posed.get_or_insert_with(|| body_at(feet));
                    if let Some(c) = c {
                        // (over the own body as this frame draws it: `own_shown`)
                        let surface = own_shown.as_ref().filter(|_| c.own).unwrap_or(&c.surface);
                        drawn.shells.extend(crate::effects::visual_shells(aura, surface, c.translation, heading, age));
                    }
                    let attractors = c.as_ref().map_or(&[][..], |c| c.attractors.as_slice());
                    // (an Atrox's hoverbike circles are its own meshes: FUN_1010d457 with the breed 4)
                    let atrox = body.is_some_and(|b| b.0 == 4);
                    // (at the feet the dynel's frame carries the body's scale, which flag 0x200 grows a mesh by: FUN_1010ce9c's
                    // GetBodyScale)
                    let at_feet = crate::effects::Locator { scale: crate::effects::body_scale(attractors), ..crate::effects::Locator::feet(feet, heading) };
                    drawn.meshes.extend(crate::effects::visual_meshes(aura, at_feet, age, &|attach| crate::effects::Locator::attractor(attach, attractors)).into_iter().map(|(m, l, t)| (m, l, t, atrox)));
                    drawn.shells.extend(crate::effects::visual_ground_shells_on(aura, feet, age, &ground, crate::effects::torso_lengths(attractors)));
                    drawn.shaking = drawn.shaking.max(crate::effects::shake(aura, feet, age, drawn.eye));
                    drawn.rocks.extend(crate::effects::visual_rocks(aura, feet, age).into_iter().map(|(r, at, t)| (r, at, t, id ^ nano.rotate_left(16))));
                    // (the trails, each keeping its samples from frame to frame)
                    let forward = [heading.sin(), heading.cos(), 0.0];
                    for (k, (trail, place, t)) in crate::effects::visual_trails(aura, crate::effects::Locator::feet(feet, heading), age, &|attach| crate::effects::Locator::attractor(attach, attractors)).into_iter().enumerate() {
                        let (state, ran) = self.trails.entry((*id, *nano, k)).or_default();
                        state.step(&trail, &place, t, time, forward);
                        *ran = true;
                        drawn.shells.extend(state.shells(&trail));
                    }
                    // (made at their attach points where they are on the posed body)
                    let place = |attach: i32| c.as_ref().and_then(|c| crate::effects::body_place(attach, &c.attractors, c.translation));
                    // (a creature's body carries the rings on its own bones and attractors, and round itself where it
                    // has none by their names: a polymorph's, a pet's)
                    let frame = |attach: i32| crate::effects::Locator::named(attach, attractors);
                    let frames: crate::effects::RingFrames = c.as_ref().filter(|c| c.creature).map(|c| crate::effects::CreatureRings { bone: &frame, fit: crate::effects::BodyFit::of(&c.points, feet, heading) });
                    drawn.sparks.extend(crate::effects::pulse_particles_on(aura, feet, heading, age, *body, &place, frames));
                    // (a highlight tints the body itself: the last one running on it is the one seen, as the original's
                    // controls set the frame in turn; a sustained one is remembered for its fade-out)
                    for (k, (h, local)) in crate::effects::visual_highlights(aura, age).into_iter().enumerate() {
                        if h.sustained() {
                            self.highlight_runs.insert((*id, *nano, k), (h.clone(), local, time, *own));
                            self.highlight_fades.remove(&(*id, *nano, k));
                        }
                        if let Some([a, r, g, b]) = h.at(local, None) {
                            tints.insert(*id, ([r, g, b, a], *own, h.items_only()));
                        }
                    }
                }
            }
        }
        self.pulses.end_frame();
        tints
    }

    /// The playfield the toggles test: its number and its record's first flag word, `RDBPlayfield_t` +0x1c and +0x50, read
    /// once per playfield.
    pub(super) fn toggle_playfield(&self) -> (u32, u32) {
        static READ: std::sync::Mutex<(u32, u32)> = std::sync::Mutex::new((u32::MAX, 0));
        let mut read = READ.lock().unwrap_or_else(|e| e.into_inner());
        if read.0 != self.hud.playfield {
            let record = self.textures.db().get(mao_formats::resource::Id { kind: mao_formats::playfield::KIND, instance: self.hud.playfield }).ok().flatten();
            *read = (self.hud.playfield, record.as_deref().and_then(mao_formats::playfield::flag_words).map_or(0, |w| w[0]));
        }
        *read
    }

    /// Puts the highlights' tints on the bodies: those of this frame, and those whose program has gone, which fade.
    pub(super) fn tint_bodies(&mut self, time: f32, mut tints: Tints) {
        // (a sustained highlight whose program has gone is told to stop: FUN_100e2d91 sets the duration to its age plus
        // the fade, and the run then fades the body back over it)
        let stale: Vec<_> = self.highlight_runs.iter().filter(|(_, r)| r.2 != time).map(|(k, r)| (*k, r.clone())).collect();
        for (key, (h, age, _, own)) in stale {
            self.highlight_runs.remove(&key);
            self.highlight_fades.insert(key, (h, age, time, own));
        }
        self.highlight_fades.retain(|&(id, _, _), (h, stop_age, stopped_at, own)| match h.at(*stop_age + (time - *stopped_at), Some(*stop_age)) {
            Some([a, r, g, b]) => {
                tints.entry(id).or_insert(([r, g, b, a], *own, h.items_only()));
                true
            }
            None => false,
        });
        // (mode 3 tints the worn items alone, which the parts do not tell apart: not drawn)
        let mut overlay_tints: Vec<(std::ops::Range<usize>, [f32; 4])> = Vec::new();
        let mut follow_tint = None;
        for (id, (tint, own, items_only)) in &tints {
            if *items_only {
                continue;
            }
            if *own {
                follow_tint = Some(*tint);
            } else {
                overlay_tints.extend(self.character_parts.iter().filter(|(c, _)| c == id).map(|(_, r)| (r.clone(), *tint)));
            }
        }
        // (the own body's fade is its alpha, over whatever tint it is under)
        let follow_tint = match follow_tint {
            Some([r, g, b, a]) => Some([r, g, b, a * self.own_alpha]),
            None if self.own_alpha < 1.0 => Some([0.0, 0.0, 0.0, self.own_alpha]),
            None => None,
        };
        let Some(w) = self.state.as_mut() else { return };
        w.scene.set_tints(&w.gpu, &overlay_tints, follow_tint);
    }

    /// The cast effects and the flares at a place.
    pub(super) fn casts_and_flares(&mut self, drawn: &mut Drawn) {
        // (a cast effect emits for a second and lives out its particles' lives)
        self.bursts.retain(|(began, cast)| began.elapsed().as_secs_f32() < cast.length);
        let follow = self.follow_shift;
        let body_at = |point: [f32; 3]| posed_body(&self.casters, follow, point);
        for (began, cast) in &self.bursts {
            // (the hand parts at the caster's posed hands)
            let c = body_at(cast.feet);
            let place = |attach: i32| c.as_ref().and_then(|c| crate::effects::body_place(attach, &c.attractors, c.translation));
            drawn.sparks.extend(crate::effects::cast_particles_on(cast, began.elapsed().as_secs_f32(), &place));
        }
        // (a lone flare lasts its duration, or a while for one that runs for ever)
        self.flares.retain(|(began, _, f)| began.elapsed().as_secs_f32() < if f.duration >= 0.0 { f.duration } else { 30.0 });
        for (began, at, f) in &self.flares {
            drawn.sparks.extend(crate::effects::flare_particles(f, *at, began.elapsed().as_secs_f32(), f32::INFINITY, None));
        }
        // (a kind-1006 flare lives until its last burst has lived out, `flare1_end`)
        self.flare1s.retain(|(began, _, f, _)| began.elapsed().as_secs_f32() < crate::effects::flare1_end(f));
        for (began, at, f, salt) in &self.flare1s {
            drawn.sparks.extend(crate::effects::flare1_particles(f, *at, began.elapsed().as_secs_f32(), *salt));
        }
    }

    /// An effect at a place: its sparks, what it lays on the ground and its shake, while its object lives; an effect's own
    /// end is in its parts, which draw nothing past theirs.
    pub(super) fn placed_effects(&mut self, drawn: &mut Drawn) {
        let Some(w) = self.state.as_mut() else { return };
        let terrain = self.ground.clone();
        let ground = |x: f32, y: f32| terrain.as_ref().map(|(t, o)| t.height_at(x, y, t.height_scale) + o);
        for (key, (began, at, visual, turn)) in &self.placed {
            let (age, eye) = (began.elapsed().as_secs_f32(), w.camera.eye());
            drawn.sparks.extend(crate::effects::placed_particles(visual, *at, age, [eye.x, eye.y, eye.z]));
            drawn.shells.extend(crate::effects::visual_ground_shells(visual, *at, age, &ground));
            drawn.shells.extend(crate::effects::placed_shells(visual, *at, age, [eye.x, eye.y, eye.z], (w.camera.target - eye).to_array()));
            // (a trail samples where its object is each frame, `GfxVisualTrail::Render` taking its place first)
            let parts = crate::effects::visual_trail_parts(visual);
            if !parts.is_empty() {
                let rings = self.placed_trails.entry(*key).or_insert_with(|| parts.iter().map(|_| crate::effects::TrailRing::new(50)).collect());
                for (trail, ring) in parts.iter().zip(rings.iter_mut()) {
                    ring.sample(*at, *turn, age);
                    drawn.shells.extend(crate::effects::trail_shells(trail, ring, *at, age, (w.camera.target - eye).to_array()));
                }
            }
            drawn.shaking = drawn.shaking.max(crate::effects::shake(visual, *at, age, drawn.eye));
        }
    }

    /// The playfield's own effects, under the option panel's environment switch.
    pub(super) fn environment_effects(&mut self, drawn: &mut Drawn) {
        let Some(w) = self.state.as_mut() else { return };
        // (the waterfalls' feet: the fall effect at each, an environment effect, hidden past 80 units from the eye as
        // its mode is)
        // (the statels' own effects: environment effects; each place a little apart in time so that they do not
        // flicker as one. The original sets no distance of its own for them; those past the view distance, where
        // the fog has hidden everything, are not made)
        if crate::prefs::effect_category_active(crate::prefs::ENVIRONMENT) {
            let eye = w.camera.eye();
            let reach = self.settings.view_distance;
            for (began, visual, places) in &self.statel_effects {
                let age = began.elapsed().as_secs_f32();
                for (i, stand) in places.iter().enumerate() {
                    let at = stand.at;
                    if (at[0] - eye.x).powi(2) + (at[1] - eye.y).powi(2) + (at[2] - eye.z).powi(2) < reach * reach {
                        drawn.sparks.extend(crate::effects::placed_particles_in(visual, at, stand.axes.as_ref(), age + (i % 16) as f32 * 0.37, [eye.x, eye.y, eye.z]));
                        drawn.shells.extend(crate::effects::placed_shells(visual, at, age + (i % 16) as f32 * 0.37, [eye.x, eye.y, eye.z], (w.camera.target - eye).to_array()));
                    }
                }
            }
        }
        if let Some((began, feet, visual)) = &self.falls {
            if crate::prefs::effect_category_active(crate::prefs::ENVIRONMENT) {
                let eye = w.camera.eye();
                let age = began.elapsed().as_secs_f32();
                for at in feet {
                    drawn.sparks.extend(crate::effects::placed_particles(visual, *at, age, [eye.x, eye.y, eye.z]));
                }
            }
        }
    }

    /// The wrecks: each made where its attach point is on the target's posed body as the hit lands, at the target's feet when
    /// the body is not drawn, on the ground under that with flag 0x100, its height over it; then it stands there for its time
    /// whatever becomes of the target, as its control goes on without the dynel. A tower does not move, so the place is taken
    /// once, where the original asks the locator each frame.
    pub(super) fn standing_wrecks(&mut self, drawn: &mut Drawn) {
        let follow = self.follow_shift;
        let body_at = |point: [f32; 3]| posed_body(&self.casters, follow, point);
        let terrain = self.ground.clone();
        let ground = |x: f32, y: f32| terrain.as_ref().map(|(t, o)| t.height_at(x, y, t.height_scale) + o);
        let now = std::time::Instant::now();
        let (due, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.wrecks_due).into_iter().partition(|(at, _, _)| *at <= now);
        self.wrecks_due = later;
        for (began, feet, wreck) in due {
            let Some(mesh) = wreck.as_mesh() else { continue };
            let mut place = body_at(feet).and_then(|c| crate::effects::body_place(wreck.attach, &c.attractors, c.translation)).unwrap_or(feet);
            if wreck.flags & 0x100 != 0 {
                place[2] = ground(place[0], place[1]).unwrap_or(feet[2]);
            }
            place[2] += wreck.height;
            self.wrecks.push((began, place, mesh));
        }
        self.wrecks.retain(|(began, _, m)| began.elapsed().as_secs_f32() < m.duration);
        for (began, place, m) in &self.wrecks {
            drawn.meshes.push((m.clone(), crate::effects::Locator::feet(*place, 0.0), began.elapsed().as_secs_f32(), false));
        }
    }

    /// The guns' rounds (`gunfire`, this client's own): each new one's ends found on the posed bodies now, as it is
    /// fired, and every one under way drawn from its age. A round whose shooter is not drawn is not made.
    pub(super) fn gun_fire(&mut self, drawn: &mut Drawn) {
        let follow = self.follow_shift;
        let terrain = self.ground.clone();
        let now = std::time::Instant::now();
        for f in std::mem::take(&mut self.gun_fired) {
            let body = |id: u32| self.casters.iter().find(|c| c.id == id && id != 0).map(|c| if c.own { c.shifted(follow) } else { c.clone() });
            let (shooter, target) = (body(f.attacker), body(f.target));
            fn end(c: &crate::blobshadow::Caster) -> crate::gunfire::End<'_> {
                crate::gunfire::End { frames: &c.attractors, at: c.translation, top: c.size.top, reach: c.size.reach }
            }
            // (a target that is not drawn: where the server has it)
            let aim = target.as_ref().map(end).or(f.at.map(|at| crate::gunfire::End { frames: &[], at, top: 0.0, reach: 0.0 }));
            let Some(from) = shooter.as_ref() else { continue };
            // (a casing falls to the ground under the shooter, or to its feet where there is no terrain)
            let ground = terrain.as_ref().map_or(from.translation[2], |(t, o)| t.height_at(from.translation[0], from.translation[1], t.height_scale) + o);
            self.gunshots.extend(crate::gunfire::resolve(&f, Some(end(from)), aim, ground.max(from.translation[2] - 0.5)).map(|s| (now, s)));
        }
        crate::gunfire::keep(&mut self.gunshots, crate::gunfire::MOST_CASINGS);
        let parts = crate::gunfire::Parts { flash: crate::prefs::effect_category_active(crate::prefs::MUZZLE), tracer: crate::prefs::effect_category_active(crate::prefs::TRACERS) };
        for (began, shot) in &self.gunshots {
            drawn.sparks.extend(shot.particles(began.elapsed().as_secs_f32(), parts));
        }
    }

    /// The blades of light (`blade`, this client's own): the glow of each blade the posed bodies hold, the arc a swift
    /// one leaves behind it, and the sparks of the melee energy weapons' hits. The glow goes with the environment's
    /// effects (the meshes' connector effects are its), the arcs and the sparks with the tracers.
    pub(super) fn blades(&mut self, drawn: &mut Drawn) {
        let follow = self.follow_shift;
        let time = self.fx_clock.elapsed().as_secs_f32();
        let (glow, arcs) = (crate::prefs::effect_category_active(crate::prefs::ENVIRONMENT), crate::prefs::effect_category_active(crate::prefs::TRACERS));
        let mut swung = std::collections::HashSet::new();
        for c in self.casters.iter().filter(|c| c.id != 0 && (glow || arcs)) {
            let shift = if c.own { follow } else { [0.0; 3] };
            let mut place = c.body.place;
            (place[12], place[13], place[14]) = (place[12] + shift[0], place[13] + shift[1], place[14] + shift[2]);
            for held in crate::blade::blades(&c.attractors) {
                let held = crate::blade::Blade { base: crate::gunfire::add(held.base, shift), tip: crate::gunfire::add(held.tip, shift), ..held };
                if glow {
                    drawn.sparks.extend(held.glow(time));
                }
                // (while the body swings, and in its own frame, so that neither a step nor a turn leaves an arc)
                let ends = crate::blade::into_body(&place, held.base).zip(crate::blade::into_body(&place, held.tip));
                if let (true, Some((base, tip))) = (arcs && held.swinging && held.long() >= crate::blade::LEAST_ARC, ends) {
                    let key = (c.id, held.left, held.index);
                    let trail = self.blade_trails.entry(key).or_default();
                    trail.step(time, base, tip);
                    drawn.shells.extend(trail.shell(time, &place, held.look.colour));
                    swung.insert(key);
                }
            }
        }
        self.blade_trails.retain(|key, _| swung.contains(key));
        let now = std::time::Instant::now();
        for s in std::mem::take(&mut self.blade_struck) {
            let body = |id: u32| self.casters.iter().find(|c| c.id == id && id != 0).map(|c| if c.own { c.shifted(follow) } else { c.clone() });
            let (attacker, target) = (body(s.attacker), body(s.target));
            fn end(c: &crate::blobshadow::Caster) -> crate::gunfire::End<'_> {
                crate::gunfire::End { frames: &c.attractors, at: c.translation, top: c.size.top, reach: c.size.reach }
            }
            // (a target that is not drawn: where the server has it)
            let aim = target.as_ref().map(end).or(s.at.map(|at| crate::gunfire::End { frames: &[], at, top: 0.0, reach: 0.0 }));
            self.blade_sparks.extend(crate::blade::resolve(&s, attacker.as_ref().map(end), aim).map(|spark| (now, spark)));
        }
        crate::blade::keep(&mut self.blade_sparks);
        for (began, spark) in &self.blade_sparks {
            drawn.sparks.extend(spark.particles(began.elapsed().as_secs_f32()));
        }
        self.special_attacks(drawn);
    }

    /// The special attacks' own looks (`specials`, this client's own): each melee special's blow placed on the posed
    /// bodies as it lands, as a blade's hit is, and drawn from its age; and Dimach's light on the hands of the one who
    /// swings it, where the posed body has them now, until its time is over or its blow has landed.
    fn special_attacks(&mut self, drawn: &mut Drawn) {
        let follow = self.follow_shift;
        let now = std::time::Instant::now();
        for s in std::mem::take(&mut self.special_struck) {
            let body = |id: u32| self.casters.iter().find(|c| c.id == id && id != 0).map(|c| if c.own { c.shifted(follow) } else { c.clone() });
            let (attacker, target) = (body(s.attacker), body(s.target));
            fn end(c: &crate::blobshadow::Caster) -> crate::gunfire::End<'_> {
                crate::gunfire::End { frames: &c.attractors, at: c.translation, top: c.size.top, reach: c.size.reach }
            }
            // (a target that is not drawn: where the server has it)
            let aim = target.as_ref().map(end).or(s.at.map(|at| crate::gunfire::End { frames: &[], at, top: 0.0, reach: 0.0 }));
            self.special_strikes.extend(crate::specials::resolve(&s, attacker.as_ref().map(end), aim).map(|strike| (now, strike)));
            // (the light has done its work)
            if s.special == crate::specials::Special::Dimach {
                self.special_charges.retain(|c| c.1 != s.attacker);
            }
        }
        crate::specials::keep(&mut self.special_strikes);
        for (began, strike) in &self.special_strikes {
            drawn.sparks.extend(strike.particles(began.elapsed().as_secs_f32()));
        }
        self.special_charges.retain(|c| c.0.elapsed().as_secs_f32() < crate::specials::CHARGE);
        if crate::prefs::effect_category_active(crate::prefs::MUZZLE) {
            for (began, id, seed) in &self.special_charges {
                let Some(c) = self.casters.iter().find(|c| c.id == *id) else { continue };
                let frames = if c.own { c.shifted(follow).attractors } else { c.attractors.clone() };
                drawn.sparks.extend(crate::specials::charge(&frames, began.elapsed().as_secs_f32(), *seed));
            }
        }
    }

    /// The shots under way, the tracers between two bodies and the hits.
    pub(super) fn shots_and_hits(&mut self, drawn: &mut Drawn) {
        let own_shown = self.own_shown();
        let Some(w) = self.state.as_mut() else { return };
        let follow = self.follow_shift;
        let body_at = |point: [f32; 3]| posed_body(&self.casters, follow, point);
        let terrain = self.ground.clone();
        let ground = |x: f32, y: f32| terrain.as_ref().map(|(t, o)| t.height_at(x, y, t.height_scale) + o);
        // (the tracers between two bodies: each end where its attach point is on the posed body now, as the hit
        // location takes the two places once as it is made; with a body not drawn, or one with neither that point
        // nor a head's, none is made)
        for bolt in std::mem::take(&mut self.bolts) {
            let end = |feet: [f32; 3], attach: i32| body_at(feet).and_then(|c| crate::effects::body_place(attach, &c.attractors, c.translation));
            if let (Some(from), Some(to)) = (end(bolt.from, bolt.attach.0), end(bolt.to, bolt.attach.1)) {
                self.shots.push((std::time::Instant::now(), crate::effects::Shot { from, to, tracer: Some(bolt.visual), hit: None }));
            }
        }
        self.shots.retain(|(began, shot)| began.elapsed().as_secs_f32() < shot.lasts());
        for (began, shot) in &self.shots {
            // (the target's posed surface, for the hits thrown from it: the character nearest the shot's end)
            let body = self
                .casters
                .iter()
                .map(|c| ((c.translation[0] - shot.to[0]).hypot(c.translation[1] - shot.to[1]), c))
                .filter(|(d, _)| *d < 2.0)
                .min_by(|a, b| a.0.total_cmp(&b.0))
                // (one out of the view has none, and the next one's is not taken for it)
                .filter(|(_, c)| !c.points.is_empty() && c.points.len() == c.normals.len())
                .map(|(_, c)| crate::effects::Body { points: &c.points, normals: &c.normals });
            // (the hit made at its attach point on the target's posed body)
            let target = body_at(shot.to);
            let place = |attach: i32| target.as_ref().and_then(|c| crate::effects::body_place(attach, &c.attractors, c.translation));
            drawn.sparks.extend(shot.particles_on(began.elapsed().as_secs_f32(), body, &place));
            // (its streaks, across the line as the last frame's eye sees it)
            let eye = w.camera.eye();
            drawn.shells.extend(shot.shells(began.elapsed().as_secs_f32(), [eye.x, eye.y, eye.z]));
            // (a hit that is a shield: the shell over the target from the landing)
            if let Some(hit) = &shot.hit {
                let landed = began.elapsed().as_secs_f32() - if shot.from != shot.to { crate::effects::FLIGHT } else { 0.0 };
                if landed >= 0.0 {
                    let c = &target;
                    if let Some(c) = &c {
                        // (the target's facing is not known here: the shell's model frame unturned, as the hit's meshes)
                        let surface = own_shown.as_ref().filter(|_| c.own).unwrap_or(&c.surface);
                        drawn.shells.extend(crate::effects::visual_shells(hit, surface, c.translation, 0.0, landed));
                    }
                    let attractors = c.as_ref().map_or(&[][..], |c| c.attractors.as_slice());
                    drawn.meshes.extend(crate::effects::visual_meshes(hit, crate::effects::Locator::feet(shot.to, 0.0), landed, &|attach| crate::effects::Locator::attractor(attach, attractors)).into_iter().map(|(m, l, t)| (m, l, t, false)));
                    drawn.shells.extend(crate::effects::visual_ground_shells(hit, shot.to, landed, &ground));
                    drawn.shaking = drawn.shaking.max(crate::effects::shake(hit, shot.to, landed, drawn.eye));
                    drawn.rocks.extend(crate::effects::visual_rocks(hit, shot.to, landed).into_iter().map(|(r, at, t)| (r, at, t, shot.to[0].to_bits() ^ shot.to[1].to_bits().rotate_left(7))));
                }
            }
        }
    }

    /// The effect meshes as shells: each loaded once by name, its textures made sheets once; seen from the last frame's eye.
    pub(super) fn effect_mesh_shells(&mut self, drawn: &mut Drawn) {
        let Some(w) = self.state.as_mut() else { return };
        let terrain = self.ground.clone();
        let ground = |x: f32, y: f32| terrain.as_ref().map(|(t, o)| t.height_at(x, y, t.height_scale) + o);
        let eye = {
            let e = w.camera.eye();
            [e.x, e.y, e.z]
        };
        for (m, at, t, atrox) in &drawn.meshes {
            let Some(name) = m.mesh_file(*atrox) else { continue };
            let textures = &self.textures;
            let Some(model) = self.effect_meshes.entry(name).or_insert_with(|| textures.mesh_named(name)).as_ref() else { continue };
            for part in &model.parts {
                let Some(&key) = part.material.textures.first() else { continue };
                if !self.mesh_sheets.contains_key(&key) {
                    let id = 0xa000 + self.mesh_sheets.len() as u16;
                    if let Some(texture) = self.textures.get(key.0, key.1) {
                        w.renderer.add_sprite(&w.gpu, id, &texture);
                    }
                    self.mesh_sheets.insert(key, id);
                }
            }
            let sheets = &self.mesh_sheets;
            drawn.shells.extend(crate::effects::effect_mesh_shells(m, model, &|k, i| sheets.get(&(k, i)).copied().unwrap_or(mao_render::NO_SPRITE), at, Some(eye), *t));
        }
        // (the thrown rocks, their meshes loaded and their textures made sheets as the effect meshes')
        // (the vulcan rocks' and the lightning's)
        let mut thrown: Vec<crate::effects::Rock> = drawn.rocks.iter().flat_map(|(r, from, t, seed)| crate::effects::vulcan_rocks(r, *from, *t, *seed, &ground)).collect();
        thrown.extend(self.sky.rocks());
        {
            for rock in thrown {
                let textures = &self.textures;
                let Some(model) = self.effect_meshes.entry(rock.mesh).or_insert_with(|| textures.mesh_named(rock.mesh)).as_ref() else { continue };
                for part in &model.parts {
                    let Some(&key) = part.material.textures.first() else { continue };
                    if !self.mesh_sheets.contains_key(&key) {
                        let id = 0xa000 + self.mesh_sheets.len() as u16;
                        if let Some(texture) = self.textures.get(key.0, key.1) {
                            w.renderer.add_sprite(&w.gpu, id, &texture);
                        }
                        self.mesh_sheets.insert(key, id);
                    }
                }
                let sheets = &self.mesh_sheets;
                drawn.shells.extend(crate::effects::rock_shells(&rock, model, &|k, i| sheets.get(&(k, i)).copied().unwrap_or(mao_render::NO_SPRITE)));
            }
        }
    }

    /// The effect scripts' sky: its backdrops behind the world, its other visuals among the shells, its ground light the
    /// world's sun.
    pub(super) fn script_sky(&mut self, drawn: &mut Drawn) {
        let Some(frame) = &self.fxs_frame else { return };
        let Some(w) = self.state.as_mut() else { return };
        let e = w.camera.eye();
        let t = w.camera.target;
        let (eye, forward) = ([e.x, e.z, e.y], {
            let f = (t - e).normalize_or_zero();
            [f.x, f.z, f.y]
        });
        // (a screenshot asked for: what each of the sky's layers is, for its notes)
        let mut labels = self.screenshot.then(Vec::new);
        let mut caches = SkyCaches { meshes: &mut self.script_meshes, mesh_sheets: &mut self.mesh_sheets, named: &mut self.named_sheets, labels: labels.as_mut() };
        let (backdrops, others) = sky_draws(frame, eye, forward, self.settings.view_distance, sky_fog(&w.scene), &self.textures, &mut w.renderer, &w.gpu, &mut caches);
        if let Some(labels) = labels {
            self.sky_labels = labels;
        }
        w.scene.backdrops = backdrops;
        drawn.shells.extend(others);
        w.scene.sun = frame.lights.ground.map(|l| mao_render::glam::Vec3::new(-l.direction[0], -l.direction[2], -l.direction[1]));
        w.scene.water_light = frame.lights.water.map(|l| mao_render::WaterLight { colour: l.colour, to_light: mao_render::glam::Vec3::new(-l.direction[0], -l.direction[2], -l.direction[1]), specular: frame.lights.specular });
    }
}

/// Whether a character moves forward: over a tenth of a second at least, faster than 0.5 a second along the facing, as
/// FUN_10112580 asks the vehicle for a speed above 0 forwards. `entry` is its place a moment ago and when.
fn forward_motion(entry: &mut ([f32; 3], f32, crate::effects::Motion), feet: [f32; 3], heading: f32, time: f32) -> crate::effects::Motion {
    let dt = time - entry.1;
    if dt >= 0.1 {
        let d = [feet[0] - entry.0[0], feet[1] - entry.0[1]];
        let forward = d[0] * heading.sin() + d[1] * heading.cos();
        let moving = d[0].hypot(d[1]) / dt > 0.5 && forward > 0.0;
        if moving && !entry.2.moving {
            entry.2.started = Some(time);
        }
        entry.2.moving = moving;
        (entry.0, entry.1) = (feet, time);
    }
    entry.2
}

impl App {
    /// The player's own body as the window shows it this frame, for the shells drawn over it (a shield's, a buff's
    /// that covers the body): the pose the body is drawn in on its way to the newest update's (`owntween`), turned and
    /// moved on as `glide` moves the drawn parts. The casters hold the newest update's pose, up to a network step
    /// ahead of the picture and not turned: a shell made of that stood a hundredth of a unit off a body that was not
    /// there, half of it inside the limbs and the tail of a body that moves (2026-12-22, the user's Coalescing Energy
    /// Cascade "hidden inside the fur" of a polymorph and "off" on a person). None where the body shown is not laid
    /// out as the caster's (the caster's own surface is used then).
    pub(super) fn own_shown(&self) -> Option<crate::blobshadow::Posed> {
        self.hud.position?;
        let caster = self.casters.iter().find(|c| c.own)?;
        let [x, y, z] = self.own_base;
        let moved = crate::blobshadow::shown_move(self.follow_shift, [x, z, y], -self.follow_turn);
        let shown = crate::blobshadow::Posed::shown(self.own_tween.shown()?, caster.surface.skin_len(), &moved);
        (shown.len() == caster.surface.len()).then_some(shown)
    }
}

/// The posed body of the character standing nearest `point`, the own one moved on by `follow`.
fn posed_body(casters: &[crate::blobshadow::Caster], follow: [f32; 3], point: [f32; 3]) -> Option<crate::blobshadow::Caster> {
    casters
        .iter()
        .map(|c| ((c.translation[0] - point[0]).hypot(c.translation[1] - point[1]), c))
        .filter(|(d, _)| *d < 2.0)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, c)| if c.own { c.shifted(follow) } else { c.clone() })
}
