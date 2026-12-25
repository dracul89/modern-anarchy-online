//! The items: used on something, dropped, combined, split, taken, put and worn.

use super::*;

impl Play {
    /// An item used on something in the world (`N3Msg_UseItemOnItem`: action 5 of the use message).
    pub(super) fn use_on_and_drop(&mut self, keys: &Input) {
        if keys.use_on.0 != self.seen.use_on {
            self.seen.use_on = keys.use_on.0;
            self.uses += 1;
            let (item, target) = (keys.use_on.1, keys.use_on.2);
            let message = self.state.item_used_on(self.own, self.uses, item, target);
            eprintln!("items: {item:x?} used on {target:x?} (sent for {:x?})", self.state.used(target.0, target.1));
            let _ = self.connection.send(&message);
        }
        // An item put on the ground (`N3Msg_DropItem`): `DropTemplateIIR_t`, which no capture has. Said in the
        // log, with whatever the server answers going to the message log as any message does.
        if keys.drop.0 != self.seen.drop {
            self.seen.drop = keys.drop.0;
            eprintln!("items: dropping {:x?} at {:?} (DropTemplateIIR_t, never captured)", keys.drop.1, keys.drop.2);
            let _ = self.connection.send(&n3::drop_template(self.own, keys.drop.1, keys.drop.2));
        }
    }

