//! What stands or lies in the playfield: terminals, shops, objects, hazards, and what leaves it.
//!
//! `World::add` hands every message to `add_things`; each method here takes the one it is for and leaves the rest.

use super::*;

impl World {
    pub(super) fn add_things(&mut self, m: &Message) {
        self.terminal_announced(m);
        self.shop_announced(m);
        self.dynel_left(m);
        self.hazards_and_scripts(m);
        self.open_container_left(m);
        self.object_announced(m);
    }

    /// A terminal announced (`SimpleItemFullUpdate`, identity type `0xc73d`): usable by its id, named by its template
    /// (`StaticInstance`, stat 23).
    fn terminal_announced(&mut self, m: &Message) {
        if m.kind == 0x3b11256f && m.identity.0 == 0xc73d {
            if let Ok(p) = mao_net::schema::Schema::global().parse_n3(m.kind, &m.data) {
                let f = |n: &str| match p.value.get("Position").and_then(|pos| pos.get(n)) {
                    Some(mao_net::schema::Value::Float(x)) => Some(*x as f32),
                    _ => None,
                };
                // (an item the character is given, a mission's: owned by the character and standing nowhere, it waits in the
                // overflow, and the `ContainerAddItem` from `(0x6e, place)` that follows brings it into the inventory. The
                // Arete capture's "Plant a Bug" (2026-10-30, lines 28144-28145): the recording device, template 0x48379, then
                // the move from the overflow's place 0. Until 2026-11-18 such an item was dropped here and never came.)
                let int = |n: &str| p.value.get(n).and_then(mao_net::schema::Value::as_int);
                let owned = int("OwnerType") == Some(i64::from(n3::CHARACTER)) && int("OwnerInstance") == Some(i64::from(self.own));
                if owned && f("X").is_none() {
                    let stat = |key: i64| match p.value.get("Stats") {
                        Some(mao_net::schema::Value::List(stats)) => stats.iter().find(|s| s.get("Item1").and_then(mao_net::schema::Value::as_int) == Some(key)).and_then(|s| s.get("Item2")?.as_int()),
                        _ => None,
                    };
                    if let Some(template) = stat(23).map(|t| t as u32).filter(|&t| t != 0) {
                        let known = self.overflow.iter().chain(self.worn.iter()).any(|e| e.container == m.identity);
                        if !known {
                            let slot = (0..).find(|s| !self.overflow.iter().any(|e| e.slot == *s)).unwrap_or(0);
                            let quality = template_stat(template, 54).unwrap_or(1).max(1) as u32;
                            eprintln!("items: the character is given {:x} (template {template}), into the overflow at {slot}", m.identity.1);
                            self.overflow.push(inventory::Entry { slot, flags: 0, count: 1, container: m.identity, low_id: template, high_id: template, quality, extra: 0 });
                            self.overflow_changed();
                        }
                    }
                }
                if let (Some(x), Some(y), Some(z)) = (f("X"), f("Y"), f("Z")) {
                    let template = match p.value.get("Stats") {
                        Some(mao_net::schema::Value::List(stats)) => stats.iter().find(|s| s.get("Item1").and_then(mao_net::schema::Value::as_int) == Some(23)).and_then(|s| s.get("Item2")?.as_int()),
                        _ => None,
                    };
                    if std::env::var_os("MAO_COMBAT_LOG").is_some() {
                        eprintln!("terminal ({:#x}, {:#x}) at {:?} template {template:?}", m.identity.0, m.identity.1, [x, y, z]);
                    }
                    self.terminals.insert(m.identity.1, [x, y, z]);
                    self.types.insert(m.identity.1, 0xc73d);
                    let flags = match p.value.get("Stats") {
                        Some(mao_net::schema::Value::List(stats)) => stats.iter().find(|s| s.get("Item1").and_then(mao_net::schema::Value::as_int) == Some(0)).and_then(|s| s.get("Item2")?.as_int()),
                        _ => None,
                    };
                    self.item_dynels.insert(m.identity.1, (flags.unwrap_or(0) as u32, template.unwrap_or(0) as u32));
                    if let Some(name) = template.and_then(|t| template_name(t as u32)) {
                        self.names.insert(m.identity.1, (name, false));
                    }
                    // (one that is not the playfield's own, the Shadowlands' portal statues and the like, is drawn by its
                    // template's model, the `Mesh` stat 12, turned by the message's rotation, and can be picked and used)
                    if m.identity.1 >> 24 != 0xc0
                        && let Some(mesh) = template.and_then(|t| template_stat(t as u32, 12)).filter(|&mesh| mesh > 0)
                    {
                        let r = |n: &str| match p.value.get("Rotation").and_then(|q| q.get(n)) {
                            Some(mao_net::schema::Value::Float(v)) => *v as f32,
                            _ => 0.0,
                        };
                        let rotation = [r("X"), r("Y"), r("Z"), r("W")];
                        let rotation = if rotation == [0.0; 4] { [0.0, 0.0, 0.0, 1.0] } else { rotation };
                        self.props.insert(m.identity.1, (mesh as u32, [x, y, z], rotation));
                        self.objects.insert(m.identity.1, [x, y, z]);
                        // (how its model plays: the message's `AnimPlay` and `AnimPos`, else its template's)
                        let stat = |key: i64| match p.value.get("Stats") {
                            Some(mao_net::schema::Value::List(stats)) => stats.iter().find(|s| s.get("Item1").and_then(mao_net::schema::Value::as_int) == Some(key)).and_then(|s| s.get("Item2")?.as_int()),
                            _ => None,
                        };
                        let of = |key: u32| stat(key as i64).or_else(|| template.and_then(|t| template_stat(t as u32, key))).unwrap_or(0) as u32;
                        self.prop_anim.insert(m.identity.1, (of(501), of(500), Instant::now()));
                    }
                }
            }
        }
    }

