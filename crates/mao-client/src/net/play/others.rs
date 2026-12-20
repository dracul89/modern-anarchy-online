//! The characters between the server's messages, and what is told of them.

use super::*;

impl Play {
    /// The others' movement, and the turn of those who fight.
    pub(super) fn others(&mut self, step: &Step) {
        let Step { dt, elevation, .. } = *step;
        // (flying, the vehicle is drawn nose up or down as it is reported)
        self.state.rotations.insert(self.own, n3::pitched_rotation(self.heading, elevation));
        // (the creatures the server walks: along their paths, after their targets)
        {
            // (their ground: the playfield's surfaces as one's own vehicle has them; where it has none, a generated
            // dungeon, the tile-map's ground and the floors of the props' meshes)
            let surface = self.land.zones.clone().map(|z| crate::vehicle::Ground { zones: z, terrain: self.land.terrain.clone().map(|t| {
                let s = t.height_scale;
                (t, s)
            }), offset: 0.0 });
            let (terrain, collision) = (self.land.terrain.as_ref(), &self.land.collision);
            let floors = |p: [f32; 3], up: f32, down: f32| {
                let tiles = terrain.map(|t| t.height_at(p[0], p[2], t.height_scale)).filter(|h| (p[1] - down..=p[1] + up).contains(h));
                let floor = collision.floor(p[0], p[2], p[1], up, down);
                tiles.into_iter().chain(floor).reduce(f32::max)
            };
            let below = |p: [f32; 3], depth: f32| match surface.as_ref() {
                Some(g) => g.line(p, [p[0], p[1] - depth, p[2]]).map(|(hit, _)| hit[1]),
                None => floors(p, 0.0, depth),
            };
            let under = |p: [f32; 3]| match surface.as_ref() {
                Some(g) => g.footing(p),
                None => floors(p, 0.6, 0.6),
            };
            self.state.walk_paths(dt, self.position, &Footing { below: &below, under: &under });
        }
        // (the tower sites' lightning rolls)
        self.state.tower_lightning(dt);
        // (and the other characters between their movement messages)
        self.state.move_others(dt, &|x, z| self.land.terrain.as_ref().map(|t| t.height_at(x, z, t.height_scale)));
        // (and the others fighting turn the same way, between the server's rotations)
        let fighters: Vec<(u32, u32)> = self.state.fighting.iter().map(|(&a, &b)| (a, b)).filter(|&(id, _)| id != self.own).collect();
        self.state.facings.retain(|id, _| *id == self.own || self.state.fighting.contains_key(id));
        for (id, target) in fighters {
            let (Some(at), Some(target_at)) = (self.state.position_of(id), if target == self.own { Some(self.position) } else { self.state.position_of(target) }) else { continue };
            let moving = self.state.last_move.get(&id).is_some_and(|t| t.elapsed() < Duration::from_millis(900));
            let q = self.state.rotations.get(&id).copied().unwrap_or([0.0, 0.0, 0.0, 1.0]);
            let before = 2.0 * q[1].atan2(q[3]);
            let after = self.state.facings.entry(id).or_default().step(before, at, target_at, moving, dt);
            if after != before {
                self.state.rotations.insert(id, [0.0, (after * 0.5).sin(), 0.0, (after * 0.5).cos()]);
            }
        }
    }

    /// The character's own place among the others'.
    pub(super) fn own_place(&mut self, keys: &Input, step: &Step) {
        let Step { walk, speed, .. } = *step;
        self.state.own_moving = walk != 0 || keys.strafe != 0;
        if walk != 0 || keys.turn != 0 || keys.strafe != 0 || self.motion.moving != 0 || self.motion.airborne {
            self.state.entities.insert(self.own, (self.position, 0));
            if walk != 0 || keys.strafe != 0 {
                self.state.last_move.insert(self.own, Instant::now());
                self.state.speeds.insert(self.own, speed.abs());
            }
        } else if let Some(e) = self.state.entities.get(&self.own) {
            if (0..3).map(|k| (e.0[k] - self.position[k]).powi(2)).sum::<f32>().sqrt() > 3.0 {
                eprintln!("[{:6.1}] the server moved us from {position:?} to {:?}", self.clock.elapsed().as_secs_f32(), e.0, position = self.position);
            }
            self.position = e.0;
        }
    }

