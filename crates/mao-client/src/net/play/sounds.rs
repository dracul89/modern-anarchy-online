//! The sounds of a frame: the effects', the casts', the hazards', the doors', the deaths' and the steps'.

use super::*;

impl Play {
    /// The sounds of a frame.
    ///
    /// The notes the animations went past play their sounds at the characters (FUN_100452d3), on the material
    /// under each one; and the deaths theirs.
    pub(super) fn frame_sounds(&mut self, airborne: bool) {
        if self.characters.is_some() {
            self.effect_sounds();
            let frame = self.state.nano_casts.frame(&|n, s| nano_stat(n, s));
            self.state.cast_sounds.extend(frame);
            for (at, id, delay, volume) in std::mem::take(&mut self.state.cast_sounds) {
                let Some(p) = (if at == self.own { Some(self.position) } else { self.state.position_of(at) }) else { continue };
                crate::audio::with(|m| m.play_game_sound(id, p, delay, volume, 0, 0.0, 100, 1, 0, [0.0; 3]));
            }
            // (the hazards' sounds: `PlayGameSound(id, at, 0, 1, 0, 0, 100, 1)`, FUN_10085b15, FUN_10099536, FUN_1007e0a8)
            crate::voices::set_stat_389(self.state.stats.get(&389).copied().unwrap_or(0));
            // (who speaks a `/voice` line: the character's name, breed (stat 4) and sex (stat 59))
            crate::voices::set_own(
                self.state.names.get(&self.own).map(|n| n.0.clone()).unwrap_or_default(),
                self.state.stats.get(&4).copied().unwrap_or(0) as u8,
                self.state.stats.get(&59).copied().unwrap_or(0) as u8,
            );
            let controllers = self.state.hazards.frame();
            self.state.hazard_sounds.extend(controllers);
            for (id, at) in std::mem::take(&mut self.state.hazard_sounds) {
                crate::audio::with(|m| m.play_game_sound(id, at, 0.0, 1.0, 0, 0.0, 100, 1, 0, [0.0; 3]));
            }
            self.mine_bleeps();
            // (a door opening or closing: its template's sound at its place, as `Door_t` plays it)
            for (id, at) in std::mem::take(&mut self.state.door_sounds_due) {
                crate::audio::with(|m| m.play_game_sound(id, at, 0.0, 1.0, 0, 0.0, 100, 1, 0, [0.0; 3]));
            }
            self.death_sounds();
            self.note_sounds(airborne);
        }
    }

    /// The effects' sound controls, made with the effects: a cast's at the caster, a tracer's at the caster
    /// and a hit's at the target as the shot lands
    pub(super) fn effect_sounds(&mut self) {
        if let Some(g) = self.gfx.as_ref() {
            let place = |id: u32| if id == self.own { Some(self.position) } else { self.state.shown_place(id) };
            let mut made: Vec<(u32, i32, f32)> = Vec::new();
            for &(caster, _, nano, _) in &self.state.cast_bursts {
                made.extend(nano_stat(nano, 428).map(|e| (caster, e as i32, 0.0)));
            }
            for &(caster, target, nano) in &self.state.shots_pending {
                made.extend(nano_stat(nano, 419).map(|e| (caster, e as i32, 0.0)));
                made.extend(nano_stat(nano, 361).map(|e| (target, e as i32, if caster != target { crate::effects::FLIGHT } else { 0.0 })));
            }
            for (at, effect, later) in made {
                let Some(p) = place(at) else { continue };
                for s in crate::sounds::effect_sounds(g, effect) {
                    crate::audio::with(|m| m.play_sound_command(s.id, p, s.velocity, s.volume, s.range, s.delay, s.defer + later, s.pitch));
                }
            }
        }
    }