    /// Items combined, joined and split, deleted or used in their bags.
    pub(super) fn stacks_and_tradeskills(&mut self, keys: &Input) {
        // (a tradeskill combine: the server answers with the result and deletes what it used up)
        if keys.combine.0 != self.seen.combine {
            self.seen.combine = keys.combine.0;
            let _ = self.connection.send(&n3::use_item_on_item(self.own, (0x68, keys.combine.1), (0x68, keys.combine.2)));
        }
        // (two stacks made one: asked of the server, whose answer, the same action, is what joins them here
        // (`N3Msg_JoinItems` 0x1001bb2a only sends))
        if keys.join.0 != self.seen.join {
            self.seen.join = keys.join.0;
            let _ = self.connection.send(&n3::join_items(self.own, (0x68, keys.join.1), (0x68, keys.join.2)));
        }
        // (a stack split: made here at once, as the original makes it before it tells the server (`N3Msg_SplitItem`
        // 0x1001bd13 calls FUN_1004a2bf, then sends): the new stack at the backpack's first free place)
        if keys.split.0 != self.seen.split {
            self.seen.split = keys.split.0;
            let (_, place, count) = keys.split;
            if crate::places::split_entry(&mut self.state.worn, place, count, inventory::BACKPACK_FIRST, crate::gear::PACK_SLOTS).is_some() {
                let _ = self.connection.send(&n3::split_item(self.own, (0x68, place), count));
                self.pending.gear = Some(crate::gear::from_entries(&self.db, &self.gear_textures, &self.state.worn, self.state.stats.get(&0x36).copied().unwrap_or(1)));
            }
        }
        // (the same two inside a bag of one's own: an item of a bag is `(0x6b, handle << 16 | place)`, `Chest_t`'s
        // FUN_1007e3e3; the join waits for the server's answer, the split is made here first: `World::split_in_bag`)
        if keys.bag_join.0 != self.seen.bag_join {
            self.seen.bag_join = keys.bag_join.0;
            let (_, handle, onto, held) = keys.bag_join;
            let _ = self.connection.send(&n3::join_items(self.own, (0x6b, handle << 16 | (onto & 0xffff)), (0x6b, handle << 16 | (held & 0xffff))));
        }
        if keys.bag_split.0 != self.seen.bag_split {
            self.seen.bag_split = keys.bag_split.0;
            let (_, handle, place, count) = keys.bag_split;
            if self.state.split_in_bag(handle, place, count).is_some() {
                let _ = self.connection.send(&n3::split_item(self.own, (0x6b, handle << 16 | (place & 0xffff)), count));
            }
        }
        // (an item of a container window destroyed, after its question: `N3Msg_DeleteItem` with the item's own
        // identity, when it is still that item there; nothing is taken out here: the server's answer does it)
        if keys.bag_delete.0 != self.seen.bag_delete {
            self.seen.bag_delete = keys.bag_delete.0;
            let (_, handle, place, low, high) = keys.bag_delete;
            match self.state.delete_target(handle, place, low, high) {
                Some(item) => {
                    eprintln!("[{:6.1}] deleting the item {:x}:{:x} ({low}/{high})", self.clock.elapsed().as_secs_f32(), item.0, item.1);
                    let _ = self.connection.send(&n3::delete_item_at(self.own, item, low, high));
                }
                None => eprintln!("[{:6.1}] not deleting place {place} of the container {handle:#x}: it is no longer the item {low}/{high}", self.clock.elapsed().as_secs_f32()),
            }
        }
        // (an item of one's own backpack used where it is, a right click in its window: Gamecode `N3Msg_UseItem`
        // sends the use message with the item's own identity, `(0x6b, handle << 16 | place)`, as for an item of the
        // inventory. A Shadowlands key opens its door from the bag so; until 2026-11-23 it was taken out instead.)
        if keys.bag_use.0 != self.seen.bag_use {
            self.seen.bag_use = keys.bag_use.0;
            let (_, handle, place) = keys.bag_use;
            if self.state.bags.values().any(|b| b.handle == handle && b.entries.iter().any(|e| e.slot == place)) {
                eprintln!("[{:6.1}] using place {place} of the bag {handle:#x}", self.clock.elapsed().as_secs_f32());
                self.uses += 1;
                let _ = self.connection.send(&n3::use_object(self.own, self.uses, (0x6b, handle << 16 | (place & 0xffff))));
            }
        }
        // An item destroyed: asked of the server (Gamecode `N3Msg_DeleteItem` 0x1001c864); the item leaves the window
        // when the server answers with the same action (0x70 above). Not a worn one
        // (`Feedback_ItemsMustBeUnequippedToBeDeleted`, FUN_100474a9) nor a bag whose contents are known and not
        // empty (the bag's `Chest_t` with items, FUN_1002a398: `Todeleteabagyoumustremoveallcontents`).
        if keys.delete.0 != self.seen.delete {
            self.seen.delete = keys.delete.0;
            let place = keys.delete.1;
            if let Some(entry) = self.state.worn.iter().find(|e| e.slot == place).cloned() {
                let full_bag = entry.is_bag() && self.state.bags.get(&entry.container).is_some_and(|b| !b.entries.is_empty());
                match delete_refusal(place, full_bag) {
                    Some(name) => self.state.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, crate::feedback::plain(name))),
                    None => {
                        let _ = self.connection.send(&n3::delete_item(self.own, place, entry.low_id, entry.high_id));
                    }
                }
            }
        }
    }

    /// The open container: emptied, put into, taken from.
    pub(super) fn containers(&mut self, keys: &Input) {
        // A corpse that just opened is emptied when the setting says so.
        if let Some((handle, places)) = self.state.fresh_corpse.take() {
            if keys.auto_loot {
                // (as many as the backpack has free places for, as clicks would take them; the rest stay)
                for place in places {
                    if !self.state.hold_place() {
                        self.state.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, crate::feedback::plain("Feedback_InventoryFull")));
                        break;
                    }
                    let _ = self.connection.send(&n3::take_from_container(self.own, handle, place));
                }
            }
        }
        // An inventory item put into the open container.
        if keys.put.0 != self.seen.put {
            self.seen.put = keys.put.0;
            let (_, kind, id, from) = keys.put;
            // (into the bank: `N3Msg_ContainerAddItem` on the bank's container, named with the character's instance)
            let id = if kind == crate::loot::BANK { self.own } else { id };
            let _ = self.connection.send(&n3::container_add_item(self.own, (kind, id), (0x68, from)));
        }
        // An item of one own backpack put into another (`N3Msg_ContainerAddItem(bag, item)`, Gamecode 0x10028433, with
        // the item named by its container: `(0x6b, handle << 16 | place)`). Asked only for an item that is there and of
        // a backpack whose list is here (the original's `N3Msg_GetContainerInventoryList` not null); nothing moves here
        // until the server's `ContainerAddItem` comes, so a move it does not take leaves the item where it is.
        if keys.across.0 != self.seen.across {
            self.seen.across = keys.across.0;
            let (_, handle, place, kind, id) = keys.across;
            if self.state.may_cross(handle, place, (kind, id)) {
                let _ = self.connection.send(&n3::container_add_item(self.own, (kind, id), (0x6b, handle << 16 | (place & 0xffff))));
            }
        }
        // An item taken from the open container.
        if keys.take.0 != self.seen.take {
            self.seen.take = keys.take.0;
            let (_, handle, place) = keys.take;
            let places: Vec<u32> = vec![place];
            // (the bank's items by its own way of naming them: only when it is the bank's window that asks, handle 0)
            let bank = self.state.loots.iter().find(|l| l.identity.0 == crate::loot::BANK && l.handle == handle).map(|l| l.entries.clone());
            // (out of the overflow: `N3Msg_MoveItemToInventory((0x6e, place), 1, 0x6f)`, Gamecode 0x10027bac; nothing
            // moves here until the server's `ContainerAddItem` comes, and with a full inventory nothing is sent)
            let overflow = self.state.loots.iter().any(|l| l.identity.0 == crate::loot::OVERFLOW && l.handle == handle);
            // (`N3Msg_MoveItemToInventory`, Gamecode 0x10027bac: with no free place in the inventory from 0x40 on the
            // game says `Feedback_InventoryFull` and nothing is sent, whatever the item comes out of: a corpse, a
            // chest, the bank, the overflow. Until 2026-11-15 a corpse's item was asked for all the same. A place is
            // held for the take until the server answers, as the original moves the item in at once: `hold_place`.)
            let room = self.state.hold_place();
            if !room && !places.is_empty() {
                self.state.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, crate::feedback::plain("Feedback_InventoryFull")));
                // (the window took the item out at the click: shown again, as it never left)
                self.state.loot_changed = true;
                self.state.bags_changed = true;
            }
            for place in places.into_iter().filter(|_| room) {
                if overflow {
                    let _ = self.connection.send(&n3::move_to_inventory(self.own, (crate::loot::OVERFLOW, place), 0x6f));
                    continue;
                }
                match &bank {
                    // (`N3Msg_MoveItemToInventory` with the item's place in the bank, `BankByRef` (0x69), as aosharp's
                    // clientless `Bank` names its items)
                    Some(entries) => {
                        let item = entries.iter().find(|e| e.slot == place).map_or((0x69, place), |e| (0x69, e.slot));
                        let _ = self.connection.send(&n3::move_to_inventory(self.own, item, 0x6f));
                    }
                    None => {
                        let _ = self.connection.send(&n3::take_from_container(self.own, handle, place));
                    }
                }
            }
        }
    }

    /// An item dragged to another place: ask the server, and show the change at once; the server's refusal takes it back
    /// (`World::moves_asked`).
    /// (the moves a use asked for go one at a time: the next only when the server has answered the one before and a
    /// moment after it. The user's log of a jetpack swapped for a key: the key's wearing, sent in the turn after
    /// the jetpack's taking off, was never answered and the key came back. A wear place still taken when its turn
    /// comes, the taking off refused, ends the swap.)
    /// (the wear check of the item in hand at every wear place, for the wear window to ask at once: again when
    /// another is taken up, and twice a second while it is held, as the character changes)
    pub(super) fn move_items(&mut self, keys: &Input) {
        match crate::gear::held() {
            Some(held) if self.wear_verdict.is_none_or(|(place, at): (u32, Instant)| place != held || at.elapsed() >= Duration::from_millis(500)) => {
                crate::gear::set_wear_verdict(Some((held, self.state.refused_wear_places(held, &self.db))));
                self.wear_verdict = Some((held, Instant::now()));
            }
            None if self.wear_verdict.is_some() => {
                crate::gear::set_wear_verdict(None);
                self.wear_verdict = None;
            }
            _ => {}
        }
        let mut wanted_move = None;
        if (self.state.moves_asked.is_empty() && self.wear_gate.elapsed() >= Duration::from_millis(600)) || self.wear_gate.elapsed() >= Duration::from_secs(3) {
            if let Some((from, to)) = self.wear_by_use.pop_front() {
                if to < inventory::BACKPACK_FIRST && self.state.worn.iter().any(|w| w.slot == to) {
                    self.wear_by_use.clear();
                } else {
                    wanted_move = Some((from, to));
                    self.wear_gate = Instant::now();
                }
            }
        }
        if keys.mv.0 != self.seen.moved {
            self.seen.moved = keys.mv.0;
            wanted_move = Some((keys.mv.1, keys.mv.2));
        }
        if let Some((from, to)) = wanted_move {
            // (the requirements' "On Target" reads the selection: `World::selected`)
            self.state.selected = self.target;
            // (to a wear place only what may be worn there: the original asks itself before it asks the server; and
            // nothing on or off while the equipment is locked)
            let refusal = self.state.move_refusal(from, to, &self.db);
            for say in refusal.iter().flatten() {
                self.state.game_lines.push(say.line());
            }
            if refusal.is_some() {
                // (the window shows the move as it is made: the list again puts the item back where it was)
                self.pending.gear = Some(crate::gear::from_entries(&self.db, &self.gear_textures, &self.state.worn, self.state.stats.get(&0x36).copied().unwrap_or(1)));
            } else if let Some(i) = self.state.worn.iter().position(|e| e.slot == from) {
                let _ = self.connection.send(&n3::move_item(self.own, from, to));
                let other = self.state.worn.iter().position(|e| e.slot == to);
                if let Some(j) = other {
                    self.state.worn[j].slot = from;
                }
                self.state.worn[i].slot = to;
                self.state.moves_asked.push((from, to, other.is_some()));
                self.state.mods_dirty = true;
                self.pending.gear = Some(crate::gear::from_entries(&self.db, &self.gear_textures, &self.state.worn, self.state.stats.get(&0x36).copied().unwrap_or(1)));
            }
        }
    }
}