    /// The map uncovered about the character.
    pub(super) fn reveal_map(&mut self) {
        if self.last_reveal.elapsed() >= Duration::from_millis(120) {
            self.last_reveal = Instant::now();
            if let Some(patch) = self.map.reveal(self.position, self.land.terrain.as_deref(), self.motion.offset, &self.land.collision) {
                // (Patches pile up until the interface takes them; a new grid replaces what came before.)
                self.pending.map = Some(match self.pending.map.take() {
                    Some(mut old) if patch.reset.is_none() => {
                        old.cells.extend(patch.cells);
                        old
                    }
                    Some(mut old) => {
                        old.cells.clear();
                        old.cells.extend(patch.cells);
                        old.reset = patch.reset;
                        old.ground = patch.ground;
                        old
                    }
                    None => patch,
                });
            }
        }
    }

    /// The doors about, and the bank and the containers left behind.
    pub(super) fn leave_containers(&mut self) {
        // (the character's body sphere, as for a mine: its breed's and sex's mesh, by its scale)
        let own_sphere = self.characters.as_mut().zip(self.state.infos.get(&self.own)).and_then(|(c, i)| {
            (c.build, c.robe) = (self.state.fatness(self.own), i.robe.unwrap_or(0) as i32);
            c.ensure_body(i.breed, i.sex);
            let packed = c.bodies.get(&(i.breed, i.sex, c.build, c.robe))?.as_ref()?.0.colour;
            Some(crate::hazards::body_sphere(packed, self.state.stats.get(&360).map_or(1.0, |&s| s as f32 / 100.0)))
        });
        self.state.tick_doors(self.position, own_sphere.unwrap_or(NO_MESH_SPHERE));
        // (the bank, open, from where the character stood when it came: more than 5 m away and it is closed and
        // the server told, `CharacterAction` 0x6a with nothing named (FUN_1003f8fc's bank branch))
        if let Some(anchor) = self.state.bank_anchor
            && !bank_in_reach(self.position, own_sphere.unwrap_or(NO_MESH_SPHERE), anchor)
        {
            eprintln!("[{:6.1}] walked away from the bank: closed, told the server (action 0x6a)", self.clock.elapsed().as_secs_f32());
            let _ = self.connection.send(&n3::character_action(self.own, 0x6a, (0, 0), (0, 0)));
            self.state.bank_anchor = None;
            self.state.loots.retain(|l| l.identity.0 != crate::loot::BANK);
            self.state.loot_changed = true;
        }
        // (a corpse or chest open, not one's own, out of reach (FUN_1005a1e7: more than 5 m away, or in a dungeon in
        // another room behind a shut door): closed and the server told, `CharacterAction` 0x8e naming it
        // (FUN_1003f8fc's first branch))
        let own_corpse = self.state.corpses.get(&self.own).copied();
        let now = Instant::now();
        let open = |n: u8| self.state.doors_open.get(&n).is_some_and(|until| *until > now);
        // (`PosToRoom` of the two spheres' centres: the corpse's is the client's no-mesh sphere)
        let own_centre_y = self.position[1] + own_sphere.unwrap_or(NO_MESH_SPHERE).0;
        let rooms_join = |at: [f32; 3]| {
            let (own_centre, centre) = ([self.position[0], own_centre_y, self.position[2]], [at[0], at[1] + NO_MESH_SPHERE.0, at[2]]);
            self.rooms.interior.as_ref().is_none_or(|i| self.rooms.state.rooms_reach(i, own_centre, centre, &open))
        };
        let away: Vec<(u32, u32)> = self.state
            .loots
            .iter()
            .filter(|l| matches!(l.identity.0, 0xc76a | 0xc749) && Some(l.identity.1) != own_corpse)
            .filter(|l| self.state.objects.get(&l.identity.1).is_some_and(|&at| !trade_in_reach(self.position, own_sphere.unwrap_or(NO_MESH_SPHERE), at, NO_MESH_SPHERE) || !rooms_join(at)))
            .map(|l| l.identity)
            .collect();
        for identity in away {
            eprintln!("[{:6.1}] walked away from the container {:#x}:{:#x}: closed, told the server (action 0x8e)", self.clock.elapsed().as_secs_f32(), identity.0, identity.1);
            let _ = self.connection.send(&n3::character_action(self.own, 0x8e, (0, 0), identity));
            self.state.loots.retain(|l| l.identity != identity);
            self.state.loot_changed = true;
        }
    }

