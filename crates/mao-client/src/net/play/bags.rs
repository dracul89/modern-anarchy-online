//! The bag rules and the bank rules at work.

use super::*;

// What an item waits to be put away for (`Bags::queue`): it is new, the bags are sorted, everything goes to the bank.
const PUT_NEW: u8 = 0;
const PUT_SORT: u8 = 1;
const PUT_DEPOSIT: u8 = 2;

impl Play {
    /// The bag rules (`bagrules.rs`, this client's own): a new item a rule names goes into its bag by the message the
    /// bag's window sends when an item is let go over it (`ClientContainerAddItem`, `N3Msg_ContainerAddItem`), one
    /// every quarter of a second. A bag not looked into since the last zoning is used quietly first (as the item
    /// finder's scan: the original sends the move only for a container whose list it holds); a full or a missing
    /// bag is said once a round, and the item stays where it is.
    /// The bank rules (`bankrules.rs`) go first while the bank is open: a new item one of them names goes into the bank
    /// by the message the bank window's drop sends (`ContainerAddItem` with the bank as `(0xdead, own instance)`);
    /// "Deposit now" asks it of every inventory item; a full bank is said once a round, and the item stays.
    pub(super) fn bag_rules(&mut self) {
            let rules = crate::bagrules::current();
            let bank_rules = crate::bankrules::current();
            let bank_held = self.state.loots.iter().find(|l| l.identity.0 == crate::loot::BANK).map(|l| l.entries.len());
            let arrivals = std::mem::take(&mut self.state.arrivals);
            let bags_on = rules.on && !rules.rules.is_empty();
            let bank_on = bank_rules.on && !bank_rules.rules.is_empty() && bank_held.is_some();
            if bags_on || bank_on {
                for place in arrivals {
                    if let Some(e) = self.state.worn.iter().find(|e| e.slot == place && !e.is_bag())
                        && !self.bags.queue.iter().any(|q| q.0 == place)
                    {
                        self.bags.queue.push_back((place, (e.low_id, e.high_id, e.quality), Instant::now(), PUT_NEW));
                    }
                }
            }
            let asked = [(crate::bagrules::take_sort(), PUT_SORT), (crate::bankrules::take_deposit() && bank_held.is_some(), PUT_DEPOSIT)];
            for (_, why) in asked.into_iter().filter(|(asked, _)| *asked) {
                self.bags.said.clear();
                for e in self.state.worn.iter().filter(|e| e.slot >= inventory::BACKPACK_FIRST && !e.is_bag()) {
                    match self.bags.queue.iter_mut().find(|q| q.0 == e.slot) {
                        // (already waiting: a deposit asked of it now lets the bank have it whatever it came for)
                        Some(q) if why == PUT_DEPOSIT => q.3 = PUT_NEW,
                        Some(_) => {}
                        None => self.bags.queue.push_back((e.slot, (e.low_id, e.high_id, e.quality), Instant::now(), why)),
                    }
                }
            }
            // (a move is answered when the item has left its place; one with no answer in five seconds is given up)
            self.bags.moves.retain(|(place, _, at)| at.elapsed() < Duration::from_secs(5) && self.state.worn.iter().any(|e| e.slot == *place));
            // (a bag being looked into is done when its list came; one that never answers is tried again after a minute)
            self.bags.opening.retain(|bag, at| !self.state.bags.contains_key(bag) && at.elapsed() < Duration::from_secs(60));
            self.put_away(&rules, &bank_rules, bank_held);
            if self.bags.queue.is_empty() && self.bags.moves.is_empty() {
                self.bags.said.clear();
            }
            self.tell_bags(bank_held);
    }

