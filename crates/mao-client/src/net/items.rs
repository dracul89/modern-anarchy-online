//! The character's items and everybody's worn ones: the inventory, the bags, the bank, the trades, the weapons.
//!
//! `World::add` hands every message to `add_items`; each method here takes the one it is for and leaves the rest.

use super::*;

impl World {
    pub(super) fn add_items(&mut self, m: &Message) {
        self.use_answered(m);
        self.weapon_held(m);
        self.clothes_told(m);
        self.container_listed(m);
        self.bank_listed(m);
        self.others_item_put_on(m);
        self.item_given(m);
        self.npc_trade_item(m);
        self.npc_trade_ended(m);
        self.backpack_announced(m);
        self.item_moved(m);
        self.inventory_updated(m);
        self.item_replaced(m);
    }

    /// The server's answer to a use of one's own: the use command back with its lead byte 0, its state (1 allowed,
    /// 2 refused), the reference, the action, a flag, the user and the item. Allowed, the item timer starts:
    /// `start_item_timer`.
    fn use_answered(&mut self, m: &Message) {
        if m.kind == 0x52526858 && m.identity.1 == self.own && m.data.len() >= 33 && m.data[0] == 0 {
            let word = |at: usize| u32::from_be_bytes(m.data[at..at + 4].try_into().unwrap());
            if word(1) == 1 && matches!(word(9), 3 | 5 | 0x20) && word(25) == 0x68 {
                self.start_item_timer(word(29), word(9));
            }
            // (a plain use of an item of one's own that the server refuses, for the log. The client's own check let it
            // through, [`World::use_refusal`]; where that check had to judge a stat the server never told of, the
            // original, which knows the stat, would have said its line and sent nothing: the line is said here then.
            // This client's own, for want of the stat.)
            if word(1) == 2 && word(9) == 3 && word(25) == 0x68 {
                let entry = self.worn.iter().find(|e| e.slot == word(29)).cloned();
                let untold = entry.as_ref().zip(ITEM_DB.get()).map(|(e, db)| self.use_untold(e, db)).unwrap_or_default();
                eprintln!("items: the server refused the use of place {} (item {:?}); stats its requirements ask that were never told: {untold:?}", word(29), entry.as_ref().map(|e| e.low_id));
                if !untold.is_empty() {
                    self.game_lines.push(Say::Named("Feedback_UnableToPerformThisAction").line());
                }
            }
        }
    }

    /// A weapon a character holds: its owner, its place and its template.
    fn weapon_held(&mut self, m: &Message) {
        if m.kind == 0x3b1d2268 {
            if let Ok(p) = mao_net::schema::Schema::global().parse_n3(m.kind, &m.data) {
                let owner = p.value.get("Owner").and_then(|o| o.get("Instance")).and_then(mao_net::schema::Value::as_int).unwrap_or(0) as u32;
                let weapon_id = m.identity.1;
                let slot = (p.value.get("Unknown2").and_then(mao_net::schema::Value::as_int).unwrap_or(0) & 0xff) as u8;
                let template = match p.value.get("Stats") {
                    Some(mao_net::schema::Value::List(stats)) => stats.iter().find(|s| s.get("Item1").and_then(mao_net::schema::Value::as_int) == Some(702)).and_then(|s| s.get("Item2")?.as_int()),
                    _ => None,
                };
                if let Some(template) = template.filter(|&t| t > 0) {
                    self.weapons.insert((owner, slot), template as u32);
                    self.weapon_templates.insert(weapon_id, template as u32);
                }
                let energy = match p.value.get("Stats") {
                    Some(mao_net::schema::Value::List(stats)) => stats.iter().find(|s| s.get("Item1").and_then(mao_net::schema::Value::as_int) == Some(26)).and_then(|s| s.get("Item2")?.as_int()),
                    _ => None,
                };
                match energy {
                    Some(e) => self.weapon_energy.insert((owner, slot), e),
                    None => self.weapon_energy.remove(&(owner, slot)),
                };
            }
        }
    }