    /// Other characters under a polymorph or a vehicle program: the programs running on them (`others_nanos`),
    /// less those whose time is up (a few seconds' grace: the server's `Buff` is what ends one in view).
    pub(super) fn others_programs(&mut self) {
        self.state.others_nanos.retain(|_, nanos| {
            nanos.retain(|_, (ms, at)| at.elapsed().as_millis() < u128::from(*ms) + 3000);
            !nanos.is_empty()
        });
        self.state.morphs.retain(|who, _| *who == self.own);
        self.state.riding.retain(|who, _| *who == self.own);
        for (&who, nanos) in &self.state.others_nanos {
            for &nano in nanos.keys() {
                let creature = *self.cache.polymorphs.entry(nano).or_insert_with(|| {
                    let data = self.db.get(mao_formats::resource::Id { kind: 0xfde85, instance: nano }).ok().flatten()?;
                    mao_formats::item::Item::parse(&data).filter(|t| t.stat(75) == Some(mao_formats::item::POLYMORPH_STRAIN))?;
                    let creature = mao_formats::item::polymorph_template(&data)?;
                    self.db.get(mao_formats::resource::Id { kind: 0xfde97, instance: creature }).ok().flatten().map(|_| creature)
                });
                if let Some(creature) = creature {
                    self.state.morphs.insert(who, creature);
                }
                // (and on a vehicle program, its board or bike)
                let vehicle = *self.cache.vehicles.entry(nano).or_insert_with(|| self.db.get(mao_formats::resource::Id { kind: 0xfde85, instance: nano }).ok().flatten().is_some_and(|d| mao_formats::item::is_vehicle_program(&d)));
                if vehicle {
                    self.state.riding.insert(who, nano);
                }
            }
        }
        // (the deformer hits run their course: the control ends at its duration)
        self.state.deforms.retain(|_, (d, at)| d.duration <= 0.0 || at.elapsed().as_secs_f32() < d.duration);
    }

    /// The tower sites' lightning: the effect's sound controls at the first tower, its beams for the frame, which
    /// finds the two attach points on the towers' bodies.
    pub(super) fn effects_made(&mut self) {
        for (a, b) in std::mem::take(&mut self.state.tower_bolts_made) {
            let Some(g) = self.gfx.as_ref() else { continue };
            let (Some(from), Some(to)) = (self.state.shown_place(a), self.state.shown_place(b)) else { continue };
            for s in crate::sounds::effect_sounds(g, TOWER_BOLT_EFFECT) {
                crate::audio::with(|m| m.play_sound_command(s.id, from, s.velocity, s.volume, s.range, s.delay, s.defer, s.pitch));
            }
            if let Some(visual) = g.visual(TOWER_BOLT_EFFECT) {
                self.state.tower_bolts.push(crate::effects::Bolt { from: [from[0], from[2], from[1]], to: [to[0], to[2], to[1]], attach: (TOWER_BOLT_ATTACH, TOWER_BOLT_ATTACH), visual });
            }
        }
        // The spell lists' effects (`spelllist`): each made on its character with its sound controls; a flare (kind 1005,
        // `_GfxControlFlare_t`) burns where the character stood, as the mines' blasts do, any other runs on the character
        // with its running programs. The same effect made again starts again.
        for (who, effect, seconds) in std::mem::take(&mut self.state.spell_effects_made) {
            let Some(g) = self.gfx.as_ref() else { continue };
            let Some(p) = (if who == self.own { Some(self.position) } else { self.state.shown_place(who) }) else { continue };
            for s in crate::sounds::effect_sounds(g, effect) {
                crate::audio::with(|m| m.play_sound_command(s.id, p, s.velocity, s.volume, s.range, s.delay, s.defer, s.pitch));
            }
            if g.get(effect).and_then(mao_formats::gfx::Flare::read).is_some() {
                self.state.placed_effects.push((effect, p, None));
            } else if g.visual(effect).is_some() {
                self.state.spell_effects.entry(who).or_default().insert(effect, (Instant::now(), seconds));
            }
        }
        self.state.spell_effects.retain(|_, effects| {
            effects.retain(|_, (began, seconds)| seconds.is_none_or(|s| began.elapsed().as_secs_f32() < s));
            !effects.is_empty()
        });
    }

