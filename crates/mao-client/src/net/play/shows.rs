//! What the window draws over the world: the effects, the tags, the dots and the target bars.

use super::*;

/// The effects running on a character: who, whether one's own, where, its facing, its body (breed, sex, fatness).
type Aura = (u32, bool, [f32; 3], f32, Option<(i32, i32, i32)>, Vec<(u32, mao_formats::gfx::Visual)>);

/// A script object's effect: its number, where, its x and z axes, and the effect itself the first time.
type Placed = (u64, [f32; 3], [[f32; 3]; 2], Option<mao_formats::gfx::Visual>);

impl Play {
    /// The map's dots.
    pub(super) fn map_dots(&self) -> Vec<([f32; 2], crate::automap::DotKind)> {
        let own_side = self.state.stats.get(&33).copied().unwrap_or(0) as u8;
        self.state
            .entities
            .iter()
            .filter(|(id, _)| **id != self.own)
            .filter_map(|(id, (p, _))| {
                let info = self.state.infos.get(id)?;
                let kind = if self.target == Some(*id) {
                    crate::automap::DotKind::Target
                } else if info.is_player() && *id < DYNAMIC_NPC {
                    crate::automap::DotKind::Player
                } else if crate::combat::friendly(own_side, info.side) {
                    crate::automap::DotKind::Friendly
                } else {
                    crate::automap::DotKind::Hostile
                };
                Some(([p[0], p[2]], kind))
            })
            .collect()
    }

    /// The playfield map's characters.
    pub(super) fn pf_dots(&self) -> Vec<([f32; 2], crate::automap::PfKind)> {
        let team: Vec<u32> = crate::team::with(|t| t.members.iter().chain(t.others.iter().flatten()).map(|m| m.id).collect());
        self.state
            .entities
            .iter()
            .filter(|(id, (p, _))| **id != self.own && ((p[0] - self.position[0]).powi(2) + (p[2] - self.position[2]).powi(2)).sqrt() <= 500.0)
            // (a tower is no dot, its stat 388 not 0: the map draws the towers from their own list)
            .filter(|(id, _)| !self.state.is_tower(**id))
            .filter_map(|(id, (p, _))| {
                let info = self.state.infos.get(id)?;
                let kind = if self.target == Some(*id) { crate::automap::PfKind::Selected } else { crate::automap::PfKind::of(info.side, team.contains(id)) };
                Some(([p[0], p[2]], kind))
            })
            .collect()
    }

    /// The effects running on the characters.
    pub(super) fn auras(&mut self) -> Vec<Aura> {
        // (the character's own programs from its list, the others' from `others_nanos`)
        let mut aura_of = |nano: u32| -> Option<mao_formats::gfx::Visual> {
            self.cache.auras
                .entry(nano)
                .or_insert_with(|| {
                    let data = self.db.get(mao_formats::resource::Id { kind: 0xfde85, instance: nano }).ok().flatten()?;
                    // (the running effect of a program is its `EffectType` stat)
                    let effect = mao_formats::item::Item::parse(&data)?.stat(413)?;
                    self.gfx.as_ref()?.visual(effect as i32)
                })
                .clone()
        };
        let mut list: Vec<Aura> = Vec::new();
        // (the body the ring is fitted to: breed, sex and the fatness stat 47)
        let body = |id: u32| -> Option<(i32, i32, i32)> {
            let info = self.state.infos.get(&id)?;
            let fatness = if id == self.own { self.state.stats.get(&47).copied().unwrap_or(1) as i32 } else { self.state.fatness(id) };
            Some((info.breed as i32, info.sex as i32, fatness))
        };
        // (the spell lists' effects on each character, keyed apart from the programs by the top bit)
        let spell_visuals = |id: u32| -> Vec<(u32, mao_formats::gfx::Visual)> {
            let Some(effects) = self.state.spell_effects.get(&id) else { return Vec::new() };
            effects
                .keys()
                .filter_map(|&e| {
                    let g = self.gfx.as_ref()?;
                    let look = match self.state.spell_colours.get(&(id, e)) {
                        Some(&(start, stop)) => g.visual_coloured(e, start, stop)?,
                        None => g.visual(e)?,
                    };
                    Some((0x8000_0000 | e as u32, look))
                })
                .collect()
        };
        let mut add = |id: u32, own_character: bool, at: [f32; 3], nanos: Vec<u32>| {
            // (every running program's effect, as the original draws each: no count is kept back)
            let mut auras: Vec<(u32, mao_formats::gfx::Visual)> = nanos.into_iter().filter_map(|n| aura_of(n).map(|v| (n, v))).collect();
            auras.extend(spell_visuals(id));
            if !auras.is_empty() {
                let facing = self.state.rotations.get(&id).map(|q| 2.0 * q[1].atan2(q[3])).unwrap_or(0.0);
                list.push((id, own_character, [at[0], at[2], at[1]], facing, body(id), auras));
            }
        };
        add(self.own, true, self.position, self.state.nanos.clone());
        for (id, nanos) in &self.state.others_nanos {
            if let Some((p, _)) = self.state.entities.get(id).filter(|_| *id != self.own) {
                add(*id, false, *p, nanos.keys().copied().collect());
            }
        }
        for id in self.state.spell_effects.keys().filter(|id| **id != self.own && !self.state.others_nanos.contains_key(id)) {
            if let Some((p, _)) = self.state.entities.get(id) {
                add(*id, false, *p, Vec::new());
            }
        }
        list
    }

