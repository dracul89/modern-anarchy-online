//! The shops and the trades with a player, and the NPC chat's window.

use super::*;

impl Play {
    /// What a shop has.
    pub(super) fn shop_stock(&mut self, frame: &frame::Frame) {
        if let Some(m) = Message::parse(frame).filter(|m| m.kind == 0x58362220) {
            if let Ok(p) = mao_net::schema::Schema::global().parse_n3(m.kind, &m.data) {
                let int = |v: &mao_net::schema::Value, f: &str| v.get(f).and_then(mao_net::schema::Value::as_int).unwrap_or(0) as u32;
                if let Some(mao_net::schema::Value::List(list)) = p.value.get("VendingMachineSlots") {
                    // (the shop's prices are its template's stats: the playfield table's record, else the
                    // announcement's `StaticInstance`)
                    let table = self.state.table.iter().find(|d| (d.0, d.1) == m.identity);
                    let template = table.map(|d| d.3).or_else(|| self.state.vendor_templates.get(&m.identity.1).copied());
                    let item = template.and_then(|t| self.db.get(mao_formats::resource::Id { kind: mao_formats::item::TEMPLATE, instance: t }).ok().flatten()).and_then(|d| mao_formats::item::Item::parse(&d));
                    self.trade.rates = item.as_ref().map_or(crate::shop::Rates { buy: 0, sell: 0, kind: 0 }, crate::shop::Rates::of);
                    let literacy = self.state.stats.get(&161).copied().unwrap_or(0);
                    let icon = |id: u32| self.gear_textures.get(mao_formats::item::ICON_TYPE, id).map(|x| std::sync::Arc::new(crate::gear::Icon { id, width: x.width as usize, height: x.height as usize, rgba: x.rgba }));
                    let stock: Vec<crate::shop::Slot> = list.iter().map(|s| crate::shop::slot(&self.db, &icon, (int(s, "ItemLowId"), int(s, "ItemHighId"), int(s, "Quality")), self.trade.rates, literacy)).collect();
                    self.trade.rows = stock.iter().map(|s| crate::shop::Row { item: [0; 4], name: s.name.clone(), icon: s.icon.clone(), count: 1, quality: s.quality, price: s.price, rarity: s.rarity, low: s.low, high: s.high, bag: false }).collect();
                    let name = table.map(|d| d.4.clone()).filter(|n| !n.is_empty()).or_else(|| self.state.vendor_names.get(&m.identity.1).cloned()).or_else(|| item.map(|i| i.name)).unwrap_or_default();
                    self.trade.stock = stock.iter().map(|s| (s.low, s.high, s.quality)).collect();
                    // (the same shop opened anew after a purchase is still left from where it was first opened)
                    if self.trade.booth != Some(m.identity) || self.trade.opened_at.is_none() {
                        self.trade.opened_at = Some(self.position);
                    }
                    self.trade.booth = Some(m.identity);
                    self.trade.begun = false;
                    self.trade.sold.clear();
                    self.state.buying = Some(Vec::new());
                    // (what is still to be told of the shop before is nothing to this one)
                    self.pending.shop_changes.clear();
                    self.pending.shop = Some(crate::shop::ShopState { shop: m.identity, name, stock, buy_only: self.trade.rates.buy_only() });
                }
            }
        }
    }