    /// A mine's bleep: the client's body sphere from its breed's and sex's body mesh, the mine's from its
    /// `Mesh` stat's mesh, each by its scale, stat 360 / 100; the game clock's turns of a second
    pub(super) fn mine_bleeps(&mut self) {
        let turned = self.sounds.second_ticks.step();
        let Some(c) = &mut self.characters else { return };
        if self.state.hazards.map.values().any(|h| h.kind == crate::hazards::Kind::Mine) {
            let own_sphere = self.state.infos.get(&self.own).and_then(|i| {
                (c.build, c.robe) = (self.state.fatness(self.own), i.robe.unwrap_or(0) as i32);
                c.ensure_body(i.breed, i.sex);
                let packed = c.bodies.get(&(i.breed, i.sex, c.build, c.robe))?.as_ref()?.0.colour;
                let scale = self.state.stats.get(&360).map_or(1.0, |&s| s as f32 / 100.0);
                Some(crate::hazards::body_sphere(packed, scale))
            });
            if let Some(own_sphere) = own_sphere {
                let db = c.db.clone();
                let meshes = &self.sounds.mine_spheres;
                let sphere = |h: &crate::hazards::Hazard| -> Option<(f32, f32)> {
                    let mesh = *h.stats.get(&12)? as u32;
                    let packed = *meshes.borrow_mut().entry(mesh).or_insert_with(|| {
                        let object = db.get(mao_formats::resource::Id { kind: 0xf6951, instance: mesh }).ok()??;
                        Some(mao_formats::mesh::parse(&object).ok()?.colour)
                    });
                    let scale = h.stats.get(&360).map_or(1.0, |&s| s as f32 / 100.0);
                    Some(crate::hazards::body_sphere(packed?, scale))
                };
                let frame = crate::hazards::Frame { second: turned.0, other_second: turned.1, own: self.position, own_sphere, sphere: &sphere };
                for (id, at, pitch) in self.state.hazards.bleeps(&frame) {
                    crate::audio::with(|m| m.play_game_sound(id, at, 0.0, 1.0, 0, 0.0, pitch as i32, 1, 0, [0.0; 3]));
                }
            }
        }
    }

    /// The deaths' sounds.
    pub(super) fn death_sounds(&mut self) {
        let Some(c) = &mut self.characters else { return };
        for id in std::mem::take(&mut self.state.died) {
            let Some(at) = (if id == self.own { Some(self.position) } else { self.state.position_of(id) }) else { continue };
            let info = self.state.infos.get(&id);
            let set = info.and_then(|i| i.template).and_then(|t| c.set_of(t));
            if let Some(sound) = crate::sounds::death(set.map(|s| (s, self.sounds.rand.next() as u32)), info.map_or(0, |i| i.sex)) {
                crate::audio::with(|m| m.play_game_sound(sound, at, 0.0, 1.0, 0, 0.0, 100, 1, 0, [0.0; 3]));
            }
        }
    }