    /// A shop announced (`VendingMachineFullUpdate`, `7f544905`): a machine, or the stock an NPC keeps.
    fn shop_announced(&mut self, m: &Message) {
        if m.kind == 0x7f544905 && m.identity.0 == 0xc75b {
            if let Ok(p) = mao_net::schema::Schema::global().parse_n3(m.kind, &m.data) {
                if let Some(pos) = p.value.get("Position") {
                    let f = |n: &str| match pos.get(n) {
                        Some(mao_net::schema::Value::Float(x)) => *x as f32,
                        _ => 0.0,
                    };
                    // (a shop an NPC keeps is announced as that NPC's, with the NPC's identity and no place: nothing of it
                    // stands in the world, the NPC is used instead. It was set down at the playfield's corner, (0, 0, 0),
                    // as a thing to be targeted.)
                    let placed = [f("X"), f("Y"), f("Z")] != [0.0; 3];
                    if placed {
                        self.vendors.insert(m.identity.1, [f("X"), f("Y"), f("Z")]);
                    }
                    // The machine's model is the `Mesh` stat (12); the booth faces the way its rotation says.
                    let mesh = match p.value.get("Stats") {
                        Some(mao_net::schema::Value::List(stats)) => stats.iter().find(|s| s.get("Item1").and_then(mao_net::schema::Value::as_int) == Some(12)).and_then(|s| s.get("Item2")?.as_int()),
                        _ => None,
                    };
                    let at = [f("X"), f("Y"), f("Z")];
                    let near = |p: &(u32, [f32; 3], [f32; 4])| (p.1[0] - at[0]).powi(2) + (p.1[1] - at[1]).powi(2) + (p.1[2] - at[2]).powi(2) <= 2.0;
                    let r = |n: &str| match p.value.get("Rotation").and_then(|q| q.get(n)) {
                        Some(mao_net::schema::Value::Float(x)) => *x as f32,
                        _ => 0.0,
                    };
                    if !placed {
                    } else if let Some(mesh) = mesh.filter(|&m| m > 0) {
                        // (an announced model takes the place of the playfield's own copy (its dynel table's); the
                        // usual announcement has none, only the template (`StaticInstance`), and the table's stays)
                        self.props.retain(|k, p| *k < 0xfe00_0000 || !near(p));
                        self.props.insert(m.identity.1, (mesh as u32, at, [r("X"), r("Y"), r("Z"), r("W")]));
                    } else if !self.props.iter().any(|(k, p)| *k >= 0xfe00_0000 && near(p)) {
                        // (a machine the server alone puts there, with no copy in the playfield's table: Arete
                        // Landing's Junk Shop. Its model is its template's `Mesh` stat, as any stat an object has
                        // not got itself is its template's; it was not drawn at all, though it could be clicked)
                        let template = match p.value.get("Stats") {
                            Some(mao_net::schema::Value::List(stats)) => stats.iter().find(|s| s.get("Item1").and_then(mao_net::schema::Value::as_int) == Some(23)).and_then(|s| s.get("Item2")?.as_int()),
                            _ => None,
                        };
                        if let Some(mesh) = template.and_then(|t| template_stat(t as u32, 12)).filter(|&m| m > 0) {
                            self.props.insert(m.identity.1, (mesh as u32, at, [r("X"), r("Y"), r("Z"), r("W")]));
                        }
                    }
                    if let Some(mao_net::schema::Value::List(stats)) = p.value.get("Stats") {
                        if let Some(t) = stats.iter().find(|s| s.get("Item1").and_then(mao_net::schema::Value::as_int) == Some(23)).and_then(|s| s.get("Item2")?.as_int()) {
                            self.vendor_templates.insert(m.identity.1, t as u32);
                        }
                    }
                    // Shops can be targeted (Ctrl+Tab) and used (E) like the other objects.
                    if placed {
                        self.objects.insert(m.identity.1, [f("X"), f("Y"), f("Z")]);
                    }
                    // (its name: SimpleItem_t's FUN_100809a0 takes the `NameTemplate` stat's (446) item template's name, the
                    // `StaticInstance` being the machine all the shops share, "Specialist Commerce")
                    let stat = |key: i64| match p.value.get("Stats") {
                        Some(mao_net::schema::Value::List(stats)) => stats.iter().find(|s| s.get("Item1").and_then(mao_net::schema::Value::as_int) == Some(key)).and_then(|s| s.get("Item2")?.as_int()),
                        _ => None,
                    };
                    let name_template = stat(446).filter(|&t| t > 0 && t != 1_234_567_890).map(|t| t as u32);
                    // (a machine with no name template is named as its own template is: the Junk Shop)
                    let name = name_template.and_then(template_name).or_else(|| stat(23).filter(|&t| t > 0).and_then(|t| template_name(t as u32)));
                    // (its skin: FUN_1008746a gives the visual `OverrideTexture` (336) after the mesh, `SetOverrideTexture`;
                    // the stat as the dynel has it, else its name template's: the ICC shops' sign is in that texture)
                    let skin = stat(336).filter(|&t| t > 0).map(|t| t as u32).or_else(|| name_template.and_then(|t| template_stat(t, 336)).filter(|&t| t > 0).map(|t| t as u32));
                    match skin {
                        Some(t) => {
                            self.prop_textures.insert(m.identity.1, t);
                        }
                        None => {
                            self.prop_textures.remove(&m.identity.1);
                        }
                    }
                    match name {
                        Some(name) => {
                            self.vendor_names.insert(m.identity.1, name.clone());
                            self.names.insert(m.identity.1, (name, false));
                        }
                        None => {
                            // (FUN_100809a0's last word for an item with no name of its own and none from its name
                            // template: Gamecode's "NameMissing")
                            self.names.entry(m.identity.1).or_insert_with(|| ("Name missing".to_string(), false));
                        }
                    }
                }
            }
        }
    }

