//! The item finder's record of what the character has.

use super::*;

impl Play {
    /// The item finder's "Look into my bags": each bag not seen into yet is used, half a second apart, and kept
    /// without a window (`silent_bags`).
    pub(super) fn look_into_bags(&mut self) {
        if crate::itemindex::take_scan() {
            self.index.scan = self.state.worn.iter().filter(|e| e.is_bag() && e.slot >= inventory::BACKPACK_FIRST && !self.state.bags.contains_key(&e.container)).map(|e| (e.slot, e.container)).collect();
        }
        if self.index.scanned.elapsed() > Duration::from_millis(500)
            && let Some((place, identity)) = self.index.scan.pop_front()
        {
            self.index.scanned = Instant::now();
            if self.state.worn.iter().any(|e| e.slot == place && e.container == identity) && !self.state.bags.contains_key(&identity) {
                self.state.silent_bags.insert(identity);
                self.uses += 1;
                let _ = self.connection.send(&n3::use_object(self.own, self.uses, (0x68, place)));
            }
        }
    }

    /// The item index: what the character carries is written down when it has changed (looked at every few
    /// seconds), so that the item finder knows it while another character is played. While the view over all
    /// bags is up (`allbags.rs`), which shows the record, it is looked at twice a second.
    pub(super) fn item_index(&mut self) {
        if self.index.checked.elapsed() > Duration::from_millis(500) && (self.index.checked.elapsed() > Duration::from_secs(3) || crate::itemindex::take_watched()) {
            self.index.checked = Instant::now();
            let bank = self.state.loots.iter().find(|l| l.identity.0 == crate::loot::BANK);
            let signature = {
                use std::hash::{Hash, Hasher};
                let mut h = std::collections::hash_map::DefaultHasher::new();
                for e in self.state.worn.iter().chain(self.state.bags.values().flat_map(|b| b.entries.iter())).chain(bank.into_iter().flat_map(|b| b.entries.iter())) {
                    (e.slot, e.container, e.low_id, e.high_id, e.quality, e.count).hash(&mut h);
                }
                // (a bag of the bank looked into: its contents are part of what is written down)
                if let Some(bank) = bank {
                    for l in self.state.loots.iter().filter(|l| bank.entries.iter().any(|e| e.is_bag() && e.container == l.identity)) {
                        for e in &l.entries {
                            (l.identity, e.slot, e.low_id, e.high_id, e.quality, e.count).hash(&mut h);
                        }
                    }
                }
                (self.state.bags.len(), bank.is_some()).hash(&mut h);
                h.finish()
            };
            if signature != self.index.signature && !self.state.worn.is_empty() {
                self.index.signature = signature;
                let mut item = |e: &inventory::Entry| crate::itemindex::Item {
                    low: e.low_id,
                    high: e.high_id,
                    quality: e.quality,
                    count: u32::from(e.count).max(1),
                    name: self.index.names.entry(e.low_id).or_insert_with(|| template_name(e.low_id).unwrap_or_else(|| format!("item #{}", e.low_id))).clone(),
                };
                let worn: Vec<crate::itemindex::Item> = self.state.worn.iter().filter(|e| e.slot < inventory::BACKPACK_FIRST).map(&mut item).collect();
                let carried: Vec<crate::itemindex::Item> = self.state.worn.iter().filter(|e| e.slot >= inventory::BACKPACK_FIRST).map(&mut item).collect();
                let bags: Vec<crate::itemindex::Bag> = self.state
                    .worn
                    .iter()
                    .filter(|e| e.is_bag() && e.slot >= inventory::BACKPACK_FIRST)
                    .map(|e| crate::itemindex::Bag { place: e.slot, template: e.low_id, name: item(e).name, contents: self.state.bags.get(&e.container).map(|b| b.entries.iter().map(&mut item).collect()) })
                    .collect();
                // (the bank's own items, and its bags: what a bag holds is known while it is open, among one's own
                // bags or in a container window)
                let banked: Option<(Vec<crate::itemindex::Item>, Vec<crate::itemindex::Bag>)> = bank.map(|b| {
                    let items = b.entries.iter().map(&mut item).collect();
                    let bags = b
                        .entries
                        .iter()
                        .filter(|e| e.is_bag())
                        .map(|e| {
                            let held = self.state.bags.get(&e.container).or_else(|| self.state.loots.iter().find(|l| l.identity == e.container));
                            crate::itemindex::Bag { place: e.slot, template: e.low_id, name: item(e).name, contents: held.map(|h| h.entries.iter().map(&mut item).collect()) }
                        })
                        .collect();
                    (items, bags)
                });
                let dimension = std::env::var("MAO_SERVER").unwrap_or_else(|_| session::RUBI_KA.to_string());
                if let Some(name) = self.state.names.get(&self.own).map(|n| n.0.clone()) {
                    crate::itemindex::record(&name, &dimension, worn, carried, bags, banked);
                }
            }
        }
    }
}
