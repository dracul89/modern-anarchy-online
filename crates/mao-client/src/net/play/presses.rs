//! `MAO_AUTOPLAY`: the keys that press themselves.

use super::*;

impl Play {
    /// The presses whose time has come.
    pub(super) fn autoplay(&mut self) {
        while self.autoplay.first().is_some_and(|(t, _)| self.autoplay_clock.elapsed().as_secs_f32() >= *t) {
            let (_, what) = self.autoplay.remove(0);
            eprintln!("autoplay: {what} (target {target:?})", target = self.target);
            match what.as_str() {
                "tab" => self.seen.commands[0] = self.seen.commands[0].wrapping_sub(1),
                "attack" => self.seen.commands[4] = self.seen.commands[4].wrapping_sub(1),
                "use" => self.seen.commands[6] = self.seen.commands[6].wrapping_sub(1),
                "camp" => self.seen.camp = self.seen.camp.wrapping_sub(1),
                // `who`: the characters about, nearest first; `target=<part of a name>`: the nearest of that name
                // becomes the target, as a click on it would make it
                // `npcclose`: tells the target NPC its chat is closed (a client that went with the window open leaves
                // the NPC waiting, and it answers no new opening until then; seen live 2026-11-10)
                // (`answer=<n>`: the open NPC chat's answer of that place, from 0, as a click on it; nothing when no chat is
                // open, so it can be said again and again until the NPC talks)
                w if w.starts_with("answer=") => match (self.chat_npc, w["answer=".len()..].parse::<u32>()) {
                    (Some(npc), Ok(k)) => {
                        eprintln!("autoplay: answer {k} to {npc:x?}");
                        let _ = self.connection.send(&n3::npc_chat_answer(self.own, npc, k));
                    }
                    _ => eprintln!("autoplay: no chat open"),
                },
                // (`talk`: uses the target unless an NPC's chat is open already, so it can be said again and again while
                // the NPC is busy)
                "talk" => {
                    if self.chat_npc.is_none() {
                        self.seen.commands[6] = self.seen.commands[6].wrapping_sub(1);
                    }
                }
                "npcclose" => {
                    if let Some(t) = self.target {
                        let _ = self.connection.send(&n3::npc_chat_close(self.own, (n3::CHARACTER, t)));
                    }
                }
                // `what`: the things about that can be used (terminals, doors and the like), nearest first
                "what" => {
                    let mut about: Vec<(f32, String)> = self.state.table.iter().map(|d| (((d.2[0] - self.position[0]).powi(2) + (d.2[2] - self.position[2]).powi(2)).sqrt(), format!("({:#x}, {:#x}) {:?} at ({:.1}, {:.1}, {:.1})", d.0, d.1, d.4, d.2[0], d.2[1], d.2[2]))).collect();
                    about.sort_by(|a, b| a.0.total_cmp(&b.0));
                    for (far, what) in about.iter().take(30) {
                        eprintln!("autoplay: {far:6.1} m  {what}");
                    }
                    eprintln!("autoplay: {} things", self.state.table.len());
                    // (and the objects the server tells of: chests, items lying about and the like)
                    let mut lying: Vec<(f32, String)> = self.state.objects.iter().map(|(id, p)| (((p[0] - self.position[0]).powi(2) + (p[2] - self.position[2]).powi(2)).sqrt(), format!("({:#x}, {id:#x}) {:?} at ({:.1}, {:.1}, {:.1})", self.state.types.get(id).copied().unwrap_or(0), self.state.names.get(id).map_or("", |n| n.0.as_str()), p[0], p[1], p[2]))).collect();
                    lying.sort_by(|a, b| a.0.total_cmp(&b.0));
                    for (far, what) in lying.iter().take(40) {
                        eprintln!("autoplay: {far:6.1} m  object {what}");
                    }
                }
                "who" => {
                    let mut about: Vec<(f32, u32, String)> = self.state.entities.iter().filter(|(id, _)| **id != self.own).map(|(id, (p, _))| (((p[0] - self.position[0]).powi(2) + (p[2] - self.position[2]).powi(2)).sqrt(), *id, self.state.names.get(id).map_or(String::new(), |n| n.0.clone()))).collect();
                    about.sort_by(|a, b| a.0.total_cmp(&b.0));
                    for (far, id, name) in about.iter().take(80) {
                        let at = self.state.entities.get(id).map_or([0.0; 3], |e| e.0);
                        eprintln!("autoplay: {far:6.1} m  {id:x} ({id})  {name:?}{} at ({:.1}, {:.1}, {:.1})", if self.state.infos.get(id).is_some_and(|i| i.is_player()) { " (player)" } else { "" }, at[0], at[1], at[2]);
                    }
                }
                // (`kill=<part of a name>`: the same, a living one only, then followed and attacked unless it is being
                // fought already)
                w if w.starts_with("target=") || w.starts_with("kill=") => {
                    let kill = w.starts_with("kill=");
                    let name = w[w.find('=').map_or(0, |k| k + 1)..].to_ascii_lowercase();
                    let far = |id: &u32| self.state.entities.get(id).map_or(f32::MAX, |(p, _)| (p[0] - self.position[0]).powi(2) + (p[2] - self.position[2]).powi(2));
                    let alive = |id: &u32| !kill || (!self.state.dead.contains_key(id) && !self.state.corpses.contains_key(id) && self.state.health.get(id).is_none_or(|h| h.0 > 0));
                    match self.state.names.iter().filter(|(id, n)| **id != self.own && n.0.to_ascii_lowercase().contains(&name) && self.state.entities.contains_key(id) && alive(id)).map(|(id, _)| *id).min_by(|a, b| far(a).total_cmp(&far(b))) {
                        Some(id) => {
                            self.target = Some(id);
                            let _ = self.connection.send(&n3::select_target(self.own, id));
                            let _ = self.connection.send(&n3::set_target(self.own, id));
                            eprintln!("autoplay: target {id:x} {:?}, {:.1} m away", self.state.names.get(&id).map(|n| n.0.as_str()), far(&id).sqrt());
                            if kill {
                                self.travel.following = Some(id);
                                if self.state.fighting.get(&self.own) != Some(&id) {
                                    self.seen.commands[4] = self.seen.commands[4].wrapping_sub(1);
                                }
                            }
                        }
                        None => eprintln!("autoplay: nobody named {name:?} about"),
                    }
                }
                "x" => self.seen.commands[5] = self.seen.commands[5].wrapping_sub(1),
                "walk" => self.seen.walk_toggle = self.seen.walk_toggle.wrapping_sub(1),
                "jump" => self.autoplay_jump = true,
                // (`corpse`: the nearest remains within 10 m are used, which opens them; `loot` then takes what is in them)
                "corpse" => {
                    let near = |p: &[f32; 3]| ((p[0] - self.position[0]).powi(2) + (p[2] - self.position[2]).powi(2)).sqrt();
                    match self.state.objects.iter().filter(|(id, p)| self.state.types.get(id) == Some(&OBJECT_TYPE) && near(p) < 10.0).min_by(|a, b| near(a.1).total_cmp(&near(b.1))).map(|(id, p)| (*id, near(p))) {
                        Some((id, far)) => {
                            eprintln!("autoplay: remains {id:#x} {far:.1} m away");
                            self.uses += 1;
                            let _ = self.connection.send(&n3::use_object(self.own, self.uses, (OBJECT_TYPE, id)));
                        }
                        None => eprintln!("autoplay: no remains near"),
                    }
                }
                "loot" => {
                    if let Some(l) = self.state.loots.last() {
                        eprintln!("autoplay: taking {} things", l.entries.len());
                        for e in &l.entries {
                            let _ = self.connection.send(&n3::take_from_container(self.own, l.handle, e.slot));
                        }
                    }
                }
                "follow" => self.travel.following = self.target.filter(|t| self.state.entities.contains_key(t)),
                // `usenear=<name>`: target the nearest table dynel with the name (as a click on it) and use it
                w if w.starts_with("usenear=") => {
                    let name = w["usenear=".len()..].to_ascii_lowercase();
                    let near = |p: &[f32; 3]| ((p[0] - self.position[0]).powi(2) + (p[1] - self.position[1]).powi(2) + (p[2] - self.position[2]).powi(2)).sqrt();
                    match self.state.table.iter().filter(|d| d.4.to_ascii_lowercase().contains(&name)).min_by(|a, b| near(&a.2).total_cmp(&near(&b.2))).map(|d| (d.0, d.1, d.2, d.4.clone())) {
                        Some((kind, id, at, label)) => {
                            eprintln!("autoplay: {label:?} ({kind:#x}, {id:#x}) at {at:?}, {:.2} m from us at {position:?}", near(&at), position = self.position);
                            self.state.types.insert(id, kind);
                            self.state.names.insert(id, (label, false));
                            self.target = Some(id);
                            self.seen.commands[6] = self.seen.commands[6].wrapping_sub(1);
                        }
                        // (else one the server told of: a chest, a thing lying about)
                        None => match self.state.objects.iter().filter(|(id, _)| self.state.names.get(id).is_some_and(|n| n.0.to_ascii_lowercase().contains(&name))).min_by(|a, b| near(a.1).total_cmp(&near(b.1))).map(|(id, at)| (*id, *at)) {
                            Some((id, at)) => {
                                eprintln!("autoplay: object {id:#x} at {at:?}, {:.2} m from us at {position:?}", near(&at), position = self.position);
                                self.target = Some(id);
                                self.seen.commands[6] = self.seen.commands[6].wrapping_sub(1);
                            }
                            None => eprintln!("autoplay: no {name:?} in the table or among the objects"),
                        },
                    }
                }
                _ => {
                    self.travel.following = None;
                    self.travel.goto = None;
                }
            }
        }
    }
}
