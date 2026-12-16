//! The nano programs: casts and the programs taken off.
//!
//! `World::add` hands every message to `add_nanos`; each method here takes the one it is for and leaves the rest.

use super::*;

impl World {
    pub(super) fn add_nanos(&mut self, m: &Message) {
        self.program_taken_off(m);
        self.nano_cast(m);
    }

    /// `Buff` (`BuffIIR_c`, reader FUN_10072684: a short, and when it is 0 an identity whose instance is the nano
    /// and whose type word is who took it off): the program is taken off the message's character, `program_ended`.
    fn program_taken_off(&mut self, m: &Message) {
        if m.kind == 0x39343c68 && m.data.len() >= 11 && m.data[1..3] == [0, 0] {
            let nano = u32::from_be_bytes(m.data[7..11].try_into().unwrap());
            self.program_ended(m.identity.1, nano);
        }
    }

    /// A nano cast: told when it is the character's own or is cast on it.
    fn nano_cast(&mut self, m: &Message) {
        if m.kind == 0x25314d6d {
            if let Ok(p) = mao_net::schema::Schema::global().parse_n3(m.kind, &m.data) {
                let id = |name: &str| p.value.get(name).and_then(|v| v.get("Instance")).and_then(mao_net::schema::Value::as_int).unwrap_or(0) as u32;
                let nano = p.value.get("NanoId").and_then(mao_net::schema::Value::as_int).unwrap_or(0) as u32;
                let (caster, target) = (id("Caster"), id("Target"));
                // An aura is cast again and again by the server while it runs: that is the nano staying on, not a new cast, so
                // the repeats say nothing, show nothing and play no casting animation.
                let mut repeat = false;
                if caster == target {
                    let asked = caster == self.own && self.asked_casts.get(&nano).is_some_and(|t| t.elapsed() < Duration::from_secs(3));
                    repeat = !asked && (self.self_casts.get(&(caster, nano)).is_some_and(|t| t.elapsed() < Duration::from_secs(600)) || (caster == self.own && self.nanos.contains(&nano)));
                    self.self_casts.insert((caster, nano), Instant::now());
                }
                if !repeat {
                    if caster == self.own || target == self.own {
                        self.casts.push((caster, target, nano));
                    }
                    if caster == self.own {
                        self.start_cast_timer(nano);
                    }
                    let plays = self.nano_casts.cast(caster, target, nano, &|n, s| nano_stat(n, s));
                    self.cast_sounds.extend(plays.into_iter().map(|(id, delay, volume)| (caster, id, delay, volume)));
                    self.shots_pending.push((caster, target, nano));
                    // The caster plays its casting animation (at itself or at someone), when the nano takes time to cast.
                    // (one's own by its time with the initiative and the aggression setting taken off, `cast_seconds`;
                    // anyone else's, whose skill is not known here, by the nano's time alone)
                    // (a nano flagged 0x80000 has no time at all, anyone's: `timers::instant_cast`)
                    let attack = nano_stat(nano, 294).filter(|_| !crate::timers::instant_cast(&|k| nano_stat(nano, k)));
                    let own_seconds = (caster == self.own).then(|| {
                        let shown = crate::derived::shown(&self.stats, &self.item_mods);
                        attack.map_or(0.0, |t| if t > 0 { cast_seconds(t, nano_stat(nano, 523), shown.get(&149).copied().unwrap_or(0), self.stats.get(&51).copied().unwrap_or(0)) } else { 0.0 })
                    });
                    let takes_time = match own_seconds {
                        Some(seconds) => seconds > 0.0,
                        None => takes_time_to_cast(attack),
                    };
                    // (the cast's effect lasts the cast: the casting state deletes it when the cast ends; one's own by its
                    // time, anyone else's by the nano's own attack time)
                    let lasts = own_seconds.unwrap_or_else(|| attack.filter(|_| takes_time).map_or(0.0, |t| t as f32 / 100.0));
                    self.cast_bursts.push((caster, target, nano, lasts));
                    if takes_time {
                        self.casting.insert(caster, CastAnimation { at_self: caster == target, began: Instant::now(), seconds: lasts });
                        if self.socials.get(&caster).is_some_and(|s| s.0.starts_with("spell-")) {
                            self.socials.remove(&caster);
                        }
                    }
                }
            }
        }
    }
}