    /// The sounds of the notes the animations went past.
    pub(super) fn note_sounds(&mut self, airborne: bool) {
        // (the melee specials whose swing brought no attack note: their blows are shown late, `specials`)
        for (id, special, slot, target, amount) in self.state.late_special_blows() {
            let stands = (if target == self.own { Some(self.position) } else { self.state.position_of(target) }).map(|p| [p[0], p[2], p[1]]);
            let colour = self.state.weapon_of(id, slot).filter(|&w| w != 0 && special.own_item().is_none()).and_then(crate::net::blade_tint);
            self.state.special_struck.extend(crate::specials::struck(id, (target, stands), slot, special, amount, colour, self.sounds.rand.next() as u32));
        }
        let Some(c) = &mut self.characters else { return };
        for (id, event, template) in std::mem::take(&mut c.notes) {
            let Some(at) = (if id == self.own { Some(self.position) } else { self.state.position_of(id) }) else { continue };
            let set = template.and_then(|t| c.set_of(t)).map(|t| (t, self.sounds.rand.next() as u32));
            // (an attack's notes, FUN_10068e42: the weapon of the swing's place, the animation's +8, and what the
            // attack put on it)
            if matches!(event, 0xb | 0x8e..=0x91) {
                let Some(&(slot, began, _, class)) = self.state.swings.get(&id) else { continue };
                let (target, hit, amount) = self.state.attacks.get(&(id, slot)).copied().unwrap_or((0, 0, 0));
                // (a special's swing marks its rounds, each note the next one; Brawl's and Dimach's are the fists',
                // whatever the hand holds: `specials`)
                let special = crate::specials::Special::of_class(class);
                let round = self.state.swing_round(id, began);
                let fists = special.is_some_and(|s| s.own_item().is_some());
                // (a melee special's blow, where it is heard)
                if let Some((special, slot, target, amount)) = self.state.special_blow(id) {
                    let stands = (if target == self.own { Some(self.position) } else { self.state.position_of(target) }).map(|p| [p[0], p[2], p[1]]);
                    let colour = self.state.weapon_of(id, slot).filter(|&w| w != 0 && special.own_item().is_none()).and_then(crate::net::blade_tint);
                    self.state.special_struck.extend(crate::specials::struck(id, (target, stands), slot, special, amount, colour, self.sounds.rand.next() as u32));
                }
                // (the round itself, at the moment its sound is played: this client's own gun fire. Of the weapon the
                // place holds, or for a creature that holds none the natural weapon its attack named by its code,
                // CMB-016: a gun's ammunition kind, stat 420; else, for a creature only, the weapon's damage type,
                // stat 436, `gunfire`: a player's blade of fire or thrown cake has neither and fires nothing)
                let natural = || {
                    let code = self.state.swing_codes.get(&id).copied().filter(|&c| c != 0)?;
                    self.state.infos.get(&id)?.natural_weapons.iter().find(|w| w.2 == code).map(|w| w.0)
                };
                if let Some(fires) = self.state.weapon_of(id, slot).filter(|&w| w != 0).or_else(natural).filter(|_| !fists) {
                    let item = self.db.get(mao_formats::resource::Id { kind: mao_formats::item::TEMPLATE, instance: fires }).ok().flatten();
                    // (a nano deck's is a cast, whatever ammunition kind its template names: `gunfire::nano_deck`)
                    let deck = item.as_deref().and_then(crate::gunfire::nano_deck);
                    let item = item.as_deref().and_then(mao_formats::item::Item::parse);
                    let stat = |n: u32| item.as_ref().and_then(|i| i.stat(n)).map(|k| k as i32 as i64);
                    let creature = id != self.own && self.state.names.get(&id).is_some_and(|n| !n.1);
                    let stands = (if target == self.own { Some(self.position) } else { self.state.position_of(target) }).map(|p| [p[0], p[2], p[1]]);
                    let seed = self.sounds.rand.next() as u32;
                    let fired = match deck {
                        Some(colour) => Some(crate::gunfire::cast(id, (target, stands), slot, colour, hit, amount, seed)),
                        None => crate::gunfire::fired(id, (target, stands), slot, (stat(420), stat(436).filter(|_| creature)), hit, amount, seed),
                    };
                    self.state.gun_fired.extend(fired.map(|f| f.of_special(special, round)));
                }
                // (a melee energy weapon's hit, where it is heard: this client's own spark on the target, `blade`)
                if let Some(colour) = self.state.weapon_of(id, slot).filter(|&w| w != 0 && !fists).and_then(crate::net::blade_tint) {
                    let stands = (if target == self.own { Some(self.position) } else { self.state.position_of(target) }).map(|p| [p[0], p[2], p[1]]);
                    self.state.blade_struck.extend(crate::blade::struck(id, (target, stands), slot, Some(colour), hit, amount, self.sounds.rand.next() as u32));
                }
                let Some(weapon) = self.state.weapon_of(id, slot) else { continue };
                let data = self.db.get(mao_formats::resource::Id { kind: mao_formats::item::TEMPLATE, instance: weapon }).ok().flatten();
                let sounds = data.map(|d| mao_formats::item::class_sets(&d, 0x14)).unwrap_or_default();
                let target = (if target == self.own { Some(self.position) } else { self.state.position_of(target) }).map(|position| {
                    let info = self.state.infos.get(&target);
                    let max_health = if target == self.own { self.state.stats.get(&1).copied().unwrap_or(0) } else { self.state.health.get(&target).map_or(0, |h| h.1) };
                    let set = info.and_then(|i| i.template).and_then(|t| c.set_of(t)).map(|t| (t, self.sounds.rand.next() as u32));
                    crate::sounds::Target { position, max_health, set, breed: info.map_or(0, |i| i.breed), sex: info.map_or(0, |i| i.sex) }
                });
                let npc = id != self.own && !self.state.infos.get(&id).is_some_and(|i| i.is_player());
                let attack = crate::sounds::Attack { event, position: at, npc, weapon: &sounds, energy: self.state.weapon_energy.get(&(id, slot as u8)).copied(), hit, amount, target };
                for p in crate::sounds::attack(&attack, || self.sounds.rand.next() as u32) {
                    crate::audio::with(|m| m.play_game_sound(p.id, p.position, 0.0, p.volume, p.material, p.defer, 100, p.mode, 0, [0.0; 3]));
                }
                continue;
            }
            let (liquid, kind) = crate::sounds::liquid_depth(crate::liquid::current().as_deref(), at);
            let material = crate::sounds::liquid_material(crate::sounds::ground_material(self.land.terrain.as_deref(), &self.sounds.materials, at), liquid, kind);
            let note = crate::sounds::Note { event, set, falling: id == self.own && airborne, sneaking: self.state.sneaking.contains(&id), material, liquid };
            if let Some(p) = crate::sounds::note(&self.sounds.generic, &note) {
                crate::audio::with(|m| m.play_game_sound(p.id, at, 0.0, p.volume, p.material, 0.0, 100, 1, 0, [0.0; 3]));
                // (FUN_100452d3: a landing played without a set starts the environment's effect 0x2c there)
                if event == 0x85 && set.is_none() {
                    self.state.landings.push(at);
                }
            }
        }
    }
}