    /// The trade's echoes (to us): an item put in (5) shows in its list, one taken out (6) leaves it, and
    /// action 4 (captured after both a purchase and a sale) is the trade completed.
    /// (a trade with a player: a message works on the trade of the character it is addressed as, Gamecode's
    /// `TradeIIR_t` FUN_1007abff, so the partner's side comes under their identity: their credits, and the
    /// 2026-10-31 15:05 capture's last Complete, which comes after the client's own has closed the window)
    ///
    /// A trade with a player, as the two clients of the live trades of 2026-12-25 got it, every message addressed as the
    /// client's own character. One's own item in is 5 naming oneself, the page 0x68 and the inventory place: it moves
    /// to the first free slot of one's trade inventory (FUN_1004af49), and from then on the server knows it by that
    /// slot, the page 0x6c. Out is 6 naming oneself, 0x6c and the slot (FUN_100471e8 reads the slot); the same 6
    /// naming the place it came from, as this client sent it until 2026-12-25, is echoed by the server and takes
    /// nothing out: the item stayed in the trade while both windows showed it gone, and the same place could not
    /// be put in again. The partner's item in is no `Trade` at all but a `TemplateAction`
    /// ([`Play::trade_partner_item`]); out is that message's other form and 6 naming the partner, 0x6c and their slot.
    /// The partner's backpack in is 8 naming the partner and the backpack, after its announcement (out, by
    /// Gamecode's switch, 9: FUN_1006772e beside 8's FUN_1006764f). The partner accepting first is 1 naming oneself
    /// twice; both having accepted is 3 naming oneself twice, to both sides, and one's own accept before the
    /// partner's gets no answer. In the 2026-10-31 capture 1 naming the partner follows that 3: their Yes to the
    /// final question. Once a side has accepted, an item put in gets no echo and is not in the trade.
    pub(super) fn trade_message(&mut self, frame: &frame::Frame) {
        if let Some(m) = Message::parse(frame).filter(|m| m.kind == 0x36284f6e && (m.identity == (0xc350, self.own) || Some(m.identity.1) == self.trade.player || self.trade.cash.awaits(m.identity.1)) && m.data.len() >= 22) {
            let word = |i: usize| u32::from_be_bytes(m.data[6 + 4 * i..10 + 4 * i].try_into().unwrap());
            let item = [word(0), word(1), word(2), word(3)];
            let naming = |who: u32| item[0] == n3::CHARACTER && item[1] == who;
            match m.data[5] {
                0 if self.trade.booth == Some((item[0], item[1])) && m.identity.1 == self.own => self.trade.begun = true,
                // (Open naming another character: a trade with a player, `N3Msg_TradeStart` or theirs)
                0 if item[0] == n3::CHARACTER && item[1] != self.own && self.trade.booth.is_none() => {
                    self.end_trade_items();
                    self.trade.player = Some(item[1]);
                    self.trade.cash = crate::shop::PlayerCash::open(item[1]);
                    let name = self.state.names.get(&item[1]).map_or_else(|| format!("Character {:x}", item[1]), |n| n.0.clone());
                    self.pending.shop_changes.push(crate::shop::Change::PlayerOpen { partner: item[1], name });
                }
                // (the cash of the character addressed, FUN_1006780d: the partner's shows in their field; the
                // client's own, which the server sends back under the client's identity, shows nowhere and is
                // what its Complete takes: the user's log of 2026-11-23 has `0207 00000000 20c7ff8f` so)
                7 => {
                    if let Some(credits) = self.trade.cash.set(m.identity.1 == self.own, word(1)) {
                        self.pending.shop_changes.push(crate::shop::Change::PartnerCredits(credits));
                    }
                }
                // (both sides have accepted: the final question. Until 2026-12-25 this was taken for one's own accept
                // alone, and the question waited for a message naming the partner, which a partner who accepted first
                // never causes.)
                3 if self.trade.player.is_some() && naming(self.own) => {
                    eprintln!("trade: both sides have accepted");
                    self.pending.shop_changes.push(crate::shop::Change::BothAccepted);
                }
                // (the partner accepted first, 1 naming oneself; or, after the question, 1 or 3 naming them)
                1 if self.trade.player.is_some() && naming(self.own) => {
                    eprintln!("trade: the partner accepted");
                    self.pending.shop_changes.push(crate::shop::Change::Confirmed { ours: false });
                }
                1 | 3 if self.trade.player.is_some_and(naming) => self.pending.shop_changes.push(crate::shop::Change::Confirmed { ours: false }),
                // (the partner's backpack put in: the item its announcement named, [`World::offered_bags`]; it takes a
                // slot of their trade inventory as an item does, FUN_100474cf)
                8 if item[0] == n3::CHARACTER && self.trade.player == Some(item[1]) => {
                    let told = self.state.offered_bags.get(&item[3]).copied();
                    let slot = self.trade.their_items.put(crate::shop::TheirItem { ids: told.unwrap_or((0, 0, 1)), count: 1, container: Some(item[3]) });
                    let key = [n3::CHARACTER, item[1], 0x6c, slot];
                    let icon = |id: u32| self.gear_textures.get(mao_formats::item::ICON_TYPE, id).map(|x| std::sync::Arc::new(crate::gear::Icon { id, width: x.width as usize, height: x.height as usize, rgba: x.rgba }));
                    let row = match told {
                        Some(ids) => crate::shop::partner_row(&self.db, &icon, key, ids, 1, true),
                        None => crate::shop::Row { item: key, name: "Backpack".into(), icon: None, count: 1, quality: 1, price: 0, rarity: 0, low: 0, high: 0, bag: true },
                    };
                    eprintln!("trade: the partner put in the backpack {} ({:x}:{:x}), their trade slot {slot}", row.name, item[2], item[3]);
                    self.pending.shop_changes.push(crate::shop::Change::Bought(row));
                }
                // (and out, by the backpack: read from Gamecode alone, FUN_1006772e)
                9 if item[0] == n3::CHARACTER && self.trade.player == Some(item[1]) => {
                    if let Some(slot) = self.trade.their_items.slot_where(|t| t.container == Some(item[3])) {
                        self.partner_item_out(slot);
                    }
                }
                // (one's own item put in: out of the inventory, into the trade's, and the row under its slot there)
                5 if item[0] == n3::CHARACTER && item[1] == self.own && item[2] == 0x68 && self.trade.player.is_some() => {
                    let (slot, entry) = self.state.trade_item_in(item[3]);
                    let key = [n3::CHARACTER, self.own, 0x6c, slot];
                    let icon = |id: u32| self.gear_textures.get(mao_formats::item::ICON_TYPE, id).map(|x| std::sync::Arc::new(crate::gear::Icon { id, width: x.width as usize, height: x.height as usize, rgba: x.rgba }));
                    let row = match &entry {
                        Some(entry) => crate::shop::sold_row(&self.db, &icon, key, entry, self.trade.rates, 0),
                        None => crate::shop::Row { item: key, name: "Item".into(), icon: None, count: 1, quality: 1, price: 0, rarity: 0, low: 0, high: 0, bag: false },
                    };
                    eprintln!("trade: own {} in from place {:#x}, trade slot {slot}", row.name, item[3]);
                    self.pending.shop_changes.push(crate::shop::Change::Sold(row));
                }
                // (an item out of a trade with a player, named by its trade slot: one's own goes back to the first free
                // place of the inventory; named by its inventory place, as this client sent it until 2026-12-25 and an
                // older one still does, nothing has left the trade and the row stays)
                6 if self.trade.player.is_some() => {
                    if item[0] == n3::CHARACTER && item[2] == 0x6c {
                        if item[1] == self.own {
                            if self.state.trade_item_out(item[3]) {
                                eprintln!("trade: own item of trade slot {} out", item[3]);
                                self.pending.shop_changes.push(crate::shop::Change::Removed(item));
                            }
                        } else if self.trade.player == Some(item[1]) {
                            self.partner_item_out(item[3]);
                        }
                    } else {
                        eprintln!("trade: a take-out by the place {:x}:{:#x} takes nothing out", item[2], item[3]);
                    }
                }
                2 if self.trade.player.is_some() => {
                    self.end_trade_items();
                    self.trade.player = None;
                    self.trade.cash.end();
                    self.pending.shop_changes.push(crate::shop::Change::Declined);
                }
                // (a shop's trade ended by the server, as it does when the character leaves the playfield: the user's log
                // of 2026-12-16 has it just before the teleport. Gamecode's Decline, FUN_10066be9, raises the trade's end
                // whoever the trade is with, and the window goes. One's own Decline comes back here with no shop open.)
                2 if self.trade.begun && m.identity.1 == self.own => {
                    self.end_shop();
                }
                // (Complete, FUN_10066e17, once for each side: the client moves the credits itself, the
                // character addressed losing its cash and its partner gaining it. The server sends no stat 61
                // after a trade with a player. The window goes with the client's own.)
                4 if m.identity.1 == self.own && self.trade.player.is_some() || m.identity.1 != self.own && self.trade.cash.awaits(m.identity.1) => {
                    let ours = m.identity.1 == self.own;
                    if let Some(credits) = self.state.stats.get(&61).copied() {
                        let after = self.trade.cash.complete(ours, credits);
                        eprintln!("trade complete ({} side): credits {credits} -> {after}", if ours { "own" } else { "the partner's" });
                        if after != credits {
                            self.state.stats.insert(61, after);
                            self.state.stats_changed = true;
                        }
                    } else {
                        self.trade.cash.complete(ours, 0);
                    }
                    // (the items, FUN_10066e17: the trade inventory of the character addressed goes to its partner, slot
                    // by slot into the first free places: one's own is gone, the partner's comes)
                    if ours {
                        self.state.trade_items_gone();
                        self.trade.player = None;
                        self.pending.shop_changes.push(crate::shop::Change::Complete);
                    } else {
                        let come = self.trade.their_items.drain();
                        eprintln!("trade complete: {} of the partner's items come", come.len());
                        self.state.trade_items_come(come);
                    }
                }
                5 if item[0] == 0xc75b && item[2] == 0x6f => {
                    if let (Some(buying), Some(bought)) = (self.state.buying.as_mut(), self.trade.stock.get(item[3] as usize)) {
                        buying.push(*bought);
                    }
                    if let Some(row) = self.trade.rows.get(item[3] as usize) {
                        self.pending.shop_changes.push(crate::shop::Change::Bought(crate::shop::Row { item, ..row.clone() }));
                    }
                }
                // (one's own item: a partner's never comes so, and their place is not looked up in one's own inventory)
                5 if item[0] == n3::CHARACTER && item[1] == self.own && item[2] == 0x68 => {
                    if self.trade.booth.is_some() && !self.trade.sold.contains(&item[3]) {
                        self.trade.sold.push(item[3]);
                    }
                    if let Some(entry) = self.state.worn.iter().find(|e| e.slot == item[3]) {
                        let literacy = self.state.stats.get(&161).copied().unwrap_or(0);
                        let icon = |id: u32| self.gear_textures.get(mao_formats::item::ICON_TYPE, id).map(|x| std::sync::Arc::new(crate::gear::Icon { id, width: x.width as usize, height: x.height as usize, rgba: x.rgba }));
                        self.pending.shop_changes.push(crate::shop::Change::Sold(crate::shop::sold_row(&self.db, &icon, item, entry, self.trade.rates, literacy)));
                    }
                }
                6 => {
                    if item[0] == 0xc75b
                        && item[2] == 0x6f
                        && let (Some(buying), Some(back)) = (self.state.buying.as_mut(), self.trade.stock.get(item[3] as usize))
                        && let Some(at) = buying.iter().position(|i| i == back)
                    {
                        buying.remove(at);
                    }
                    if item[2] == 0x68 && item[1] == self.own {
                        self.trade.sold.retain(|place| *place != item[3]);
                    }
                    self.pending.shop_changes.push(crate::shop::Change::Removed(item));
                }
                4 if self.trade.booth.is_some() => {
                    self.state.buying = Some(Vec::new());
                    if !self.trade.sold.is_empty() {
                        self.state.worn.retain(|e| !self.trade.sold.contains(&e.slot));
                        self.state.inventory = Some(self.state.worn.clone());
                        self.trade.sold.clear();
                    }
                    self.pending.shop_changes.push(crate::shop::Change::Complete);
                    self.trade.reuse = Some(Instant::now() + Duration::from_millis(300));
                }
                _ => {}
            }
        }
    }