    /// The casts' effects.
    pub(super) fn bursts(&mut self) -> Vec<crate::effects::CastShow> {
        std::mem::take(&mut self.state.cast_bursts)
            .into_iter()
            .filter_map(|(caster, _target, nano, lasts)| {
                let at = if caster == self.own { self.position } else { self.state.entities.get(&caster)?.0 };
                let cast = self.cache.bursts
                    .entry(nano)
                    .or_insert_with(|| {
                        let data = self.db.get(mao_formats::resource::Id { kind: 0xfde85, instance: nano }).ok().flatten()?;
                        // (the cast effect of a program is its `CastEffectType` stat, a `_GfxControlSpell1_t` template)
                        let effect = mao_formats::item::Item::parse(&data)?.stat(428)?;
                        self.gfx.as_ref()?.cast(effect as i32)
                    })
                    .clone()?;
                let heading = self.state.rotations.get(&caster).map(|q| 2.0 * q[1].atan2(q[3])).unwrap_or(0.0);
                // (the effect lasts the cast, `_GfxControlSpell1_t` deleted by the casting state as it ends: the
                // cast's own time, NAN-002; an instant cast shows none)
                (lasts > 0.0).then_some(crate::effects::CastShow { feet: [at[0], at[2], at[1]], heading, cast, length: lasts })
            })
            .collect()
    }

    /// The shots of the casts done; a hit that bends its target's mesh is noted in `landed`.
    pub(super) fn shots(&mut self, landed: &mut Vec<(u32, mao_formats::gfx::Deform)>) -> Vec<crate::effects::Shot> {
        std::mem::take(&mut self.state.shots_pending)
            .into_iter()
            .filter_map(|(caster, target, nano)| {
                let place = |id: u32| if id == self.own { Some(self.position) } else { self.state.entities.get(&id).map(|e| e.0) };
                let (from, to) = (place(caster)?, place(target).unwrap_or(place(caster)?));
                let (tracer, hit) = self.cache.shots
                    .entry(nano)
                    .or_insert_with(|| {
                        let data = self.db.get(mao_formats::resource::Id { kind: 0xfde85, instance: nano }).ok().flatten();
                        let template = data.as_deref().and_then(mao_formats::item::Item::parse);
                        let effect = |stat: u32| template.as_ref().and_then(|t| t.stat(stat)).and_then(|id| self.gfx.as_ref()?.visual(id as i32));
                        // (a program's tracer is its `TracerEffectType`, what it does on landing its `HitEffectType`)
                        (effect(419), effect(361))
                    })
                    .clone();
                if tracer.is_none() && hit.is_none() {
                    return None;
                }
                // (a hit that bends the target's mesh is noted for its character)
                // (a bundle's deformer too)
                let bent = match &hit {
                    Some(mao_formats::gfx::Visual::Deform(d)) => Some(d),
                    Some(mao_formats::gfx::Visual::Meta(children)) => children.iter().find_map(|c| if let mao_formats::gfx::Visual::Deform(d) = c { Some(d) } else { None }),
                    _ => None,
                };
                if let Some(d) = bent {
                    landed.push((target, d.clone()));
                }
                // (Z up: from the caster's hands to the target's chest)
                Some(crate::effects::Shot { from: [from[0], from[2], from[1] + 1.1], to: [to[0], to[2], to[1] + 1.2], tracer, hit })
            })
            .collect()
    }

