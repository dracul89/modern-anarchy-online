//! The hotbar's items.

use super::*;

impl Play {
    /// A hotbar item: use the inventory slot it sits in.
    pub(super) fn fire(&mut self, keys: &Input) {
        if keys.fire.0 != self.seen.fire {
            self.seen.fire = keys.fire.0;
            // (a bag the player uses is one with a window, whatever looked into it before)
            if let Some(bag) = self.state.worn.iter().find(|e| e.slot == keys.fire.1 && e.is_bag()).map(|e| e.container) {
                self.state.silent_bags.remove(&bag);
            }
            // (Gamecode's `N3Msg_UseItem` 0x10028883: an own item whose `Can` flags (stat 30) lack 8, "use", is not used
            // at all: one in the backpack is worn, one that is worn is taken off into the backpack, both as a move; an
            // item that can go nowhere is left alone.)
            let item = self.state.worn.iter().find(|e| e.slot == keys.fire.1 && !e.is_bag()).cloned();
            let unusable = item.as_ref().is_some_and(|e| template_stat(e.low_id, 30).is_some_and(|can| can & 8 == 0));
            if let (true, Some(e)) = (unusable, item) {
                let taken = |place: u32| self.state.worn.iter().any(|w| w.slot == place);
                let to = if e.slot >= inventory::BACKPACK_FIRST {
                    // (the wear page from stat 76: 1 the weapons' places, 2 the clothes' sixteen on, 3 and 5 the implants'
                    // thirty-two on; the place is stat 88's alone, whatever is worn there: `N3Msg_UseItem` asks
                    // `N3Msg_IsItemPossibleToWear` of that place and takes what is on it off first)
                    let stat = |k: u32| template_stat(e.low_id, k).unwrap_or(0);
                    let base = match stat(76) {
                        1 => Some(0u32),
                        2 => Some(16),
                        3 | 5 => Some(32),
                        _ => None,
                    };
                    base.map(|base| base.wrapping_add(stat(88) as u32))
                } else {
                    (inventory::BACKPACK_FIRST..inventory::BACKPACK_FIRST + 30).find(|&p| !taken(p))
                };
                // (before anything moves the original asks whether the item can be worn there, or taken off:
                // `N3Msg_IsItemPossibleToWear` and `...ToUnWear` at the head of each branch of `N3Msg_UseItem`. A no
                // ends the use with the check's own line and nothing is touched. Until 2026-11-18 the check was
                // asked only when the item's own move came up, after the worn one had been taken off: the user's
                // mission belt, refused for its Computer Literacy, left the old belt in the backpack. What is on
                // the place is given to the check, which judges the character without it: `World::wear_refusal`.)
                self.state.selected = self.target;
                let wearing = e.slot >= inventory::BACKPACK_FIRST;
                let refusal = to.and_then(|to| {
                    if equipment_locked(LOCK_EQUIPMENT.load(std::sync::atomic::Ordering::Relaxed), &crate::gear::equipment_locked, e.slot, to) {
                        return Some(vec![Say::Named("Feedback_EquipmentLocked")]);
                    }
                    let off = self.state.worn.iter().find(|w| w.slot == to);
                    if wearing { self.state.wear_refusal(&e, to, &self.db, off) } else { self.state.unwear_refusal(e.slot, to) }
                });
                for say in refusal.iter().flatten() {
                    self.state.game_lines.push(say.line());
                }
                let to = to.filter(|_| refusal.is_none());
                // (a place that is taken is emptied first: what is worn there goes into the backpack's first free place,
                // then the item is worn, FUN_10047732 / FUN_1004b3ee before the move in `N3Msg_UseItem`; one move a turn)
                if let Some(to) = to {
                    if e.slot >= inventory::BACKPACK_FIRST && taken(to) {
                        match (inventory::BACKPACK_FIRST..inventory::BACKPACK_FIRST + 30).find(|&p| p != e.slot && !taken(p)) {
                            Some(free) => self.wear_by_use.push_back((to, free)),
                            None => self.state.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, crate::feedback::plain("Feedback_InventoryFull"))),
                        }
                    }
                    self.wear_by_use.push_back((e.slot, to));
                }
                match &refusal {
                    Some(says) => eprintln!("items: the use of place {} (item {}) is refused before any move: {says:?}", e.slot, e.low_id),
                    None => eprintln!("items: the use of place {} (item {}) is a move: {:?}", e.slot, e.low_id, self.wear_by_use),
                }
            } else if item.as_ref().is_some_and(|e| self.state.use_on_tower(e, &self.db, self.target)) {
                eprintln!("items: the use of place {} is refused: a friend's item at a tower", keys.fire.1);
                self.state.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, crate::feedback::plain("Feedback_MolecularStructurePreventsUse")));
            } else if let Some(says) = item.as_ref().and_then(|e| self.state.use_refusal(e, &self.db)) {
                // (the item's own check before its use, Gamecode FUN_10081767: short of the use's requirements the
                // client says so and sends nothing)
                eprintln!("items: the use of place {} (item {:?}) is refused by its requirements: {says:?}", keys.fire.1, item.as_ref().map(|e| e.low_id));
                for say in &says {
                    self.state.game_lines.push(say.line());
                }
            } else {
                if crate::gear::traced() {
                    eprintln!("items: the use of place {} sent to the server", keys.fire.1);
                }
                self.uses += 1;
                let _ = self.connection.send(&n3::use_object(self.own, self.uses, (0x68, keys.fire.1)));
            }
        }
    }
}