    /// A trade partner's item put in or taken out (the live trades of 2026-12-25): a `TemplateAction` (`35505644`)
    /// addressed as the client's own character ([`crate::shop::partner_note`]). In: the item, how many, and the place it
    /// had in the partner's inventory; it takes the first free slot of the partner's trade inventory, as it does on
    /// the server, and its row is kept under that slot (the page 0x6c), by which its taking out names it. Gamecode's
    /// `AddItem` (FUN_1006723d) does nothing for a partner's item, and `N3Msg_TradeGetInventory` reads the partner
    /// character's trade inventory, which this message fills.
    pub(super) fn trade_partner_item(&mut self, frame: &frame::Frame) {
        let Some(partner) = self.trade.player else { return };
        let Some(note) = Message::parse(frame).filter(|m| m.kind == 0x35505644 && m.identity == (0xc350, self.own)).and_then(|m| crate::shop::partner_note(&m.data)) else { return };
        match note {
            crate::shop::PartnerNote::In { ids, count, place } => {
                let slot = self.trade.their_items.put(crate::shop::TheirItem { ids, count, container: None });
                let icon = |id: u32| self.gear_textures.get(mao_formats::item::ICON_TYPE, id).map(|x| std::sync::Arc::new(crate::gear::Icon { id, width: x.width as usize, height: x.height as usize, rgba: x.rgba }));
                let row = crate::shop::partner_row(&self.db, &icon, [n3::CHARACTER, partner, 0x6c, slot], ids, count, false);
                eprintln!("trade: the partner put in {} x {}, QL {} (their place {place:#x}, their trade slot {slot})", row.count, row.name, row.quality);
                self.pending.shop_changes.push(crate::shop::Change::Bought(row));
            }
            crate::shop::PartnerNote::Out { slot } => self.partner_item_out(slot),
        }
    }