    /// The scripts' effects that go with an object.
    pub(super) fn placed(&mut self) -> Vec<Placed> {
        self.scripts.universal
            .iter_mut()
            .map(|(key, o, effect, sent)| {
                let at = o.variable_named("Position").map_or(self.position, |v| crate::fxs::vector_of(&v));
                let q = o.variable_named("Rotation").map_or([0.0, 0.0, 0.0, 1.0], |v| crate::fxs::quaternion_of(&v));
                let (mut x, mut z) = ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
                crate::fxs::math::rotate_by(&mut x, &q);
                crate::fxs::math::rotate_by(&mut z, &q);
                let visual = if std::mem::replace(sent, true) { None } else { self.gfx.as_ref().and_then(|g| g.visual(*effect)) };
                (*key, [at[0], at[2], at[1]], [[x[0], x[2], x[1]], [z[0], z[2], z[1]]], visual)
            })
            .collect()
    }

    /// The name tags over the characters.
    pub(super) fn nameplates(&self) -> Vec<crate::nametag::Tag> {
        let own_level = self.state.stats.get(&54).copied().unwrap_or(1);
        let range = self.state.stats.get(&275).copied();
        let orgs_shown = crate::prefs::get("IsOrgNameShownOverHead").is_some_and(|v| v != 0.0);
        let attacking = self.state.fighting.get(&self.own).copied();
        let tag = |id: u32, brackets: Option<bool>| -> Option<crate::nametag::Tag> {
            let p = if id == self.own { self.position } else { self.state.entities.get(&id).map(|e| self.state.drawn_place(id, e.0))? };
            let info = self.state.infos.get(&id);
            let name = self.state.names.get(&id).map(|n| n.0.clone()).filter(|n| !n.is_empty()).or_else(|| info.map(|i| i.name.clone()).filter(|n| !n.is_empty()))?;
            let side = info.map_or_else(|| self.state.stats.get(&33).copied().unwrap_or(0) as u8, |i| i.side);
            let level = if id == self.own { own_level } else { self.state.levels.get(&id).map_or(0, |l| *l as i64) };
            Some(crate::nametag::Tag {
                at: [p[0], p[2], p[1] + crate::nametag::height(self.tag_heights.get(&id).copied())],
                own: id == self.own,
                name,
                // (the flags are stat 0: one's own stat, another's from its info packet, where they are
                // the word after the name. Stat 345 is known of oneself only: another player's is not
                // kept, so the red of FUN_1002596c shows on one's own tag alone.)
                colour: crate::nametag::name_colour(
                    if id == self.own { self.state.stats.get(&0).copied().unwrap_or(0) as u32 } else { info.map_or(0, |i| i.flags2) },
                    id == self.own && self.state.stats.get(&345).is_some_and(|v| *v != 0),
                ),
                org: self.state.orgs.get(&id).filter(|_| orgs_shown).map(|o| (o.clone(), side)),
                brackets,
                health: self.state.health.get(&id).copied(),
                consider: crate::nametag::consider(own_level, range, level),
                hidden: false,
            })
        };
        let mut tags = Vec::new();
        if crate::prefs::on("ShowAllNames") {
            tags.extend(self.state.entities.keys().filter(|id| **id != self.own && Some(**id) != self.target && Some(**id) != attacking).filter_map(|id| tag(*id, None)));
        }
        tags.extend(self.target.filter(|t| *t == self.own || self.state.infos.contains_key(t)).and_then(|t| tag(t, Some(false))));
        tags.extend(attacking.and_then(|a| tag(a, Some(true))));
        tags
    }

