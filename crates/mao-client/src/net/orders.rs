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

    /// A path to walk or run along (`FollowTarget`, `260f3671`), as Gamecode's `FollowTargetIIR_c` takes it (its handler
    /// FUN_1007382c, then `CharVehicle_t`'s FUN_1007034b):
    ///
    /// - a place of the creature's own that is not zero is where it is now: its drawn place is left to catch up
    ///   (`UpdateReconcilePos`) and it is put there (`SetRelPosRot`). Both types have it: type 1 as its first place;
    /// - the mode is the movement action it goes by, the switch to walking (0x18) or to running (0x19);
    /// - whom it follows is kept (type 1: itself; type 2: the identity sent, nobody when it names no dynel here);
    /// - a first place that is not zero: the creature is set on the ground under it (`walk_paths` does it, with
    ///   [`PATH_DROP`]), and the places after it are the ones to go by, up to the first zero one. With no second place the
    ///   first alone is kept, which the creature stands on already.
    ///
    /// A creature then goes by its places while it follows anyone, itself included, and stands when it follows nobody: a
    /// stop is a type 2 with no target. (Until 2026-12-19 type 2 was read by the protocol's description, which ends before
    /// its places: a creature was sent after its target at four metres, and since the live server always names the
    /// creature itself there, a pet sent by a path round a corner stood where it was until the next message; its place
    /// in a stop was not taken either.) A player goes after the one it follows instead (`Route::Chase`); the captures
    /// have no player sent this message.
    ///
    /// Not read here: the original leaves the mode and the path alone for a creature whose movement mode is sitting,
    /// rooted and the like (FUN_10070a2f giving 1, 8, 9, 0xb or 0xc), and for a player that is dead or follows a dead one.
    fn path_to_follow(&mut self, m: &Message) {
        let Some(f) = mao_net::n3::follow_target(m) else { return };
        let id = m.identity.1;
        // (the mode: whether it walks or runs there, and its movement mode with it)
        if f.mode == mao_net::n3::PATH_RUN {
            self.path_runs.insert(id);
            self.walk_modes.insert(id, false);
        } else {
            self.path_runs.remove(&id);
            if f.mode == mao_net::n3::PATH_WALK {
                self.walk_modes.insert(id, true);
            }
        }
        let zero = |p: &[f32; 3]| *p == [0.0; 3];
        let follows = (f.target.1 == self.own || self.entities.contains_key(&f.target.1)).then_some(f.target.1);
        // (the places to go by: those after the first, or the first alone when there is no second)
        let rest = if f.waypoints.get(1).is_some_and(|p| !zero(p)) { &f.waypoints[1..] } else { &f.waypoints[..] };
        let goals: Vec<[f32; 3]> = rest.iter().copied().take_while(|p| !zero(p)).collect();
        let player = self.names.get(&id).is_some_and(|n| n.1);
        let route = match follows {
            Some(target) if player => (target != id).then_some(Route::Chase(target)),
            Some(_) if !goals.is_empty() => Some(Route::Waypoints(goals)),
            _ => None,
        };
        if std::env::var_os("MAO_PATH_LOG").is_some() {
            eprintln!("combat: [{:.2}] {:#x} {} at {:?} follows {route:?}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64() % 1000.0), id, self.names.get(&id).map_or("?", |n| n.0.as_str()), f.start);
        }
        self.paths.remove(&id);
        if id == self.own {
            return;
        }
        let Some(&(at, _)) = self.entities.get(&id) else { return };
        let mut to = at;
        if !zero(&f.start) {
            to = f.start;
        }
        if let Some(first) = f.waypoints.first().filter(|p| !zero(p)) {
            to = *first;
            self.to_ground.insert(id);
        }
        if to != at {
            // (drawn where it was, to catch up: `reconcile`)
            let drawn = self.drawn_place(id, at);
            self.drawn.insert(id, drawn);
            if let Some(e) = self.entities.get_mut(&id) {
                e.0 = to;
            }
        }
        if let Some(route) = route {
            self.paths.insert(id, route);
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