    /// The partner's item of a slot of their trade inventory is out (told twice, by the `TemplateAction` and by
    /// `Trade` 6: the second finds the slot empty).
    fn partner_item_out(&mut self, slot: u32) {
        if let (Some(partner), Some(_)) = (self.trade.player, self.trade.their_items.take(slot)) {
            eprintln!("trade: the partner took out the item of their trade slot {slot}");
            self.pending.shop_changes.push(crate::shop::Change::Removed([n3::CHARACTER, partner, 0x6c, slot]));
        }
    }

    /// A trade with a player is over without going through, or a new one begins: one's own items come back from the
    /// trade's inventory, and the partner's are forgotten.
    fn end_trade_items(&mut self) {
        self.state.trade_items_back();
        self.trade.their_items.drain();
    }

    /// The shop's and the trade's windows: what they ask for.
    ///
    /// A shop walked away from is left: its trade declined and its window closed, [`SHOP_REACH`] from where it was
    /// opened. This client's own rule, which the user wants (2026-12-16); the original's has none (`CLIENT_UI.md`, INV-001):
    /// there the trade ends by its Decline, by Escape, or by the server.
    pub(super) fn shop_commands(&mut self) {
        if self.trade.out_of_reach(self.position) {
            let _ = self.connection.send(&n3::trade_decline(self.own));
            self.end_shop();
        }
        while let Ok(command) = self.from_window.shop.try_recv() {
            match command {
                crate::shop::ShopCommand::Close => {
                    self.end_trade_items();
                    let _ = self.connection.send(&n3::trade_decline(self.own));
                    self.trade.leave_shop();
                    self.state.buying = None;
                    self.trade.player = None;
                    self.trade.cash.end();
                }
                // (a player trade: `N3Msg_TradeSetCash`, action 7 with the credits second; `N3Msg_TradeConfirm`, action 3)
                crate::shop::ShopCommand::Credits(credits) => {
                    eprintln!("trade: credits {credits} sent");
                    let _ = self.connection.send(&n3::trade(self.own, 7, [0, credits.clamp(0, u32::MAX as i64) as u32, 0, 0]));
                }
                crate::shop::ShopCommand::Confirm => {
                    eprintln!("trade: accept sent");
                    let _ = self.connection.send(&n3::trade(self.own, 3, [0, 0, 0, 0]));
                }
                // As captured: a stock item put in (action 5: the booth, 0x6f, the stock index); the echo lists it.
                crate::shop::ShopCommand::Buy(index) => {
                    if let Some(booth) = self.trade.booth {
                        let _ = self.connection.send(&n3::trade(self.own, 5, [booth.0, booth.1, 0x6f, index as u32]));
                    }
                }
                // As captured: one of your own items put in (action 5: yourself, the inventory page 0x68, the slot).
                crate::shop::ShopCommand::Sell(slot) => {
                    if self.trade.booth.or(self.trade.player.map(|p| (n3::CHARACTER, p))).is_some() {
                        if self.trade.player.is_some() {
                            eprintln!("trade: own place {slot:#x} put in, sent");
                        }
                        let _ = self.connection.send(&n3::trade(self.own, 5, [0xc350, self.own, 0x68, slot]));
                    }
                }
                // (action 6, as captured at a shop: the item as it went in; with a player the row is kept under the item's
                // slot in the trade's inventory, which is what takes it out)
                crate::shop::ShopCommand::Remove(item) => {
                    // (a test script's: one's own identity filled in)
                    let item = if item[0] == n3::CHARACTER && item[1] == 0 { [item[0], self.own, item[2], item[3]] } else { item };
                    if self.trade.player.is_some() {
                        eprintln!("trade: {:x}:{:x} taken out, sent", item[2], item[3]);
                    }
                    let _ = self.connection.send(&n3::trade(self.own, 6, item));
                }
                crate::shop::ShopCommand::Accept => {
                    let _ = self.connection.send(&n3::trade(self.own, 1, [0, 0, 0, 0]));
                }
            }
        }
        if self.trade.reuse.is_some_and(|t| Instant::now() >= t) {
            self.trade.reuse = None;
            if let Some(booth) = self.trade.booth {
                self.uses += 1;
                let _ = self.connection.send(&n3::use_object(self.own, self.uses, booth));
            }
        }
    }