    /// The control center's target bars.
    pub(super) fn target_bars(&self) -> Vec<crate::ui::TargetBar> {
        let fighting = self.state.fighting.get(&self.own).copied();
        let own_level = self.state.stats.get(&54).copied().unwrap_or(1);
        let range = self.state.stats.get(&275).copied();
        let targets_target = crate::prefs::get("Targetstarget").is_some_and(|v| v != 0.0);
        let bar = |t: u32, hostile: bool, title: &str| -> Option<crate::ui::TargetBar> {
            let name = self.state.names.get(&t).map(|n| n.0.clone()).filter(|n| !n.is_empty()).or_else(|| self.state.infos.get(&t).map(|i| i.name.clone()))?;
            let p = if t == self.own { self.position } else { self.state.position_of(t)? };
            let distance = ((p[0] - self.position[0]).powi(2) + (p[2] - self.position[2]).powi(2)).sqrt();
            let hp = self.state.health.get(&t).map(|&(hp, max)| (hp, max)).or_else(|| self.state.last_hp.get(&t).map(|&hp| (hp, 0)));
            let character = t == self.own || self.state.infos.contains_key(&t);
            let level = if t == self.own { Some(own_level) } else { self.state.levels.get(&t).map(|&l| l as i64) };
            let fill = if character { crate::nametag::consider_colour(crate::nametag::consider(own_level, range, level.unwrap_or(0))) } else { 0xff_ffff };
            let kind = if hostile { crate::automap::DotKind::Hostile } else { crate::automap::DotKind::Friendly };
            let of = self.state.fighting.get(&t).copied().filter(|&f| f != 0 && targets_target);
            let target_of = of.and_then(|f| self.state.names.get(&f).map(|n| n.0.clone()).or_else(|| self.state.infos.get(&f).map(|i| i.name.clone())));
            let target_of_select = of.filter(|&f| target_of.is_some() && self.state.can_click_target_target(t, f));
            Some(crate::ui::TargetBar { hostile, selected: self.target == Some(t), title: title.to_string(), name_colour: if hostile { 0xff_4444 } else { 0xff_ffff }, fill, target_of, target_of_select, name, level, hp, distance, kind })
        };
        let mut bars = Vec::new();
        if let Some(s) = self.target.filter(|s| Some(*s) != fighting) {
            bars.extend(bar(s, false, if s == self.own || self.state.infos.contains_key(&s) { "Nano Target" } else { "Selection" }));
        }
        if let Some(f) = fighting {
            bars.extend(bar(f, true, if self.target == Some(f) { "Nano & Fighting Target" } else { "Fighting Target" }));
        }
        bars
    }

    /// The character's own bags that are open.
    pub(super) fn own_bags(&mut self) -> Vec<crate::loot::LootView> {
        // (a bag that left the inventory has no window any more)
        let worn = &self.state.worn;
        self.state.bags.retain(|identity, _| worn.iter().any(|e| e.container == *identity));
        let level = self.state.stats.get(&0x36).copied().unwrap_or(1);
        self.state
            .bags
            .values()
            .filter(|bag| !self.state.silent_bags.contains(&bag.identity))
            .map(|bag| {
                // (titled with the bag's own name: the item's)
                let item = self.state.worn.iter().find(|e| e.container == bag.identity).cloned();
                let title = item.and_then(|e| crate::gear::from_entries(&self.db, &self.gear_textures, &[e], level).pop()).map_or_else(|| crate::loot::title(bag.identity.0).to_string(), |g| g.name);
                crate::loot::LootView { own: true, opened: 0, title, identity: bag.identity, handle: bag.handle, items: crate::gear::from_entries(&self.db, &self.gear_textures, &bag.entries, level) }
            })
            .collect()
    }
}
