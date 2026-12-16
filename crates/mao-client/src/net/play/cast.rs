//! The nano programs cast.

use super::*;

impl Play {
    /// A nano program to cast, at the target (not a usable object) or at oneself.
    pub(super) fn cast(&mut self, keys: &Input) {
        if keys.cast.0 != self.seen.cast {
            self.seen.cast = keys.cast.0;
            'cast: {
            // (0x1001b5d4 asks the character's byte +0x21d before anything: set, feared or held by the spell 0xcff0,
            // nothing is cast and `Feedback_UnableToExecuteOnThisTarget` is told, with its category 0x42000018)
            // (the client's own check first: FUN_1004fbe4, the character's state and the cost (`combat::cast_refusal`),
            // then the nano and its target (`World::nano_target_refusal`); every refusal ends with the cast's own
            // `Feedback_UnableToExecuteOnThisTarget`, which a held character gets alone)
            let stat = |s: u32| self.state.stats.get(&s).copied();
            let bits = self.state.own_state_bits();
            let caster = crate::combat::Caster {
                dead: self.state.own_dead,
                vehicle: stat(0x296).unwrap_or(0) != 0,
                forbidden: bits & 0x800 != 0,
                unavailable: bits & 2 == 0,
                moving: keys.forward || keys.back || keys.strafe != 0 || self.travel.goto.is_some(),
                swimming: self.state.swimming.contains(&self.own),
                crawling: self.state.own_crawling,
                falling: self.motion.airborne,
                sitting: self.sitting,
                nano: stat(214).unwrap_or(0),
            };
            let modifier = crate::combat::nano_cost_modifier(stat(318).unwrap_or(100), stat(4).unwrap_or(0), true);
            let held = self.state.own_held();
            let refusal = if held { None } else { crate::combat::cast_refusal(caster, nano_stat(keys.cast.1, 407).unwrap_or(0), modifier) };
            let mut lines: Option<Vec<String>> = (held || refusal.is_some()).then(|| refusal.into_iter().filter(|r| !r.0.is_empty()).map(|(name, number)| number.map_or_else(|| crate::feedback::plain(name), |n| crate::feedback::with_number(name, n))).collect());
            if lines.is_none() {
                // (the requirements' "On Target" reads the selection, and the line of sight is the special attack's)
                self.state.selected = self.target;
                let sight_terrain = self.land.terrain.clone().map(|t| (t, self.motion.offset));
                let sight_ground = self.land.zones.clone().map(|z| crate::vehicle::Ground { zones: z, terrain: self.land.terrain.clone().map(|t| {
                    let s = t.height_scale;
                    (t, s)
                }), offset: self.motion.offset });
                let sight = |a: [f32; 3], b: [f32; 3]| crate::camera::playfield_line_of_sight(sight_ground.as_ref(), sight_terrain.as_ref(), Some(&*self.land.collision), self.rooms.interior.as_deref(), &self.rooms.shown, None, a, b);
                lines = self.state.nano_target_refusal(keys.cast.1, self.target, &sight);
            }
            if let Some(lines) = lines {
                for line in lines.into_iter().chain([crate::feedback::plain("Feedback_UnableToExecuteOnThisTarget")]) {
                    self.state.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::Combat, line));
                }
                break 'cast;
            }
            self.state.asked_casts.insert(keys.cast.1, Instant::now());
            let plays = self.state.nano_casts.gather(self.own, keys.cast.1, &|n, s| nano_stat(n, s));
            self.state.cast_sounds.extend(plays.into_iter().map(|(id, delay, volume)| (self.own, id, delay, volume)));
            let aim = self.target.filter(|t| !self.state.objects.contains_key(t));
            let _ = self.connection.send(&n3::cast_nano(self.own, aim, keys.cast.1));
            let name = self.db.get(mao_formats::resource::Id { kind: 0xfde85, instance: keys.cast.1 }).ok().flatten().and_then(|d| mao_formats::item::Item::parse(&d)).map_or_else(|| format!("nano #{}", keys.cast.1), |t| t.name);
            // (N3Msg_CastNanoSpell, 0x1001b5d4: feedback 0x47 with the nano's name)
            self.state.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::Combat, crate::feedback::executing(&name)));
            }
        }
    }
}
