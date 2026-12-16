//! Where the server puts or sends a character: paths, teleports, places, turns and stops.
//!
//! `World::add` hands every message to `add_orders`; each method here takes the one it is for and leaves the rest.

use super::*;

impl World {
    pub(super) fn add_orders(&mut self, m: &Message) {
        self.queue_told(m);
        self.path_to_follow(m);
        self.teleported(m);
        self.place_set(m);
        self.turned_to(m);
        self.stopped(m);
    }

    /// The place in the queue for a playfield ([`n3::queue_place`]).
    fn queue_told(&mut self, m: &Message) {
        if let Some(place) = n3::queue_place(m) {
            eprintln!("battlestation queue: place {place}");
            self.queue_place = Some(place);
        }
    }

    /// A path to walk or run along (`FollowTarget`, `260f3671`).
    fn path_to_follow(&mut self, m: &Message) {
        if m.kind == 0x260f3671 {
            if let Ok(p) = mao_net::schema::Schema::global().parse_n3(m.kind, &m.data) {
                let kind = p.value.get("Type").and_then(mao_net::schema::Value::as_int).unwrap_or(0);
                let info = p.value.get("Info");
                // (the byte after the kind: whether it walks or runs there)
                if p.value.get("Unknown1").and_then(mao_net::schema::Value::as_int) == Some(mao_net::n3::PATH_RUN as i64) {
                    self.path_runs.insert(m.identity.1);
                } else {
                    self.path_runs.remove(&m.identity.1);
                }
                // (that byte is the walk or run mode's movement type, 0x18 or 0x19: the creature goes in that mode)
                match p.value.get("Unknown1").and_then(mao_net::schema::Value::as_int) {
                    Some(k) if k == mao_net::n3::PATH_WALK as i64 => {
                        self.walk_modes.insert(m.identity.1, true);
                    }
                    Some(k) if k == mao_net::n3::PATH_RUN as i64 => {
                        self.walk_modes.insert(m.identity.1, false);
                    }
                    _ => {}
                }
                let vector = |v: &mao_net::schema::Value| -> Option<[f32; 3]> {
                    let f = |n: &str| match v.get(n) {
                        Some(mao_net::schema::Value::Float(x)) => Some(*x as f32),
                        _ => None,
                    };
                    Some([f("X")?, f("Y")?, f("Z")?])
                };
                let path = match kind {
                    1 => match info.and_then(|i| i.get("Waypoints")) {
                        Some(mao_net::schema::Value::List(points)) => Some(Route::Waypoints(points.iter().filter_map(vector).collect())),
                        _ => None,
                    },
                    2 => info.and_then(|i| i.get("Target")).and_then(|t| t.get("Instance")).and_then(mao_net::schema::Value::as_int).map(|t| Route::Chase(t as u32)),
                    _ => None,
                };
                if std::env::var_os("MAO_PATH_LOG").is_some() {
                    eprintln!("combat: [{:.2}] {:#x} {} follows {path:?}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64() % 1000.0), m.identity.1, self.names.get(&m.identity.1).map_or("?", |n| n.0.as_str()));
                }
                match path {
                    Some(Route::Waypoints(mut points)) if m.identity.1 != self.own && !points.is_empty() => {
                        // (the first place is where the server has it now: it starts from there)
                        let start = points.remove(0);
                        if let Some(e) = self.entities.get_mut(&m.identity.1) {
                            e.0 = start;
                        }
                        self.paths.insert(m.identity.1, Route::Waypoints(points));
                    }
                    Some(path) if m.identity.1 != self.own => {
                        self.paths.insert(m.identity.1, path);
                    }
                    _ => {
                        self.paths.remove(&m.identity.1);
                    }
                }
            }
        }
    }

    /// `N3Teleport` (`43197d22`, N3.dll's `n3TeleportIIR_t::Activate` 0x10029f87): within the playfield (the proxy's instance
    /// zero: a generated mission's move, `c7a0`) any dynel is put at the destination with the rotation at once; one going
    /// elsewhere is left alone (its `Despawn` follows), except one's own character, whose playfield stops for the zoning
    /// (`StartTeleport` → `n3Playfield_t::StopPlayfield` 0x1000ccbd: every dynel in it dies; the redirect and the playfield
    /// message follow). Nothing is sent back: `ToClientDynelAlive` (Gamecode 0x10015c4a) only tells the client's own modules.
    fn teleported(&mut self, m: &Message) {
        if let Some(t) = mao_net::n3::teleport(m) {
            let id = m.identity.1;
            // (`PollStatus` 0x10029e60: only a dynel the client has)
            if t.within_playfield() && (self.entities.contains_key(&id) || id == self.own) {
                self.paths.remove(&id);
                self.rotations.insert(id, t.rotation);
                self.entities.entry(id).or_insert((t.position, 0)).0 = t.position;
                if id == self.own {
                    self.own_teleport = Some((t.position, t.rotation));
                }
            } else if !t.within_playfield() && id == self.own {
                self.playfield_stopped = Some(Instant::now());
                let own = self.own;
                self.entities.retain(|&e, _| e == own);
                self.paths.clear();
                self.fighting.retain(|&e, _| e == own);
            }
        }
    }

    /// `SetPos` (`195e496e`, `SetPosIIR_c`: reader FUN_1007733b, handler FUN_100773a3): a lead byte, the place, a byte
    /// (the place becomes the last allowed one), an int and a byte. The handler puts the dynel there with the rotation
    /// it has (`SetRelPosRot`), the client's own character like any other, and says `Feedback_CrowdLimiting` to the
    /// client's own when the int is set. (Until 2026-11-15 the place was read from the first byte on, a byte early:
    /// a creature the server set down went to a place of numbers like 6e-39, the world's corner; and the client's
    /// own character was not moved at all.)
    fn place_set(&mut self, m: &Message) {
        if m.kind == 0x195e496e && m.data.len() >= 13 {
            let f = |at: usize| f32::from_be_bytes(m.data[at..at + 4].try_into().unwrap());
            let p = [f(1), f(5), f(9)];
            if p.iter().all(|v| v.is_finite() && v.abs() < 1.0e6) {
                self.paths.remove(&m.identity.1);
                if m.identity.1 == self.own {
                    let q = self.rotations.get(&self.own).copied().unwrap_or([0.0, 0.0, 0.0, 1.0]);
                    self.entities.entry(self.own).or_insert((p, 0)).0 = p;
                    self.own_teleport = Some((p, q));
                    if m.data.len() >= 18 && m.data[14..18] != [0; 4] {
                        self.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, crate::feedback::plain("Feedback_CrowdLimiting")));
                    }
                } else if let Some(e) = self.entities.get_mut(&m.identity.1) {
                    e.0 = p;
                }
            }
        }
    }

    /// `SetWantedDirection` (`60201d0e`, aosharp's name): a character turned to face a direction (a byte, then x y z: the
    /// Arete Landing capture's NPCs, `bf800000 0 0` and the like), facing along `(sin h, cos h)` as the rotations do.
    fn turned_to(&mut self, m: &Message) {
        if m.kind == 0x60201d0e && m.data.len() >= 13 && m.identity.1 != self.own {
            let f = |at: usize| f32::from_be_bytes(m.data[at..at + 4].try_into().unwrap());
            let (x, z) = (f(1), f(9));
            if x != 0.0 || z != 0.0 {
                let h = x.atan2(z);
                self.rotations.insert(m.identity.1, [0.0, (h / 2.0).sin(), 0.0, (h / 2.0).cos()]);
            }
        }
    }

    /// `StopMovingCmd` (`742e2314`): a character stops where it is, so the path it was walked along ends.
    fn stopped(&mut self, m: &Message) {
        if m.kind == 0x742e2314 && m.identity.1 != self.own {
            self.paths.remove(&m.identity.1);
        }
    }
}
