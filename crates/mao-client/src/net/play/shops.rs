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
                    self.trade.rows = stock.iter().map(|s| crate::shop::Row { item: [0; 4], name: s.name.clone(), icon: s.icon.clone(), count: 1, quality: s.quality, price: s.price, rarity: s.rarity }).collect();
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
    pub(super) fn trade_message(&mut self, frame: &frame::Frame) {
        if let Some(m) = Message::parse(frame).filter(|m| m.kind == 0x36284f6e && (m.identity == (0xc350, self.own) || Some(m.identity.1) == self.trade.player || self.trade.cash.awaits(m.identity.1)) && m.data.len() >= 22) {
            let word = |i: usize| u32::from_be_bytes(m.data[6 + 4 * i..10 + 4 * i].try_into().unwrap());
            let item = [word(0), word(1), word(2), word(3)];
            let naming = |who: u32| item[0] == n3::CHARACTER && item[1] == who;
            match m.data[5] {
                0 if self.trade.booth == Some((item[0], item[1])) && m.identity.1 == self.own => self.trade.begun = true,
                // (Open naming another character: a trade with a player, `N3Msg_TradeStart` or theirs)
                0 if item[0] == n3::CHARACTER && item[1] != self.own && self.trade.booth.is_none() => {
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
                3 if self.trade.player.is_some() && naming(self.own) => self.pending.shop_changes.push(crate::shop::Change::Confirmed { ours: true }),
                1 | 3 if self.trade.player.is_some_and(naming) => self.pending.shop_changes.push(crate::shop::Change::Confirmed { ours: false }),
                2 if self.trade.player.is_some() => {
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
                    if ours {
                        self.trade.player = None;
                        self.pending.shop_changes.push(crate::shop::Change::Complete);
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
                5 if item[0] == n3::CHARACTER && item[2] == 0x68 => {
                    if self.trade.booth.is_some() && item[1] == self.own && !self.trade.sold.contains(&item[3]) {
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
                    if item[2] == 0x68 {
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
                        let _ = self.connection.send(&n3::trade(self.own, 5, [0xc350, self.own, 0x68, slot]));
                    }
                }
                // (action 6, as captured: the item as it went in)
                crate::shop::ShopCommand::Remove(item) => {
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
