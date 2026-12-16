//! The cities: a city's houses, the controller's map and its window.

use super::*;

impl Play {
    /// A city's houses came (or changed): into the playfield's scene and collision. When the playfield's own scene
    /// has not gone to the viewer yet, the usual case since the list comes right after the playfield's message,
    /// they are added to it; else the playfield is read again with them.
    pub(super) fn city_houses(&mut self) {
        if std::mem::take(&mut self.state.houses_changed) && (self.houses_drawn || !self.state.houses.is_empty()) {
            let fresh = !self.houses_drawn && self.pending.scene.is_some() && Arc::get_mut(&mut self.land.collision).is_some() && self.land.zones.as_mut().is_none_or(|z| Arc::get_mut(z).is_some());
            if fresh {
                if let (Some(scene), Some(c)) = (self.pending.scene.as_mut(), Arc::get_mut(&mut self.land.collision)) {
                    crate::houses::add(&self.db, &self.state.houses, scene, c, self.land.zones.as_mut().and_then(Arc::get_mut));
                }
            } else {
                match load_area_with(&self.game_dir, &self.db, self.current, Some(&self.textures)) {
                    Ok(mut area) => {
                        crate::houses::add(&self.db, &self.state.houses, &mut area.scene, &mut area.collision, area.zones.as_mut().and_then(Arc::get_mut));
                        self.land.collision = Arc::new(area.collision);
                        self.land.zones = area.zones;
                        self.state.animated_statels = Arc::new(area.animated);
                        self.pending.scene = Some(area.scene);
                        self.pending.keep_camera = true;
                    }
                    Err(e) => eprintln!("city: the playfield could not be read again for its houses: {e}"),
                }
            }
            self.houses_drawn = !self.state.houses.is_empty();
        }
        // The controller's map: the city's houses, the backpack's building items and the playfield's zones.
        if std::mem::take(&mut self.state.city_map_due)
            && let Some(city) = self.state.city.as_ref().map(|s| s.city.city.1)
        {
            let backpack: Vec<(u32, u32)> = self.state.worn.iter().filter(|e| e.slot >= inventory::BACKPACK_FIRST).map(|e| (e.slot, e.low_id)).collect();
            self.pending.city_map = Some(crate::houses::map_data(&self.db, self.current, city, &self.state.houses, &backpack, &template_stat));
        }
    }

    /// The city controller's window (`mao_net::city`): its close request, the list of the city's advantages
    /// (`N3Msg_OrgShowCity`: the organisation command 0x1f with no target and no text) and the cloaking
    /// device's switch. Each names the city by the number the session's opening gave.
    pub(super) fn city_window(&mut self, keys: &Input) {
        if keys.city.0 != self.seen.city {
            self.seen.city = keys.city.0;
            if let Some(city) = self.state.city.as_ref().map(|s| s.city.city.1) {
                use crate::cityterminal::Command;
                eprintln!("city: the window asks {:?} (city {city:#x})", keys.city.1);
                let _ = match keys.city.1 {
                    Command::Close => self.connection.send(&mao_net::city::close_session(self.own, city)),
                    Command::Advantages => self.connection.send(&n3::org_command(self.own, mao_net::city::ORG_SHOW_CITY, (0, 0), 0, "", false)),
                    Command::ToggleCloak => self.connection.send(&mao_net::city::toggle_cloak(self.own, city)),
                    // (`ClientRequestBuy`, the buying dialog's Purchase: the city's number alone)
                    Command::Buy => self.connection.send(&mao_net::city::buy(self.own, city)),
                    // (`ClientRequestDemolish`: the house's tile as the playfield's list has it)
                    Command::Demolish(x, z) => self.connection.send(&mao_net::city::demolish(self.own, city, (x, z))),
                    // (`ClientRequestBuild` for each waiting house, the headquarters first: its template, its tile,
                    // its turn and the building item by its place in the inventory, `(0x68, place)`)
                    Command::Construct => {
                        let builds: Vec<crate::citymap::Build> = std::mem::take(&mut *crate::cityterminal::BUILDS.lock().unwrap_or_else(|e| e.into_inner()));
                        for b in &builds {
                            eprintln!("city: build template {:#x} on tile ({}, {}) turned {} with the item of place {}", b.template, b.tile.0, b.tile.1, b.rotation, b.slot);
                            let _ = self.connection.send(&mao_net::city::build(self.own, city, (mao_formats::house::KIND, b.template), b.tile, b.rotation, (0x68, b.slot)));
                        }
                        Ok(())
                    }
                };
            }
        }
    }
}