    /// What a character wears: its clothes' textures and the meshes held at its body's attachment points.
    fn clothes_told(&mut self, m: &Message) {
        if m.kind == 0x41624f0d {
            if let Ok(p) = mao_net::schema::Schema::global().parse_n3(m.kind, &m.data) {
                let list = |name: &str| match p.value.get(name) {
                    Some(mao_net::schema::Value::List(l)) => l.clone(),
                    _ => Vec::new(),
                };
                let field = |v: &mao_net::schema::Value, name: &str| v.get(name).and_then(mao_net::schema::Value::as_int).unwrap_or(0) as u32;
                if let Some(info) = self.infos.get_mut(&m.identity.1) {
                    // (the message's last byte is the robe flag, FUN_10071bc2 → FUN_10057800: the body is asked for again)
                    if let Some(robe) = p.value.get("Unknown1").and_then(mao_net::schema::Value::as_int) {
                        info.robe = Some(robe as u8);
                    }
                    for t in list("Textures") {
                        if let Some(part) = CLOTH_PARTS.get(field(&t, "Place") as usize) {
                            info.clothes.retain(|(n, _)| n != part);
                            if field(&t, "Id") != 0 {
                                info.clothes.push((part.to_string(), field(&t, "Id")));
                            }
                        }
                    }
                }
                // (the meshes that are drawn of those listed: a helmet in the head's place, `n3::shown_meshes`)
                let meshes: Vec<(u8, u8, u32, u32)> = list("Meshes").iter().map(|v| (field(v, "Layer") as u8, field(v, "Position") as u8, field(v, "Id"), field(v, "OverrideTextureId"))).collect();
                self.equipment.insert(m.identity.1, mao_net::n3::shown_meshes(&meshes));
            }
        }
    }