    /// Each pet's running programs, for the pet window's list under it: worked out anew when a pet's set of
    /// programs changes; a pet that is not in the playfield has none, as the original's list is cleared
    pub(super) fn pet_programs(&mut self) {
        {
            let lists: Vec<(u32, Vec<(u32, Option<u32>, Instant)>)> = self.state.pets.values().map(|p| (p.1, if self.state.entities.contains_key(&p.1) { self.state.nanos_on(p.1) } else { Vec::new() })).collect();
            let key: Vec<(u32, Vec<u32>)> = lists.iter().map(|(pet, list)| (*pet, list.iter().map(|n| n.0).collect())).collect();
            if key != self.shown.pet_nanos {
                self.shown.pet_nanos = key;
                let now = Instant::now();
                crate::pets::set_nanos(
                    lists
                        .into_iter()
                        .map(|(pet, list)| {
                            let running: Vec<(u32, u32)> = list.iter().map(|&(nano, left, since)| (nano, left.unwrap_or(0).saturating_sub(since.elapsed().as_millis().min(u128::from(u32::MAX)) as u32))).collect();
                            (pet, Arc::new(crate::ncu::describe(&self.db, &self.gear_textures, &running, now)))
                        })
                        .collect(),
                );
            }
        }
    }

    /// The target NCU windows' lists: the selected target's nanos and the fight target's, told when either's
    /// target or set of nanos changes.
    pub(super) fn target_nanos(&mut self) -> Option<[Option<Vec<crate::ncu::NanoInfo>>; 2]> {
            let ids = [self.target, self.state.fighting.get(&self.own).copied()];
            let lists = ids.map(|id| id.map(|id| self.state.nanos_on(id)));
            let key = [0, 1].map(|k| ids[k].map(|id| (id, lists[k].iter().flatten().map(|n| n.0).collect::<Vec<u32>>())));
            (key != self.shown.target_nanos).then(|| {
                self.shown.target_nanos = key;
                lists.map(|list| {
                    list.map(|list| {
                        let now = Instant::now();
                        let running: Vec<(u32, u32)> = list
                            .iter()
                            .map(|&(nano, left, since)| {
                                // (a nano announced without its time: its whole duration from when it was first seen)
                                let whole = left.unwrap_or_else(|| {
                                    *self.cache.durations.entry(nano).or_insert_with(|| {
                                        let data = self.db.get(mao_formats::resource::Id { kind: 0xfde85, instance: nano }).ok().flatten();
                                        // (the stat is in hundredths of a second)
                                        data.as_deref().and_then(mao_formats::item::Item::parse).and_then(|t| t.stat(8)).unwrap_or(0).saturating_mul(10)
                                    })
                                });
                                (nano, whole.saturating_sub(since.elapsed().as_millis().min(u128::from(u32::MAX)) as u32))
                            })
                            .collect();
                        crate::ncu::describe(&self.db, &self.gear_textures, &running, now)
                    })
                })
            })
    }
}
