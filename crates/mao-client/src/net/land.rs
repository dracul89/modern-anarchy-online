//! The land: tower sites, cities and their signals, the places one can travel to.
//!
//! `World::add` hands every message to `add_land`; each method here takes the one it is for and leaves the rest.

use super::*;

impl World {
    pub(super) fn add_land(&mut self, m: &Message) {
        self.towers_told(m);
        self.tower_changed(m);
        self.cities_told(m);
        self.destinations_told(m);
        self.city_signal(m);
        self.city_advantages(m);
        self.grid_destinations(m);
    }

    /// The playfield's tower sites (`LandControl_t`: FUN_1012a1f4 replaces the list), a tower destroyed or planted
    /// (FUN_1012b350), its houses (FUN_101304d5).
    fn towers_told(&mut self, m: &Message) {
        if m.kind == mao_net::landcontrol::ALL_TOWERS {
            if let Some(list) = mao_net::landcontrol::all_towers(&m.data) {
                self.tower_playfield = m.identity.1;
                self.towers.insert(m.identity.1, list);
                self.towers_changed = true;
            }
        }
    }

    /// One tower of the playfield's sites destroyed, planted or changed.
    fn tower_changed(&mut self, m: &Message) {
        if m.kind == mao_net::landcontrol::TOWER_UPDATE
            && let Some((site, planted)) = mao_net::landcontrol::tower_update(&m.data)
        {
            mao_net::landcontrol::apply_update(self.towers.entry(self.tower_playfield).or_default(), site, planted);
            self.towers_changed = true;
        }
    }

    /// The playfield's cities.
    fn cities_told(&mut self, m: &Message) {
        if m.kind == mao_net::landcontrol::ALL_CITIES
            && let Some(blob) = mao_net::landcontrol::all_cities(&m.data)
        {
            // (the message is the playfield's the character has just come into: its houses are the ones to draw. The whole
            // of a list that has any is written to the log: the captures have none, and a test wants one.)
            if !blob.is_empty() {
                eprintln!("city: the houses' list of {:x}:{:x}, {} bytes: {}", m.identity.0, m.identity.1, blob.len(), blob.iter().map(|b| format!("{b:02x}")).collect::<String>());
            }
            match mao_net::landcontrol::houses(&blob) {
                Some(houses) if houses != self.houses => {
                    self.houses = houses;
                    self.houses_changed = true;
                }
                Some(_) => {}
                None => eprintln!("city: the houses' list does not hold its count"),
            }
            self.cities.insert(m.identity.1, blob);
        }
    }

    /// The list of places a fight may take one to.
    fn destinations_told(&mut self, m: &Message) {
        if m.kind == mao_net::destinations::DESTINATION_LIST {
            self.destinations = mao_net::destinations::parse(&m.data);
            // (FUN_10125055 reads it, FUN_101250c3 applies it once its playfield is there: `apply_fight_updates`)
            self.fight_updates.extend(self.destinations.clone());
        }
    }

    /// `AOTransportSignalIIR_c`: a city's signals (`mao_net::city`). The houses' changes are for everyone in the
    /// playfield; the session's are heard between its opening and its close only (the receivers Gamecode's
    /// FUN_1012be1d registers as code 5 is taken, which is taken only with no session open). The original also
    /// holds the opening's `CityID_t` against the playfield's own; here the server's is taken as it comes. (Every
    /// signal goes to the log whole: no capture has one.)
    fn city_signal(&mut self, m: &Message) {
        if m.kind == mao_net::city::TRANSPORT_SIGNAL {
            use mao_net::city::Signal;
            let signal = mao_net::city::signal(&m.data);
            eprintln!("city: signal {signal:?} ({} bytes: {})", m.data.len(), m.data.iter().map(|b| format!("{b:02x}")).collect::<String>());
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
            match signal {
                Some(Signal::HouseAdded(house)) => {
                    if !self.houses.contains(&house) {
                        self.houses.push(house);
                        self.houses_changed = true;
                        self.city_map_due = true;
                    }
                }
                Some(Signal::HouseRemoved(x, z)) => {
                    let before = self.houses.len();
                    self.houses.retain(|h| h.tile() != (x, z));
                    self.houses_changed |= self.houses.len() != before;
                    self.city_map_due = true;
                }
                Some(Signal::DemolishStarted(x, z)) => {
                    for house in self.houses.iter_mut().filter(|h| h.tile() == (x, z)) {
                        house.flag = true;
                    }
                    self.city_map_due = true;
                }
                Some(open @ Signal::Open { .. }) => {
                    if self.city.is_none() {
                        self.city = crate::cityterminal::Session::open(&open);
                        self.city_changed = true;
                        self.city_map_due = true;
                    }
                }
                Some(Signal::Close(_)) => self.city_changed |= self.city.take().is_some(),
                Some(other) => {
                    if let Some(session) = self.city.as_mut() {
                        self.city_changed |= session.apply(&other, now);
                    }
                }
                None => {}
            }
        }
    }

    /// `CityAdvantagesIIR_t` (Gamecode FUN_10038e61), for the client's own character: a line for each advantage,
    /// numbered from 1: the item as a link and after it text category 1000's `ActiveAdvantage` or
    /// `DisabledAdvantage`.
    fn city_advantages(&mut self, m: &Message) {
        if m.kind == mao_net::city::ADVANTAGES && m.identity == (0xc350, self.own) {
            for (n, a) in mao_net::city::advantages(&m.data).unwrap_or_default().iter().enumerate() {
                let name = template_name(a.low).unwrap_or_else(|| format!("Item {}", a.low));
                let state = crate::feedback::texts().and_then(|t| t.named(1000, if a.active { "ActiveAdvantage" } else { "DisabledAdvantage" })).unwrap_or(if a.active { " (active)" } else { " (disabled)" });
                let plain = format!("{}) {name}{state}", n + 1);
                let markup = format!("{}) <a href=\"itemref://{}/{}/{}\">{}</a>{state}", n + 1, a.low, a.high, a.quality, name.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;"));
                self.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, plain).with_markup("", &markup));
            }
        }
    }

    /// `GridDestinationSelectIIR_t` (Gamecode FUN_10129529), for a character: the list and its token are kept and the
    /// teleport target window comes up. (The whole message goes to the log: the first one seen was kept in part only,
    /// and a test wants one.)
    fn grid_destinations(&mut self, m: &Message) {
        if m.kind == mao_net::grid::DESTINATION_SELECT && m.identity.0 == 0xc350 {
            eprintln!("grid: the destinations' list for {:x}:{:x}, {} bytes: {}", m.identity.0, m.identity.1, m.data.len(), m.data.iter().map(|b| format!("{b:02x}")).collect::<String>());
            match mao_net::grid::parse(&m.data) {
                Some(list) => {
                    self.grid_token = list.token.clone();
                    self.grid_list = Some(list);
                }
                None => eprintln!("grid: the list does not read"),
            }
        }
    }
}