    /// A container the character used lists its contents; the server moves an item out with a `ContainerAddItem`; a corpse that
    /// despawns closes the window.
    fn container_listed(&mut self, m: &Message) {
        if m.kind == INVENTORY_UPDATE && m.identity.1 == self.own {
            if let Ok(p) = mao_net::schema::Schema::global().parse_n3(m.kind, &m.data) {
                let part = |name: &str, field: &str| p.value.get(name).and_then(|v| v.get(field)).and_then(mao_net::schema::Value::as_int).unwrap_or(0) as u32;
                let identity = (part("InventoryIdentity", "Type"), part("InventoryIdentity", "Instance"));
                let entries = inventory_from_schema_items(p.value.get("Items"));
                if std::env::var_os("MAO_COMBAT_LOG").is_some() && entries.is_empty() {
                    eprintln!("combat: container ({:#x}, {:#x}) is empty", identity.0, identity.1);
                }
                if identity.0 == 0xc350 {
                    // (a character's own list, not a container: Gamecode's `InventoryUpdateIIR_t` handler, FUN_100a0957, opens
                    // a window only for a `Chest_t`; for a `SimpleChar_t` it hands the list to FUN_100479e7, which takes it as
                    // the character's inventory when the handle is 0x68 and as its overflow when it is 0x6e. The server sends
                    // it after a claimed reward and at times after entering; the captures' two and the user's are all 0x68.
                    // The overflow's list replaces the client's and, when its window is not up, opens it and says
                    // `Feedback_InventoryOverflowed`: the only way that window opens.)
                    let handle = p.value.get("Handle").and_then(mao_net::schema::Value::as_int).unwrap_or(0) as u32;
                    if identity.1 == self.own && handle == 0x68 {
                        eprintln!("items: the server's list of the character's own items, {} of them", entries.len());
                        // (an item of the backpack that was nowhere in the list before is a new one: a claimed reward. The
                        // first list, with nothing known yet, has none)
                        if !self.worn.is_empty() {
                            let old = &self.worn;
                            let fresh = entries.iter().filter(|e| e.slot >= inventory::BACKPACK_FIRST && !e.is_bag() && !old.iter().any(|o| (o.low_id, o.high_id, o.quality) == (e.low_id, e.high_id, e.quality)));
                            self.arrivals.extend(fresh.map(|e| e.slot));
                        }
                        self.moves_asked.clear();
                        self.worn = entries.clone();
                        self.inventory = Some(entries);
                    } else if identity.1 == self.own && handle == crate::loot::OVERFLOW {
                        eprintln!("items: the server's list of the overflow, {} items", entries.len());
                        self.overflow = entries;
                        if !self.loots.iter().any(|l| l.identity.0 == crate::loot::OVERFLOW) {
                            self.open_loot(Loot { identity: (crate::loot::OVERFLOW, self.own), handle: crate::loot::OVERFLOW, entries: Vec::new() });
                            self.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, crate::feedback::plain("Feedback_InventoryOverflowed")));
                        }
                        self.overflow_changed();
                    }
                } else if identity.0 == crate::loot::BAG && self.worn.iter().any(|e| e.container == identity) {
                    // (one's own backpack: a window of its own, GUI.dll's `N3Msg_IsItemMine` branch of FUN_100ccefe)
                    let handle = p.value.get("Handle").and_then(mao_net::schema::Value::as_int).unwrap_or(0) as u32;
                    self.bags.insert(identity, Loot { identity, handle, entries });
                    self.bags_changed = true;
                    // (it is one's own bag and nothing else: a list of it kept as another's container goes,
                    // `claim_own_bags`)
                    if self.loots.iter().any(|l| l.identity == identity) {
                        self.loots.retain(|l| l.identity != identity);
                        self.loot_changed = true;
                    }
                } else if identity.0 == crate::loot::BAG && entries.is_empty() && self.bought_bag(identity) {
                    // (in the inventory now; the original opens no window for it)
                } else if entries.is_empty() && identity.0 != 0xc76a && identity.0 != 0xc749 {
                    if self.loots.iter().any(|l| l.identity == identity) {
                        self.loots.retain(|l| l.identity != identity);
                        self.loot_changed = true;
                    }
                } else if identity.0 != 0 {
                    // (an empty corpse or chest still opens, and closes itself a second later: `InventoryView_c`'s timer)
                    let handle = p.value.get("Handle").and_then(mao_net::schema::Value::as_int).unwrap_or(0) as u32;
                    if identity.0 == 0xc76a {
                        self.fresh_corpse = Some((handle, entries.iter().map(|e| e.slot).collect()));
                    }
                    if std::env::var_os("MAO_COMBAT_LOG").is_some() {
                        eprintln!("combat: container ({:#x}, {:#x}) handle {handle:#x} opened with {} items", identity.0, identity.1, entries.len());
                    }
                    self.open_loot(Loot { identity, handle, entries });
                }
            }
        }
    }

    /// A backpack bought in the open shop: the server sends no `AddTemplate` for it, only the new container's list with
    /// nothing in it, between the purchase's echo and its Complete (the user's log of 2026-12-16: it was taken for a
    /// chest in the world, and the bag stayed unseen until the next zoning). It goes into the first free place of the
    /// inventory, as the server has it. Which item it is: the backpack's own announcement says, or the purchase when
    /// only one kind of item is left to come. `false` when it is no bought backpack.
    fn bought_bag(&mut self, identity: (u32, u32)) -> bool {
        let Some(left) = self.buying.as_mut() else { return false };
        if self.loots.iter().any(|l| l.identity == identity || l.entries.iter().any(|e| e.container == identity)) {
            return false;
        }
        let only = left.first().copied().filter(|first| left.iter().all(|i| i == first));
        let Some((low_id, high_id, quality)) = self.bag_items.get(&identity.1).copied().or(only) else { return false };
        if let Some(at) = left.iter().position(|i| *i == (low_id, high_id, quality)) {
            left.remove(at);
        }
        // (announced as on its way in, it waits in the overflow: `backpack_announced`)
        if self.overflow.iter().any(|e| e.container == identity) {
            self.overflow.retain(|e| e.container != identity);
            self.overflow_changed();
        }
        let place = self.add_to_backpack(inventory::Entry { slot: 0, flags: 0, count: 1, container: identity, low_id, high_id, quality, extra: 0 });
        eprintln!("items: a bought backpack {:x} at place {place:x?}", identity.1);
        true
    }

    /// The bank (`BankIIR_t`, the server's `Bank` message after a bank terminal's use): its items, shown as GUI.dll shows the
    /// container `0xdead` (`InventoryView_c`'s `bank_window`, FUN_100ccefe).
    fn bank_listed(&mut self, m: &Message) {
        if m.kind == BANK_MESSAGE {
            if let Ok(p) = mao_net::schema::Schema::global().parse_n3(m.kind, &m.data) {
                let entries = inventory_from_schema(p.value.get("BankSlots"));
                if std::env::var_os("MAO_COMBAT_LOG").is_some() {
                    eprintln!("bank: {} items ({} bytes) {:?}", entries.len(), m.data.len(), entries.iter().take(4).map(|e| (e.slot, e.container, e.low_id)).collect::<Vec<_>>());
                }
                self.open_loot(Loot { identity: (crate::loot::BANK, 0), handle: 0, entries });
                self.bank_anchor = self.position_of(self.own);
            }
        }
    }

    /// Another character's item put on, action 6, or taken off, 7, in a place that is no social one: `others_wear`.
    /// The message: the item's low and high template, its quality, a count, the action, and the place's identity.
    fn others_item_put_on(&mut self, m: &Message) {
        if m.kind == TEMPLATE_ACTION && m.identity.1 != self.own && m.data.len() >= 29 {
            let word = |at: usize| u32::from_be_bytes(m.data[at..at + 4].try_into().unwrap());
            if matches!(word(17), 6 | 7) && word(25) < 0x30 {
                self.others_wear(m.identity.1, word(1), word(5), word(9), word(17) == 6);
            }
        }
    }

    /// Items that come to the inventory: `AddTemplate` (`052e2f0c`: bought in a shop, a reward) at once, and a
    /// `TemplateAction` (`35505644`) into the overflow window, kept until its `ContainerAddItem` (aosharp's
    /// `OnAddTemplateMessage` / `OnTemplateMessage`; the Arete Landing capture).
    fn item_given(&mut self, m: &Message) {
        if m.identity.1 == self.own && (m.kind == ADD_TEMPLATE || m.kind == TEMPLATE_ACTION) {
            if let Ok(p) = mao_net::schema::Schema::global().parse_n3(m.kind, &m.data) {
                let int = |f: &str| p.value.get(f).and_then(mao_net::schema::Value::as_int).unwrap_or(0) as u32;
                if m.kind == ADD_TEMPLATE {
                    let entry = inventory::Entry { slot: 0, flags: 0, count: int("Count").max(1) as u16, container: (0, 0), low_id: int("LowId"), high_id: int("HighId"), quality: int("Quality"), extra: 0 };
                    if let Some(left) = self.buying.as_mut()
                        && let Some(at) = left.iter().position(|i| *i == (entry.low_id, entry.high_id, entry.quality))
                    {
                        left.remove(at);
                    }
                    let place = self.add_to_backpack(entry);
                    self.arrivals.extend(place);
                } else {
                    let placement = p.value.get("Placement").and_then(|v| v.get("Type")).and_then(mao_net::schema::Value::as_int).unwrap_or(0);
                    let place = p.value.get("Placement").and_then(|v| v.get("Instance")).and_then(mao_net::schema::Value::as_int).unwrap_or(0) as u32;
                    // (the word after the quality is how many: a new character's recharger comes as 50, its stims as 25;
                    // the next word is what is done: 0x57 the item named to the place, 3 that many used at it)
                    let (many, what) = (int("Unknown1"), int("Unknown2"));
                    if placement == crate::loot::OVERFLOW as i64 {
                        // (at the overflow's first free place; no window and no line for it, FUN_1004d68c)
                        let slot = (0..).find(|s| !self.overflow.iter().any(|e| e.slot == *s)).unwrap_or(0);
                        self.overflow.push(inventory::Entry { slot, flags: 0, count: many.clamp(1, u32::from(u16::MAX)) as u16, container: (0, 0), low_id: int("ItemLowId"), high_id: int("ItemHighId"), quality: int("Quality"), extra: 0 });
                        self.overflow_changed();
                    } else if placement == 0x68 && what == 3 {
                        // (a use of the stack at an inventory place: a recharger's or a stim's charge gone. The last one
                        // goes with the `DeleteItem` that follows, so a stack is never counted down to nothing here.)
                        if let Some(e) = self.worn.iter_mut().find(|e| e.slot == place && e.low_id == int("ItemLowId") && u32::from(e.count) > many) {
                            e.count -= many as u16;
                            self.inventory = Some(self.worn.clone());
                        }
                    }
                }
            }
        }
    }

    /// A trade with an NPC (the original's capture of 2026-10-30: `KnubotTrade` names an inventory place, the trade
    /// is finished, and the server's only word is `KnubotRejectedItems`, the items it gives back, none as a rule):
    /// what was given and not given back has left the inventory. The client kept it, so a quest's item stayed after
    /// it was handed in, and the next item to come took another place here than on the server.
    fn npc_trade_item(&mut self, m: &Message) {
        if m.kind == 0x7864401d && m.identity.1 == self.own {
            self.npc_given.clear();
        }
    }

    /// A trade with an NPC is over: what was given is gone, but for what was given back.
    fn npc_trade_ended(&mut self, m: &Message) {
        if m.kind == 0x2d212407 && m.identity.1 == self.own {
            let mut back: Vec<(u32, u32, u32)> = match mao_net::schema::Schema::global().parse_n3(m.kind, &m.data).ok().and_then(|p| p.value.get("Items").cloned()) {
                Some(mao_net::schema::Value::List(items)) => items.iter().map(|i| { let int = |f: &str| i.get(f).and_then(mao_net::schema::Value::as_int).unwrap_or(0) as u32; (int("LowId"), int("HighId"), int("Quality")) }).collect(),
                _ => Vec::new(),
            };
            let given = std::mem::take(&mut self.npc_given);
            let before = self.worn.len();
            self.worn.retain(|e| {
                if !given.contains(&e.slot) {
                    return true;
                }
                // (one given back stays where it was)
                match back.iter().position(|b| *b == (e.low_id, e.high_id, e.quality)) {
                    Some(at) => {
                        back.remove(at);
                        true
                    }
                    None => false,
                }
            });
            if self.worn.len() != before {
                self.inventory = Some(self.worn.clone());
            }
        }
    }

    /// One's own item at an inventory place put into a trade with a player (the server's echo of it): it leaves the
    /// inventory for the first free slot of the trade's inventory, as Gamecode's FUN_1004af49 moves it. The slot, by
    /// which the server knows the item from then on, and the item (none where the place holds nothing here).
    pub(super) fn trade_item_in(&mut self, place: u32) -> (u32, Option<inventory::Entry>) {
        let entry = self.worn.iter().position(|e| e.slot == place).map(|at| self.worn.remove(at));
        if entry.is_some() {
            self.inventory = Some(self.worn.clone());
        }
        (self.trade_own.put(entry), entry)
    }

    /// The item of a trade slot taken out again: back into the first free place of the inventory, which need not be
    /// the one it left (FUN_100471e8: FUN_1002a371(0x40)). Whether the slot held anything.
    pub(super) fn trade_item_out(&mut self, slot: u32) -> bool {
        match self.trade_own.take(slot) {
            Some(entry) => {
                if let Some(entry) = entry {
                    self.add_to_backpack(entry);
                }
                true
            }
            None => false,
        }
    }

    /// The trade ended without going through (Decline, FUN_10066be9): what is in the trade's inventory comes back in
    /// its slots' order, each item to the first free place. Two items put in can so come back with their places
    /// exchanged, as the server has them after (the live trades of 2026-12-25: a Screwdriver from 0x5a and Cluster
    /// Bullets from 0x4a, put in in that order, were at 0x4a and 0x5a at the next login).
    pub(super) fn trade_items_back(&mut self) {
        for entry in self.trade_own.drain().into_iter().flatten() {
            self.add_to_backpack(entry);
        }
    }

    /// The trade went through, one's own side of it (Complete addressed as the client's character, FUN_10066e17): what
    /// was in the trade's inventory is the partner's.
    pub(super) fn trade_items_gone(&mut self) {
        self.trade_own.drain();
    }

    /// The trade went through, the partner's side of it (Complete addressed as them, FUN_10066e17): their trade
    /// inventory's items come in its slots' order, each to the first free place. Read from the original alone (no
    /// trade has gone through in a test), so they are not counted as new: the bag rules, which would move them by
    /// these places, leave them.
    pub(super) fn trade_items_come(&mut self, items: Vec<crate::shop::TheirItem>) {
        for item in items {
            let entry = inventory::Entry { slot: 0, flags: 0, count: item.count.clamp(1, u32::from(u16::MAX)) as u16, container: item.container.map_or((0, 0), |c| (inventory::BAG, c)), low_id: item.ids.0, high_id: item.ids.1, quality: item.ids.2, extra: 0 };
            self.add_to_backpack(entry);
        }
    }

    /// A backpack given to the character (a new character's survival pack, on its first arrival): it waits in the
    /// overflow as the items named by `TemplateAction` do, and the `ContainerAddItem` that follows brings it into
    /// the inventory. Without it the pack took a place on the server that the client did not count, and every
    /// item after it was used, worn and moved one place off until the next login.
    fn backpack_announced(&mut self, m: &Message) {
        if m.kind == BACKPACK_ANNOUNCE && m.identity.0 == inventory::BAG {
            if let Some(item) = backpack_told(&m.data, self.own) {
                self.bag_items.insert(m.identity.1, item);
            }
            // (another character's: a trade partner's backpack, announced as it goes into the trade; `Trade` 8
            // then names the container)
            if let Some((_, item)) = backpack_item(&m.data).filter(|b| b.0 != self.own) {
                if self.offered_bags.len() >= 64 {
                    self.offered_bags.clear();
                }
                self.offered_bags.insert(m.identity.1, item);
            }
            let known = self.worn.iter().chain(&self.overflow).any(|e| e.container == m.identity);
            if let Some((low_id, high_id, quality)) = backpack_given(&m.data, self.own).filter(|_| !known) {
                let slot = (0..).find(|s| !self.overflow.iter().any(|e| e.slot == *s)).unwrap_or(0);
                self.overflow.push(inventory::Entry { slot, flags: 0, count: 1, container: m.identity, low_id, high_id, quality, extra: 0 });
                self.overflow_changed();
            }
        }
    }

    /// An item the server moves from one container to another (`ContainerAddItem`).
    fn item_moved(&mut self, m: &Message) {
        if m.kind == CONTAINER_ADD_ITEM && m.identity.1 == self.own {
            if let Ok(p) = mao_net::schema::Schema::global().parse_n3(m.kind, &m.data) {
                let source = (p.value.get("Source").and_then(|v| v.get("Type")).and_then(mao_net::schema::Value::as_int).unwrap_or(0) as u32, p.value.get("Source").and_then(|v| v.get("Instance")).and_then(mao_net::schema::Value::as_int).unwrap_or(0) as u32);
                let target = (p.value.get("Target").and_then(|v| v.get("Type")).and_then(mao_net::schema::Value::as_int).unwrap_or(0) as u32, p.value.get("Target").and_then(|v| v.get("Instance")).and_then(mao_net::schema::Value::as_int).unwrap_or(0) as u32);
                // (a move of an inventory item the server took: nothing to take back)
                if source.0 == 0x68 {
                    self.moves_asked.retain(|m| m.0 != source.1);
                }
                // (and one from a wear page, 0x65 weapons, 0x66 clothes, 0x67 implants, 0x73 social: a taking off the server
                // took; the asked moves from the worn places are done with)
                if matches!(source.0, 0x65 | 0x66 | 0x67 | 0x73) {
                    self.moves_asked.retain(|m| m.0 >= inventory::BACKPACK_FIRST);
                }
                // from `(0x6e, place)`: the overflow's item at that place comes into the inventory's first free place
                // (FUN_1003917d: the message's target and place are not looked at; with no room nothing happens)
                if source.0 == crate::loot::OVERFLOW {
                    let room = (inventory::BACKPACK_FIRST..inventory::BACKPACK_FIRST + crate::gear::PACK_SLOTS).any(|s| !self.worn.iter().any(|e| e.slot == s));
                    if let Some(at) = self.overflow.iter().position(|e| e.slot == source.1).filter(|_| room) {
                        let entry = self.overflow.remove(at);
                        // (the answer to a take: the place held for it is the item's now, `hold_place`)
                        if !self.places_held.is_empty() {
                            self.places_held.remove(0);
                        }
                        let place = self.add_to_backpack(entry);
                        self.arrivals.extend(place);
                        self.overflow_changed();
                    }
                }
                // `(0x68, place)` into one of one's own open backpacks: the item leaves the inventory for the bag's first
                // free place (a guess, as for the other containers: the server's own place was not found)
                if source.0 == 0x68 && self.bags.contains_key(&target) {
                    if let Some(at) = self.worn.iter().position(|e| e.slot == source.1) {
                        let mut entry = self.worn.remove(at);
                        if let Some(bag) = self.bags.get_mut(&target) {
                            entry.slot = (0..).find(|p| !bag.entries.iter().any(|e| e.slot == *p)).unwrap_or(0);
                            bag.entries.push(entry);
                        }
                        self.inventory = Some(self.worn.clone());
                        self.bags_changed = true;
                    }
                }
                // `(0x6b, handle << 16 | place)` with a backpack's handle: an item came out of that bag, into another of
                // one's own backpacks when the target names one (its first free place, as from the inventory), else into
                // the inventory
                let bag_key = if source.0 == 0x6b { self.bags.iter().find(|(_, b)| b.handle == source.1 >> 16).map(|(k, _)| *k) } else { None };
                if let Some(key) = bag_key {
                    let place = source.1 & 0xffff;
                    let taken = self.bags.get_mut(&key).and_then(|b| b.entries.iter().position(|e| e.slot == place).map(|at| b.entries.remove(at)));
                    if let Some(mut entry) = taken {
                        match self.bags.get_mut(&target).filter(|_| target != key) {
                            Some(bag) => {
                                entry.slot = (0..).find(|p| !bag.entries.iter().any(|e| e.slot == *p)).unwrap_or(0);
                                bag.entries.push(entry);
                            }
                            None => {
                                self.take_in(entry);
                            }
                        }
                        self.bags_changed = true;
                    }
                }
                // `(0x68, place)` into the open container: an item went in from the backpack (the bank by its type alone)
                let into = |l: &Loot| l.identity == target || (l.identity.0 == crate::loot::BANK && target.0 == crate::loot::BANK);
                if source.0 == 0x68 && self.loots.iter().any(into) {
                    if let Some(at) = self.worn.iter().position(|e| e.slot == source.1) {
                        let mut entry = self.worn.remove(at);
                        if let Some(loot) = self.loots.iter_mut().find(|l| into(l)) {
                            // (into the bank: its first free place, as aosharp's `Bank` takes the next available slot)
                            entry.slot = if loot.identity.0 == crate::loot::BANK {
                                (0..).find(|p| !loot.entries.iter().any(|e| e.slot == *p)).unwrap_or(0)
                            } else {
                                loot.entries.iter().map(|e| e.slot + 1).max().unwrap_or(0)
                            };
                            loot.entries.push(entry);
                        }
                        self.inventory = Some(self.worn.clone());
                        self.loot_changed = true;
                    }
                }
                // `(0x6b, handle << 16 | place)`: an item came out of the open container into the backpack (out of the bank: the
                // item's identity as the bank named it)
                let bank_item = self.loots.iter().find(|l| l.identity.0 == crate::loot::BANK).and_then(|l| l.entries.iter().find(|e| e.container == source || (source.0 == 0x69 && e.slot == source.1)).map(|e| e.slot));
                if bag_key.is_none() && (source.0 == 0x6b || bank_item.is_some()) {
                    let place = bank_item.unwrap_or(source.1 & 0xffff);
                    // (out of the bank, or out of the container of the handle the item's identity names)
                    let from = |l: &Loot| if bank_item.is_some() { l.identity.0 == crate::loot::BANK } else { l.handle == source.1 >> 16 };
                    if let Some(loot) = self.loots.iter_mut().find(|l| from(l)) {
                        if let Some(at) = loot.entries.iter().position(|e| e.slot == place) {
                            #[allow(unused_mut)]
                            let mut entry = loot.entries.remove(at);
                            if std::env::var_os("MAO_COMBAT_LOG").is_some() {
                                eprintln!("combat: took item {} (place {place}) from the container", entry.low_id);
                            }
                            entry.slot = 0;
                            // (new for the bag rules, unless the player took it out of the bank)
                            let place = self.take_in(entry);
                            if bank_item.is_none() {
                                self.arrivals.extend(place);
                            }
                            self.loot_changed = true;
                        }
                    }
                }
            }
        }
    }

    /// `InventoryUpdated` (`485e7202`: a byte and a value, 5 in the captures; sent to the character and to the shop after a
    /// sale): `InventoryUpdatedIIR_t`'s apply (FUN_10075392) acts only on the client's own character, raising the
    /// interface signal of that value (FUN_1001143e: 5 is the inventory's, +0xd8): the inventory windows are drawn again.
    fn inventory_updated(&mut self, m: &Message) {
        if m.kind == 0x485e7202 && m.identity.1 == self.own && m.data.len() >= 5 {
            self.inventory = Some(self.worn.clone());
        }
    }

    /// `ItemReplaced` (`3a223b50`): the item at a place of one's own becomes another (a byte, the place, then the item before
    /// and after: low id, high id, quality and a word each). In the Arete Landing capture the worn starter armour (places
    /// 0x11..0x1e) goes up a quality at each level.
    fn item_replaced(&mut self, m: &Message) {
        if m.kind == 0x3a223b50 && m.identity.1 == self.own && m.data.len() >= 37 {
            let word = |at: usize| u32::from_be_bytes(m.data[at..at + 4].try_into().unwrap());
            let place = word(1);
            if let Some(e) = self.worn.iter_mut().find(|e| e.slot == place) {
                (e.low_id, e.high_id, e.quality) = (word(21), word(25), word(29));
                self.inventory = Some(self.worn.clone());
            }
        }
    }
}
