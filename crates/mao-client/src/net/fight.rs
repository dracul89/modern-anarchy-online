//! The fight: attacks, misses, damage, shields, reloads, special attacks and coming back to life.
//!
//! `World::add` hands every message to `add_fight`; each method here takes the one it is for and leaves the rest.

use super::*;

impl World {
    pub(super) fn add_fight(&mut self, m: &Message) {
        self.attack_missed(m);
        self.attack_started(m);
        self.attack_stopped(m);
        self.attack_told(m);
        self.special_attack_told(m);
        self.special_attack_killed(m);
        self.special_attack_coming(m);
        self.special_attacks_logged(m);
        self.special_attacks_listed(m);
        self.weapon_reloaded(m);
        self.damage_absorbed(m);
        self.shield_struck(m);
        self.shield_killed(m);
        self.health_damage(m);
        self.health_damage_killed(m);
        self.came_back_to_life(m);
    }

    /// A missed attack at or by the character.
    fn attack_missed(&mut self, m: &Message) {
        if m.kind == 0x5c654b28 {
            if let Ok(p) = mao_net::schema::Schema::global().parse_n3(m.kind, &m.data) {
                let id = |name: &str| p.value.get(name).and_then(|v| v.get("Instance")).and_then(mao_net::schema::Value::as_int).unwrap_or(0) as u32;
                let (attacker, defender) = (id("Attacker"), id("Defender"));
                // (a miss swings the weapon too: FUN_100a1077 → FUN_1006b399 → FUN_1006ae3c with the place in `Unknown2`)
                let slot = p.value.get("Unknown2").and_then(mao_net::schema::Value::as_int).unwrap_or(0) as u32;
                let n = self.swing_rand.next() as u32;
                self.swings.insert(attacker, (slot, Instant::now(), n, 0xb));
                // (FUN_1006b399 → FUN_1006ae3c: no damage, no hit)
                self.attacks.insert((attacker, slot), (defender, 0, 0));
                // (the line: FUN_1006b399's feedback 0x3b, with the skill its stat names, `Unknown3`)
                let skill = p.value.get("Unknown3").and_then(mao_net::schema::Value::as_int).filter(|&s| s != 0).map(|s| crate::skills::stat_name(s as u32).to_string());
                self.metered(attacker, defender, 0, false, crate::damage::Hit::Miss, skill.as_deref().unwrap_or("Weapon"));
                if let Some(line) = crate::feedback::miss(self.who(defender), self.who(attacker), skill.as_deref()) {
                    self.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::Combat, line));
                }
            }
        }
    }

    /// A character starts fighting (`Attack`, from it: its target) and stops (`StopFight`, from it).
    fn attack_started(&mut self, m: &Message) {
        if m.kind == 0x28494070 {
            if let Ok(p) = mao_net::schema::Schema::global().parse_n3(m.kind, &m.data) {
                let target = p.value.get("Target").and_then(|t| t.get("Instance")).and_then(mao_net::schema::Value::as_int).unwrap_or(0) as u32;
                self.fighting.insert(m.identity.1, target);
                // (the client's own fight starting: its weapons' attack timers, FUN_1006a1b1)
                if m.identity.1 == self.own {
                    self.start_attack_timers();
                    // (and at a character it ends one's grace period, FUN_1006a1b1 → FUN_1003e57f(0))
                    if self.infos.contains_key(&target) {
                        let line = self.periods.end_grace();
                        self.feedback_lines(line);
                    }
                }
            }
        }
    }

    /// A character stops fighting (`StopFight`, from it).
    fn attack_stopped(&mut self, m: &Message) {
        if m.kind == 0x4a41203e {
            self.fighting.remove(&m.identity.1);
            // (one's own: FUN_1007a2be → FUN_100690c8 signals the end of every attack bar, (1, -1), and stops the attack part,
            // +0x44 = 1; the entries stay)
            if m.identity.1 == self.own {
                self.timers.events.push(crate::timers::Event::Stop(crate::timers::ATTACK, None));
                self.timers.attacks_stopped = true;
            }
        }
    }

    /// An attack (`AttackInfo`, from the attacker): it swings the weapon in the place the message names (FUN_1009f257 →
    /// FUN_1006ae3c → FUN_1006a782, which `Characters::ensure_swing` follows).
    fn attack_told(&mut self, m: &Message) {
        if m.kind == 0x46002f16 {
            if let Ok(p) = mao_net::schema::Schema::global().parse_n3(m.kind, &m.data) {
                let slot = p.value.get("WeaponSlot").and_then(mao_net::schema::Value::as_int).unwrap_or(0) as u32;
                let n = self.swing_rand.next() as u32;
                self.swings.insert(m.identity.1, (slot, Instant::now(), n, 0xb));
                self.swing_codes.insert(m.identity.1, p.value.get("WeaponInstance").and_then(mao_net::schema::Value::as_int).unwrap_or(0) as u32);
                // (the line: FUN_1009b6b7's feedback, the damage type the attacking weapon's, FUN_1009b525)
                let int = |name: &str| p.value.get(name).and_then(mao_net::schema::Value::as_int).unwrap_or(0);
                let target = p.value.get("Target").and_then(|t| t.get("Instance")).and_then(mao_net::schema::Value::as_int).unwrap_or(0) as u32;
                // (FUN_1006ae3c: the place's weapon given the damage and hit type, and its Energy the rounds left)
                self.attacks.insert((m.identity.1, slot), (target, int("HitType") as i32, int("Amount")));
                // (FUN_1006ae3c → FUN_1009b8ba: the weapon's attack entry is no longer held, so its recharge runs)
                if m.identity.1 == self.own {
                    if let Some(e) = self.timers.find(crate::timers::ATTACK, slot).and_then(|p| self.timers.entries[p].as_mut()) {
                        e.flags &= !crate::timers::HELD;
                    }
                }
                if let Some(e) = self.weapon_energy.get_mut(&(m.identity.1, slot as u8)) {
                    *e = rounds_after(*e, int("AmmoCount"));
                }
                // (the victim's health held goes down by the hit, as the original's FUN_1009b6b7 sets it: the `Stat` that
                // follows with the new health then tells nothing more; the server sends both, seen live in a duel)
                self.hit_taken(target, int("Amount"));
                let kind = crate::feedback::weapon_damage_type(self.weapons.get(&(m.identity.1, slot as u8)).and_then(|&t| template_stat(t, 436)));
                if int("Amount") != 0 {
                    self.metered(m.identity.1, target, int("Amount"), false, crate::damage::Hit::of_type(int("HitType")), "Weapon");
                }
                if let Some(line) = crate::feedback::attack(self.who(target), self.who(m.identity.1), int("Amount"), kind, int("HitType")) {
                    // (one's pet the one hit or the attacker, neither being oneself: the pets' group, FUN_1009b6b7's 0x21)
                    let pet = target != self.own && m.identity.1 != self.own && (self.is_own_pet(target) || self.is_own_pet(m.identity.1));
                    if pet {
                        crate::feedback::of_pet();
                    }
                    self.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::Combat, line));
                    let event = crate::feedback::attack_event(self.who(target), self.who(m.identity.1), pet);
                    self.combat_text(target, event, int("Amount"));
                }
                // (the hit that kills names what the target died of, the word after the target, `Unk1`: FUN_1009f257 and
                // FUN_1009b6b7 hand it to FUN_1005b3d8, which tells the client's own character the game's line for it
                // and sets its health to nothing)
                if int("Unk1") != 0 && target == self.own {
                    self.own_died_of(int("Unk1"));
                }
            }
        }
    }

    /// A special attack (`SpecialAttackInfo`, from the attacker: FUN_100a1f10 → FUN_1006af0e → FUN_1006a782 with the special
    /// flag): the weapon in `EquipSlot` swings the special's class; only the client's own character has a queued special
    /// (FUN_10068aa3 reads +0x9c), the others swing the plain attack. The specials that take their own item (Brawl,
    /// Dimach) swing that item's animation (`World::swing_item`; until 2026-12-22 they swung the weapon's plain attack).
    /// FUN_1003c7a6 names the queued special over the one who makes it (`specials::Special::name`), and the special's
    /// own look is this client's (`specials`): a gun's rounds are marked at their notes, a melee special's blow is
    /// kept for its note, and Dimach's light starts with its swing.
    fn special_attack_told(&mut self, m: &Message) {
        if m.kind == 0x754f1115 {
            if let Ok(p) = mao_net::schema::Schema::global().parse_n3(m.kind, &m.data) {
                let slot = p.value.get("EquipSlot").and_then(mao_net::schema::Value::as_int).unwrap_or(0) as u32;
                let stat = p.value.get("Stat").and_then(mao_net::schema::Value::as_int).unwrap_or(0) as u32;
                // (the queued special's class: one's own queues its own, the others' come from the server's `CharSecSpecAttack`)
                let queued = self.queued_specials.remove(&m.identity.1).or((m.identity.1 == self.own).then_some(stat));
                let class = queued.and_then(mao_formats::item::special_class).map_or(0xb, |c| c.0);
                let special = queued.and_then(crate::specials::Special::of_stat);
                let n = self.swing_rand.next() as u32;
                self.swings.insert(m.identity.1, (slot, Instant::now(), n, class));
                if let Some(name) = special.and_then(crate::specials::Special::name) {
                    self.combat_texts.push((m.identity.1, name.to_string(), crate::specials::NAME_COLOUR));
                }
                // (the line, FUN_1006af0e: a weapon hit's with the special's skill named for the damage type; the rounds
                // left go to the weapon, FUN_10068869, and the hit is remembered as a weapon's is, for the `Stat` after it)
                let amount = p.value.get("Amount").and_then(mao_net::schema::Value::as_int).unwrap_or(0);
                let target = p.value.get("Target").and_then(|t| t.get("Instance")).and_then(mao_net::schema::Value::as_int).unwrap_or(0) as u32;
                if let (Some(e), Some(left)) = (self.weapon_energy.get_mut(&(m.identity.1, slot as u8)), p.value.get("AmmoCount").and_then(mao_net::schema::Value::as_int)) {
                    *e = rounds_after(*e, left);
                }
                // (what the swing's notes show: whom it was at and whether it did damage, as a weapon's attack leaves it;
                // a melee special's blow waits for its note, and Dimach's light gathers from now)
                self.attacks.insert((m.identity.1, slot), (target, if amount != 0 { 3 } else { 0 }, amount));
                if let Some(s) = special.filter(|s| s.melee()) {
                    self.special_blows.insert(m.identity.1, (s, slot, target, amount, Instant::now(), 0));
                    if s == crate::specials::Special::Dimach {
                        self.special_charged.push((m.identity.1, n));
                    }
                }
                self.hit_taken(target, amount);
                if amount != 0 {
                    self.metered(m.identity.1, target, amount, false, crate::damage::Hit::Normal, &crate::gui::criteria::stat_name(stat));
                }
                if let Some(line) = crate::feedback::special(self.who(target), self.who(m.identity.1), amount, &crate::gui::criteria::stat_name(stat)) {
                    // (FUN_1006af0e's 0x33 for others' where one's pet is in it)
                    let pet = target != self.own && m.identity.1 != self.own && (self.is_own_pet(target) || self.is_own_pet(m.identity.1));
                    if pet {
                        crate::feedback::of_pet();
                    }
                    self.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::Combat, line));
                    let event = crate::feedback::special_event(self.who(target), self.who(m.identity.1), pet);
                    self.combat_text(target, event, amount);
                }
            }
        }
    }

    /// The special attack that killed tells the reason.
    ///
    /// (the special attack that killed: its last word is the reason, for its target: FUN_1006af0e)
    fn special_attack_killed(&mut self, m: &Message) {
        if m.kind == 0x754f1115 && m.data.len() >= 29 {
            let word = |at: usize| u32::from_be_bytes(m.data[at..at + 4].try_into().unwrap());
            self.died_of(word(17), word(25) as i64);
        }
    }

    /// `CharSecSpecAttack` (`51492120`) from the server, always just before the attacker's `SpecialAttackInfo`: a byte, the
    /// target, the special's stat (0x94, 0x96). `CharSecSpecAttackIIR_t` (read FUN_10072cbc, apply FUN_10072d11) hands it to
    /// the character's attack part (+0x1d4), FUN_10068cd9: with nothing queued (+0x9c) and the special not in the list at
    /// +0x1bc it is queued (FUN_1006bacb on the queue at +0x8c), so the attack that follows swings the special's own class.
    fn special_attack_coming(&mut self, m: &Message) {
        if m.kind == 0x51492120 && m.data.len() >= 13 {
            let stat = u32::from_be_bytes(m.data[9..13].try_into().unwrap());
            self.queued_specials.entry(m.identity.1).or_insert(stat);
        }
    }

    /// `MAO_COMBAT_LOG`: the special attacks' list as it comes.
    fn special_attacks_logged(&mut self, m: &Message) {
        if m.kind == SPECIAL_ATTACK_WEAPON && m.identity.1 == self.own && std::env::var_os("MAO_COMBAT_LOG").is_some() {
            eprintln!("combat: the server's special attacks: {}", m.data.iter().map(|b| format!("{b:02x}")).collect::<String>());
        }
    }

    /// `SpecialAttackWeapon`: the special attacks of a character, each an item, a stat and a four-letter code (the
    /// plain attack 100 "MAAT", Dimach 144 "DIIT", Brawl 142 "BRAW" in the captures). One's own make the Action
    /// window's special attacks (Gamecode FUN_1006b14c), which adds each stat that is not there yet and takes none
    /// away. What a wielded weapon adds is the client's own doing in the original too: `special_numbers`.
    fn special_attacks_listed(&mut self, m: &Message) {
        if m.kind == SPECIAL_ATTACK_WEAPON && m.identity.1 == self.own {
            if let Ok(p) = mao_net::schema::Schema::global().parse_n3(m.kind, &m.data) {
                let stats: Vec<u32> = match p.value.get("Specials") {
                    Some(mao_net::schema::Value::List(list)) => list.iter().filter_map(|s| s.get("Unknown3").and_then(mao_net::schema::Value::as_int)).map(|s| s as u32).collect(),
                    _ => Vec::new(),
                };
                if let Some(mao_net::schema::Value::List(list)) = p.value.get("Specials") {
                    for s in list {
                        if let (Some(item), Some(stat)) = (s.get("Unknown1").and_then(mao_net::schema::Value::as_int), s.get("Unknown3").and_then(mao_net::schema::Value::as_int)) {
                            self.special_items.entry(stat as u32).or_insert(item as u32);
                        }
                    }
                }
                let mut held = self.specials.clone().unwrap_or_default();
                held.extend(stats.iter().copied().filter(|s| !self.specials.as_ref().is_some_and(|h| h.contains(s))));
                if self.specials.as_ref() != Some(&held) {
                    self.specials = Some(held);
                    self.specials_changed = true;
                }
            }
        }
    }

    /// A reload of the client's weapon (`Reload`, FUN_10076cc9 → FUN_100697bd): "Reloading..." now and "Reloading completed"
    /// once the weapon's reload time, its stat 210, is over (FUN_10068fd2 → FUN_1006884a; the stat in hundredths of a
    /// second, as the attack time 294 is). (A `StopFight` tells nothing: FUN_1007a2be only holsters.)
    fn weapon_reloaded(&mut self, m: &Message) {
        if m.kind == 0x26515e61 && m.identity.1 == self.own {
            if let Ok(p) = mao_net::schema::Schema::global().parse_n3(m.kind, &m.data) {
                let weapon = p.value.get("WeaponIdentity").and_then(|w| w.get("Instance")).and_then(mao_net::schema::Value::as_int).unwrap_or(0) as u32;
                self.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, crate::feedback::plain("Feedback_Reloading")));
                let delay = self.weapon_templates.get(&weapon).and_then(|&t| template_stat(t, 210)).unwrap_or(0).max(0) as u64;
                self.reload_done = Some(Instant::now() + Duration::from_millis(delay * 10));
                // (FUN_10068fd2: a kind-5 entry over the stat, no second phase, flags 0x1a, made the running one)
                let place = match self.timers.find(crate::timers::RELOAD, weapon) {
                    Some(p) => {
                        self.timers.restart(p, delay as i32, 0);
                        self.timers.find(crate::timers::RELOAD, weapon).unwrap()
                    }
                    None => self.timers.add(delay as i32, 0, crate::timers::RELOAD, weapon),
                };
                self.timers.entries[place].as_mut().unwrap().flags |= 0x1a;
                self.timers.run(place);
            }
        }
    }

    /// Damage a character's armour absorbed (`Absorb`, FUN_1009ef78: from the one absorbing).
    fn damage_absorbed(&mut self, m: &Message) {
        if m.kind == 0x264e5f61 {
            if let Ok(p) = mao_net::schema::Schema::global().parse_n3(m.kind, &m.data) {
                let amount = p.value.get("Amount").and_then(mao_net::schema::Value::as_int).unwrap_or(0);
                let stat = p.value.get("DmgType").and_then(mao_net::schema::Value::as_int).unwrap_or(0) as u32;
                if let Some(line) = crate::feedback::absorb(self.who(m.identity.1), amount, stat) {
                    self.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::Combat, line));
                    self.combat_text(m.identity.1, if m.identity.1 == self.own { 0x34 } else { 0x35 }, amount);
                }
            }
        }
    }

    /// A damage shield (`ShieldAttack`, FUN_100a134d) or reflect shield (`ReflectAttack`, FUN_100a11c2) struck: the one hurt
    /// is the message's identity (its health goes down by the amount), the shield's owner `Target`.
    fn shield_struck(&mut self, m: &Message) {
        if m.kind == 0x25192476 || m.kind == 0x1c3a4f77 {
            if let Ok(p) = mao_net::schema::Schema::global().parse_n3(m.kind, &m.data) {
                let amount = p.value.get("Amount").and_then(mao_net::schema::Value::as_int).unwrap_or(0);
                let owner = p.value.get("Target").and_then(|t| t.get("Instance")).and_then(mao_net::schema::Value::as_int).unwrap_or(0) as u32;
                let victim = m.identity.1;
                if let Some(hp) = self.last_hp.get_mut(&victim) {
                    *hp -= amount;
                    if let Some(entry) = self.health.get_mut(&victim) {
                        entry.0 = *hp;
                    }
                }
                if victim == self.own {
                    if let Some(hp) = self.stats.get_mut(&27) {
                        *hp -= amount;
                    }
                }
                if amount != 0 {
                    self.metered(owner, victim, amount, false, crate::damage::Hit::Normal, if m.kind == 0x1c3a4f77 { "Reflect shield" } else { "Damage shield" });
                }
                if let Some(line) = crate::feedback::shield(self.who(victim), self.who(owner), amount, m.kind == 0x1c3a4f77) {
                    self.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::Combat, line));
                    let event = crate::feedback::shield_event(self.who(victim), m.kind == 0x1c3a4f77);
                    self.combat_text(victim, event, amount);
                }
            }
        }
    }

    /// The shield's hit or the reflected one that killed tells the reason.
    ///
    /// (the shield's or the reflected hit that killed: the last word, which the schema calls a stat, is the reason,
    /// for the message's character: FUN_100a134d, FUN_100a11c2)
    fn shield_killed(&mut self, m: &Message) {
        if (m.kind == 0x25192476 || m.kind == 0x1c3a4f77) && m.data.len() >= 17 {
            self.died_of(m.identity.1, u32::from_be_bytes(m.data[13..17].try_into().unwrap()) as i64);
        }
    }

    /// Health lost (`HealthDamage`, `3710256c`).
    fn health_damage(&mut self, m: &Message) {
        if m.kind == 0x3710256c {
            if let Ok(p) = mao_net::schema::Schema::global().parse_n3(m.kind, &m.data) {
                let amount = p.value.get("Amount").and_then(mao_net::schema::Value::as_int).unwrap_or(0);
                let stat = p.value.get("Stat").and_then(mao_net::schema::Value::as_int).unwrap_or(0) as u32;
                // (FUN_100a0611: the one hurt is the message's own identity, its health `TargetHp`; `Target` is the source and the
                // last field, `Unk2`, an item template the hit came from)
                let target = m.identity.1;
                let source = p.value.get("Target").and_then(|t| t.get("Instance")).and_then(mao_net::schema::Value::as_int).unwrap_or(0) as u32;
                let nano = p.value.get("Unk2").and_then(mao_net::schema::Value::as_int).filter(|&n| n != 0).map(|n| template_name(n as u32).unwrap_or_else(|| format!("item #{n}")));
                if let Some(hp) = p.value.get("TargetHp").and_then(mao_net::schema::Value::as_int) {
                    self.last_hp.insert(target, hp);
                    // (the original sets the stat itself, so a later `Stat` message with the same health tells no change)
                    if target == self.own {
                        self.stats.insert(27, hp);
                    }
                    // (the maximum stays; the health follows the fight)
                    if let Some(entry) = self.health.get_mut(&target) {
                        entry.0 = hp;
                    }
                }
                // (the damage meter: a loss is the source's damage, by the nano program when one is named; a gain its
                // healing; a fall, stat 0x1da, is nobody's)
                if amount < 0 && stat != 0x1da {
                    self.metered(source, target, amount, false, crate::damage::Hit::Normal, nano.as_deref().unwrap_or("Nano program or other"));
                } else if amount > 0 {
                    self.metered(if source == 0 { target } else { source }, target, amount, true, crate::damage::Hit::Normal, nano.as_deref().unwrap_or("Healing"));
                }
                // (damage to one's pet is FUN_100a0611's 0x1c, before its 0x40 for damage by oneself: told as another's,
                // with one's own name as the source)
                let pet = amount < 0 && target != self.own && self.is_own_pet(target);
                let own_name = self.names.get(&self.own).map(|n| n.0.clone());
                let source_who = match &own_name {
                    Some(name) if pet && source == self.own => crate::feedback::Who::Named(name, true),
                    _ => self.who(source),
                };
                if let Some(line) = crate::feedback::health(self.who(target), source_who, amount, stat, nano.as_deref()) {
                    if pet {
                        crate::feedback::of_pet();
                    }
                    let event = crate::feedback::health_event(self.who(target), source_who, amount, pet);
                    self.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::Combat, line));
                    self.combat_text(target, event, amount);
                }
            }
        }
    }

    /// The health damage that killed tells the reason.
    ///
    /// (the health damage that killed: its fourth word is the reason, for the message's character: FUN_100a0611)
    fn health_damage_killed(&mut self, m: &Message) {
        if m.kind == 0x3710256c && m.data.len() >= 17 {
            self.died_of(m.identity.1, u32::from_be_bytes(m.data[13..17].try_into().unwrap()) as i64);
        }
    }

    /// `ResurrectIIR_t` (`445f2a0b`, the name's `MapToKey`; reader FUN_10076eb3: health and nano; apply FUN_10076f06 →
    /// FUN_1003ec1f): the character is brought back where it lies: its health and nano are the message's, it
    /// stands again (every animation dropped for its stance's own; one's own input is given back, the death's
    /// effect ends), and one's own from level 15 is told the resurrection shock's line. No capture or log has
    /// the message: the ordinary return after a death is a teleport and a new announcement. From the code alone.
    /// With the line the shock is set (stat 247 to 5000, FUN_1006411f), which the game loop counts down and which
    /// lowers the skills and refuses vehicles meanwhile (`derived::shock_penalty`, `World::tick_shock`).
    /// Not ported: the wait for the death to play out.
    fn came_back_to_life(&mut self, m: &Message) {
        if m.kind == 0x445f2a0b && m.data.len() >= 9 {
            let word = |at: usize| u32::from_be_bytes(m.data[at..at + 4].try_into().unwrap()) as i32 as i64;
            let (id, health, nano) = (m.identity.1, word(1), word(5));
            self.last_hp.insert(id, health);
            if let Some(h) = self.health.get_mut(&id) {
                h.0 = health;
            }
            self.dead.remove(&id);
            self.bodies.remove(&id);
            if id == self.own {
                // (alive again: the game loop sees the health above the dead character's)
                self.stats.insert(27, health);
                self.stats.insert(214, nano);
                self.stats_changed = true;
                if self.stats.get(&54).copied().unwrap_or(0) >= 15 {
                    self.stats.insert(crate::derived::SHOCK, 5000);
                    self.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, crate::feedback::plain("Feedback_ResurrectionShockFillsYourBody")));
                }
            }
        }
    }
}