    /// A `Despawn`: a dynel leaves. The captures' order at a death: the death's action, the corpse's announcement
    /// 0.1 to 0.9 s on (it names the one that died), and the dead character's despawn some ten seconds after the
    /// death. A body whose corpse lies there stays as that corpse's body until the corpse goes; one with no corpse (a
    /// sixth of the captures' deaths have none) leaves the world with its despawn, as anyone else does. (Until
    /// 2026-11-17 every dead body stayed, and one with no corpse lay there for good under its own name.)
    fn dynel_left(&mut self, m: &Message) {
        if m.kind == 0x36510078 && m.identity.1 != self.own {
            let id = m.identity.1;
            if m.identity.0 != OBJECT_TYPE && m.identity.0 != 0xc73d {
                self.died_as.remove(&id);
            }
            if m.identity.0 == OBJECT_TYPE {
                self.objects.remove(&id);
                self.remains.remove(&id);
                let own = self.own;
                let bodies: Vec<u32> = self.corpses.iter().filter(|(b, c)| **c == id && **b != own).map(|(b, _)| *b).collect();
                for body in bodies {
                    self.corpses.remove(&body);
                    self.bodies.remove(&body);
                    self.dead.remove(&body);
                    self.entities.remove(&body);
                }
            } else if m.identity.0 == 0xc73d {
                // (a thing the server told of goes: a gas fire put out, a box taken away after its opening; the playfield's
                // own things are kept under keys of their own and stay)
                self.props.remove(&id);
                self.prop_anim.remove(&id);
                self.prop_textures.remove(&id);
                self.objects.remove(&id);
                self.terminals.remove(&id);
                self.item_dynels.remove(&id);
            } else if !(self.dead.contains_key(&id) && self.corpses.get(&id).is_some_and(|c| self.objects.contains_key(c))) {
                self.dead.remove(&id);
                self.bodies.remove(&id);
                self.corpses.remove(&id);
                self.grounded.remove(&id);
                self.spell_effects.remove(&id);
                self.spell_colours.retain(|k, _| k.0 != id);
                self.spell_queue.forget((crate::requirements::CHARACTER, id));
                self.state_flags.remove(&id);
                self.flag_events.retain(|e| e.0 != id);
                self.control.remove(&id);
                self.others_stats.remove(&id);
                self.in_play.remove(&id);
                self.flying.remove(&id);
                self.crafts.remove(&id);
                self.mechs.remove(&id);
                self.others_nanos.remove(&id);
                self.scale_mods.remove(&id);
                self.entities.remove(&id);
                self.paths.remove(&id);
                self.fighting.remove(&id);
            }
        }
    }

