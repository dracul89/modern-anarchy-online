//! Coming to a playfield: the playfield's announcement and the server's clock.
//!
//! `World::add` hands every message to `add_arrival`; each method here takes the one it is for and leaves the rest.

use super::*;

impl World {
    pub(super) fn add_arrival(&mut self, m: &Message) {
        self.playfield_entered(m);
        self.clock_told(m);
    }

    /// The playfield the character comes to ([`Message::arrival`]): what belonged to the one before goes.
    fn playfield_entered(&mut self, m: &Message) {
        if let Some(arrival) = m.arrival() {
            eprintln!("playfield message: identity ({:x},{:x}) -> playfield {} at {:?}", m.identity.0, m.identity.1, arrival.0, arrival.1);
            // (inside an owned building every locked door lets through: `door_may_pass`)
            self.owned_inside = m.owned_building().is_some();
            // (an owned building's inside, an organisation city's house: the whole message goes to the log, of which the
            // first one seen was kept in part only)
            if m.data.get(18..22) == Some(&[0, 0, 0xc7, 0x9d]) {
                eprintln!("  an owned building's inside: {:?}; the message's {} bytes: {}", m.owned_building(), m.data.len(), m.data.iter().map(|b| format!("{b:02x}")).collect::<String>());
            }
            // (a generated building, a mission dungeon: its rooms stand in for the template playfield's)
            let building = m.generated();
            if let Some(b) = &building {
                // (the whole message too: `MAO_GENERATED=<it>` draws the same building off the game)
                eprintln!("  a generated building: {} x {} blocks, floor step {}, template {}, {} rooms; the message's {} bytes: {}", b.width, b.height, b.floor_step, b.template, b.rooms.len(), m.data.len(), m.data.iter().map(|b| format!("{b:02x}")).collect::<String>());
            }
            self.in_generated = building.is_some();
            // (and the doors told of before are another playfield's: numbered by their last byte, one of them would stand
            // for a door of this building)
            if self.in_generated {
                self.door_ids.clear();
            }
            crate::set_generated(building);
            if std::env::var_os("MAO_TRACE_ALL").is_some() {
                eprintln!("  playfield message data {}", m.data.iter().map(|b| format!("{b:02x}")).collect::<String>());
            }
            self.arrival = Some(arrival);
            self.pets.clear();
            self.count_pets();
            self.instance_runs = m.instance_runs();
            if std::env::var_os("MAO_COMBAT_LOG").is_some() && !self.instance_runs.is_empty() {
                eprintln!("instance runs: {:x?}", self.instance_runs);
            }
            // (set down where it comes back to life: the white of its death clears, and nothing of the death is left on
            // it: it is no dead body, and its health is what the server tells from here on)
            if std::mem::take(&mut self.own_dead) {
                crate::whiteout::clear();
                let own = self.own;
                self.dead.remove(&own);
                self.bodies.remove(&own);
                self.corpses.remove(&own);
                self.health.remove(&own);
                self.last_hp.remove(&own);
            }
        }
    }

    /// The server's clock ([`Message::game_time`]).
    fn clock_told(&mut self, m: &Message) {
        if let Some((seconds, period, day, server_time)) = m.game_time() {
            self.game_clock.set(seconds);
            self.game_clock.set_day(day);
            self.game_clock.set_server_time(server_time);
            // (the perk window's untraining timer counts in the server's time)
            self.perks_changed = true;
            let (hour, minute) = self.game_clock.time();
            eprintln!("game time: {hour:02}:{minute:02} (period {period}, day {day}, server time {server_time})");
        }
    }
}