    /// The open shop's trade is over, with its window: walked away from, or left behind with the playfield.
    pub(super) fn end_shop(&mut self) {
        if self.trade.booth.is_some() {
            self.trade.leave_shop();
            self.state.buying = None;
            self.pending.shop_changes.push(crate::shop::Change::Declined);
        }
    }

    /// What the player answers an NPC.
    pub(super) fn npc_chat_commands(&mut self) {
        while let Ok(command) = self.from_window.npc_chat.try_recv() {
            match command {
                crate::npcchat::Command::Answer(npc, k) => {
                    let _ = self.connection.send(&n3::npc_chat_answer(self.own, npc, k));
                }
                crate::npcchat::Command::Describe(npc) => {
                    let _ = self.connection.send(&n3::npc_chat_describe(self.own, npc));
                }
                crate::npcchat::Command::StartTrade(npc) => {
                    let _ = self.connection.send(&n3::npc_trade_start(self.own, npc));
                }
                crate::npcchat::Command::TradeItem(npc, slot, add) => {
                    let _ = self.connection.send(&n3::npc_trade_item(self.own, npc, if add { 0 } else { 1 }, slot));
                    self.state.npc_given.retain(|s| *s != slot);
                    if add {
                        self.state.npc_given.push(slot);
                    }
                }
                crate::npcchat::Command::FinishTrade(npc, credits, accept) => {
                    let _ = self.connection.send(&n3::npc_trade_finish(self.own, npc, credits, accept));
                    // (declined: everything is one's own again)
                    if !accept {
                        self.state.npc_given.clear();
                    }
                }
                // (Shop, GUI.dll 0x10058b34: `N3Msg_UseItem` on the NPC. The server opens the shop the NPC keeps, a
                // `(0xc75b, ..)` it has announced as the NPC's, with the shop's list; an NPC that keeps none answers
                // with the use's echo alone.)
                crate::npcchat::Command::Shop(npc) => {
                    self.uses += 1;
                    self.send_move(movement::HEADING);
                    let _ = self.connection.send(&n3::use_object(self.own, self.uses, npc));
                }
                crate::npcchat::Command::Close(npc) => {
                    let _ = self.connection.send(&n3::npc_chat_close(self.own, npc));
                    if self.chat_npc == Some(npc) {
                        self.chat_npc = None;
                    }
                }
            }
        }
    }
}