    /// The hazards (`hazards`): their full updates, a controller's state, and what befalls a mine or trap.
    fn hazards_and_scripts(&mut self, m: &Message) {
        match m.kind {
            crate::hazards::MINE_FULL_UPDATE | crate::hazards::TRAP_FULL_UPDATE | crate::hazards::CONTROLLER_FULL_UPDATE => {
                self.hazards.full_update(m.kind, m.identity.1, &m.data);
            }
            crate::hazards::CONTROLLER_STATE => self.hazards.state(m.identity.1, &m.data),
            // (a script event: FUN_10130a1b, run as it comes)
            crate::sounds::SCRIPT_IIR => {
                if let Some(iir) = crate::sounds::ScriptIir::parse(&m.data) {
                    self.script_events.push(iir);
                }
            }
            // (a spell list run on the character: FUN_100aabcb reads it, FUN_100aae0e → FUN_100026d0 runs its spells)
            crate::spelllist::SPELL_LIST => {
                if let Some(list) = crate::spelllist::SpellList::parse(&m.data) {
                    let now = self.spell_now();
                    let mut queue = std::mem::take(&mut self.spell_queue);
                    let mut out = crate::spelllist::run(&list, m.identity, &*self, &mut queue, now);
                    // (the queue's turn in the same moment, as the character's frame follows the message in the original's: a
                    // queued run's first hit can come at once)
                    out.extend(queue.tick(&*self, now));
                    self.spell_queue = queue;
                    self.spell_outcomes(out);
                }
            }
            crate::hazards::ACTION => {
                let out = self.hazards.action(m.identity.1, &m.data, self.own);
                self.hazard_sounds.extend(out.sounds);
                self.placed_effects.extend(out.effects.into_iter().map(|(effect, at)| (effect, at, None)));
                if let Some(name) = out.line {
                    // (FUN_10059047: the feedback told as it is)
                    self.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, crate::feedback::plain(name)));
                }
            }
            _ => {}
        }
    }

    /// A container lying open leaves: its window goes.
    fn open_container_left(&mut self, m: &Message) {
        if m.kind == 0x36510078 && self.loots.iter().any(|l| l.identity == m.identity) {
            self.loots.retain(|l| l.identity != m.identity);
            self.loot_changed = true;
        }
    }

    /// An object announced: a corpse, a chest, a dropped thing.
    fn object_announced(&mut self, m: &Message) {
        if m.kind == OBJECT_ANNOUNCE && m.identity.0 == OBJECT_TYPE && m.data.len() >= 29 {
            // The position follows 17 bytes of header (the capture's objects stand where a
            // terminal or door of that playfield does).
            let f = |at: usize| f32::from_be_bytes(m.data[at..at + 4].try_into().unwrap());
            let at = [f(17), f(21), f(25)];
            self.objects.insert(m.identity.1, at);
            // (a corpse names the one that died, `corpse_of`: that body is its own, wherever this client had walked it.
            // Until 2026-11-17 only the nearest dead body within 4 m was taken, and a creature that died on its way to
            // the player, metres behind the server's place, never became its remains. The nearness stays for a corpse
            // that names nobody.)
            let named = mao_net::n3::corpse_of(&m.data);
            let body = named.filter(|id| *id != self.own && self.entities.contains_key(id) && !self.corpses.contains_key(id)).or_else(|| self.bodies.iter().filter(|(id, _)| !self.corpses.contains_key(id)).map(|(id, b)| (*id, b.0)).map(|(id, p)| (id, ((p[0] - at[0]).powi(2) + (p[2] - at[2]).powi(2)).sqrt())).filter(|(_, d)| *d < 4.0).min_by(|a, b| a.1.total_cmp(&b.1)).map(|b| b.0));
            if std::env::var_os("MAO_COMBAT_LOG").is_some() {
                eprintln!("combat: object {:#x} at {at:?}; names {named:x?}; bodies {:?} -> {body:?}; named {:?}", m.identity.1, self.bodies.iter().map(|(id, b)| (*id, b.0)).collect::<Vec<_>>(), corpse_name(&m.data));
            }
            match body {
                Some(body) => {
                    // (the server names the corpse, "Remains of <name>"; the body lying there is shown by that name too)
                    self.corpses.insert(body, m.identity.1);
                    // (and it lies where the server puts the corpse, which is what the original draws: the body was left
                    // where this client had last walked it, up to some metres off and at times inside a wall or under a
                    // floor, where the remains could not be seen or clicked. The user, 2026-11-11.)
                    self.paths.remove(&body);
                    if let Some(e) = self.entities.get_mut(&body) {
                        e.0 = at;
                    }
                    if let Some(b) = self.bodies.get_mut(&body) {
                        b.0 = at;
                    }
                    let name = corpse_name(&m.data).unwrap_or_else(|| format!("Remains of {}", self.names.get(&body).map(|n| n.0.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| "the dead".into())));
                    self.names.insert(m.identity.1, (name.clone(), false));
                    if let Some(was) = self.names.insert(body, (name, false)) {
                        self.died_as.entry(body).or_insert(was);
                    }
                }
                // (a corpse of one this client never had, lying there before it came: by the corpse's own name, and
                // drawn by its own mesh, as the original draws a corpse whose character is not there. The name is read
                // whether or not the corpse names its dead, as `CorpseFullUpdateIIR_t`'s reader always reads it; the
                // id stands in only for a message too short to hold one.)
                None => {
                    let name = corpse_name(&m.data).unwrap_or_else(|| format!("Object {:x}", m.identity.1 & 0xffff));
                    self.names.entry(m.identity.1).or_insert_with(|| (name, false));
                    if let Some(look) = named.and_then(|_| mao_net::n3::corpse_look(&m.data)) {
                        self.remains.insert(m.identity.1, (at, look));
                    }
                }
            }
        }
    }
}