    /// The next item waiting put away.
    pub(super) fn put_away(&mut self, rules: &crate::bagrules::Rules, bank_rules: &crate::bagrules::Rules, bank_held: Option<usize>) {
        if self.bags.tick.elapsed() >= Duration::from_millis(250)
            && let Some(&(place, template, since, why)) = self.bags.queue.front()
        {
            self.bags.tick = Instant::now();
            let entry = self.state.worn.iter().find(|e| e.slot == place && (e.low_id, e.high_id, e.quality) == template && !e.is_bag()).cloned();
            // (not the item in hand, nor one a move of the player's is on its way for)
            let busy = crate::gear::held() == Some(place) || self.bags.moves.iter().any(|m| m.0 == place) || self.state.moves_asked.iter().any(|m| m.0 == place || m.1 == place);
            match entry {
                None => {
                    self.bags.queue.pop_front();
                }
                Some(_) if busy => {
                    let item = self.bags.queue.pop_front();
                    if since.elapsed() < Duration::from_secs(30) {
                        self.bags.queue.extend(item);
                    }
                }
                Some(e) => {
                    let facts = self.bags.facts.entry(e.low_id).or_insert_with(|| ITEM_DB.get().and_then(|db| db.get(mao_formats::resource::Id { kind: mao_formats::item::TEMPLATE, instance: e.low_id }).ok().flatten()).and_then(|d| crate::bagrules::Facts::of_template(&d))).clone();
                    let bags: Vec<crate::bagrules::Bag> = self.state.worn.iter().filter(|b| b.is_bag() && b.slot >= inventory::BACKPACK_FIRST).map(|b| crate::bagrules::Bag { identity: b.container, place: b.slot, held: self.state.bags.get(&b.container).map(|l| l.entries.len()) }).collect();
                    let mut on_the_way: BTreeMap<(u32, u32), usize> = BTreeMap::new();
                    for m in &self.bags.moves {
                        *on_the_way.entry(m.1).or_default() += 1;
                    }
                    // (the bank first, while it is open, for a new item or a deposit; then the bags, unless it was a deposit)
                    let bank_step = match (&facts, why) {
                        (Some(f), PUT_NEW | PUT_DEPOSIT) => crate::bankrules::step(bank_rules, f, place, bank_held, on_the_way.get(&crate::bankrules::BANK_TARGET).copied().unwrap_or(0)),
                        _ => crate::bankrules::Step::Pass,
                    };
                    let step = match &facts {
                        Some(f) if why != PUT_DEPOSIT && (why == PUT_SORT || rules.on) && bank_step == crate::bankrules::Step::Pass => crate::bagrules::step(rules, f, place, &bags, &on_the_way),
                        _ => crate::bagrules::Step::Stay,
                    };
                    let item_name = facts.as_ref().map_or_else(|| format!("item #{}", e.low_id), |f| f.name.clone());
                    let bag_name = |bag: (u32, u32)| crate::loot::bag_name(bag).or_else(|| self.state.worn.iter().find(|b| b.container == bag).and_then(|b| template_name(b.low_id))).unwrap_or_else(|| rules.label(bag));
                    let mut say = |bag: (u32, u32), why: u8, text: String| {
                        if self.bags.said.insert((bag, why)) {
                            self.state.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, text));
                        }
                    };
                    match (bank_step, step) {
                        (crate::bankrules::Step::Deposit { place }, _) => {
                            if crate::gear::traced() {
                                eprintln!("bank rules: {item_name} (place {place:#x}) into the bank");
                            }
                            let _ = self.connection.send(&n3::container_add_item(self.own, (crate::loot::BANK, self.own), (0x68, place)));
                            self.bags.moves.push((place, crate::bankrules::BANK_TARGET, Instant::now()));
                            self.bags.queue.pop_front();
                        }
                        (crate::bankrules::Step::Full, _) => {
                            say(crate::bankrules::BANK_TARGET, 0, format!("Bank rules: the bank is full; {item_name} stays in the inventory."));
                            self.bags.queue.pop_front();
                        }
                        (_, crate::bagrules::Step::Stay) => {
                            self.bags.queue.pop_front();
                        }
                        (_, crate::bagrules::Step::Move { place, bag }) => {
                            if crate::gear::traced() {
                                eprintln!("bag rules: {item_name} (place {place:#x}) into {}", bag_name(bag));
                            }
                            let _ = self.connection.send(&n3::container_add_item(self.own, bag, (0x68, place)));
                            self.bags.moves.push((place, bag, Instant::now()));
                            self.bags.queue.pop_front();
                        }
                        (_, crate::bagrules::Step::Open { place: bag_place, bag }) => match self.bags.opening.get(&bag) {
                            None => {
                                self.state.silent_bags.insert(bag);
                                self.uses += 1;
                                let _ = self.connection.send(&n3::use_object(self.own, self.uses, (0x68, bag_place)));
                                self.bags.opening.insert(bag, Instant::now());
                            }
                            Some(at) if at.elapsed() > Duration::from_secs(5) => {
                                let text = format!("Bag rules: {} could not be looked into; {item_name} stays in the inventory.", bag_name(bag));
                                say(bag, 2, text);
                                self.bags.queue.pop_front();
                            }
                            // (waiting for the bag's list)
                            Some(_) => {}
                        },
                        (_, crate::bagrules::Step::Full { bag }) => {
                            let text = format!("Bag rules: {} is full; {item_name} stays in the inventory.", bag_name(bag));
                            say(bag, 0, text);
                            self.bags.queue.pop_front();
                        }
                        (_, crate::bagrules::Step::Missing { bag }) => {
                            let text = format!("Bag rules: {} is not in the inventory; {item_name} stays there.", rules.label(bag));
                            say(bag, 1, text);
                            self.bags.queue.pop_front();
                        }
                    }
                }
            }
        }
    }

    /// The window's list of bags: names and what is known to be in them
    pub(super) fn tell_bags(&mut self, bank_held: Option<usize>) {
        if self.bags.told_at.elapsed() >= Duration::from_secs(1) {
            self.bags.told_at = Instant::now();
            let now: Vec<crate::bagrules::BagView> = self.state
                .worn
                .iter()
                .filter(|b| b.is_bag() && b.slot >= inventory::BACKPACK_FIRST)
                .map(|b| crate::bagrules::BagView { identity: b.container, name: crate::loot::bag_name(b.container).or_else(|| template_name(b.low_id)).unwrap_or_else(|| format!("Bag at place {}", b.slot)), held: self.state.bags.get(&b.container).map(|l| l.entries.len()) })
                .collect();
            if now != self.bags.told {
                crate::bagrules::set_bags(now.clone());
                self.bags.told = now;
            }
            if bank_held != self.bags.bank_told {
                crate::bankrules::set_bank(bank_held);
                self.bags.bank_told = bank_held;
            }
        }
    }
}
