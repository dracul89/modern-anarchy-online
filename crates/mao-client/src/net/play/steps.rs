//! The character's own movement: walking, jumping, flying and swimming.

use super::*;

const JUMP_SPEED: f32 = 7.0;
const GRAVITY: f32 = 10.0;

impl Play {
    /// A target that is gone, and the seat that holds the character.
    pub(super) fn before_moving(&mut self, keys: &mut Input) {
        if self.target.is_some_and(|t| self.state.position_of(t).is_none()) {
            self.target = None;
            let _ = self.connection.send(&n3::set_target(self.own, 0));
        }
        // Nothing is selected on entering, and the server is told so: a character whose client went without
        // logging out stands in the world for a while with the target it had, and a session that takes it over
        // would have its targetless casts (a buff meant for oneself) land on that target. Seen live 2026-11-10; the
        // original sends its selection whenever it changes (`N3Msg_SelectedTarget`), what it does on entering was
        // not read.
        if !self.shown.target {
            self.shown.target = true;
            let _ = self.connection.send(&n3::set_target(self.own, 0));
        }
        // A seated character stays seated until the sit key (the user's word for the original, 2026-11-11; until then
        // any movement key stood it up here). It turns on the spot and does not move: in the original's table of
        // movement transitions (Gamecode FUN_1006cb58) only the sit toggle's `LeaveSit` (0x25) ends the sit mode, the
        // turns (cases 9 to 0xe) are taken in any mode, and the sit mode's vehicle has the lowest top speed there is
        // (FUN_1006f9eb gives mode 8 the constant the walking modes use as their floor). The gate every movement
        // passes first, `N3Msg_MovementChanged` asking `CharMovementStatus_t`'s slot 3 (FUN_1006c6f4), refuses in the
        // sit mode (8) the moves and sidesteps (1 to 8) and the jump (0xf), and takes the turns (9 to 0xe) and the
        // getting up (0x25): nothing is sent and nothing moves.
        // (each press and release of forward, back or a sidestep in the sit mode raises the tip event
        // `OnMovementWhileSitting`: GUI.dll `SlotMovementForward` 0x100289f5 and its twins send AFCM 0xe3,
        // `MovementWhileSittingMessage` 0x1002888f; sleeping and lounging are modes 0xb and 0xc, no tip there)
        let move_keys = (keys.forward, keys.back, keys.strafe);
        if self.sitting && move_keys != self.seen.move_keys && !self.state.resting.contains_key(&self.own) {
            crate::tips::trigger("OnMovementWhileSitting", "");
        }
        self.seen.move_keys = move_keys;
        if self.sitting {
            (keys.forward, keys.back, keys.strafe, keys.jump) = seated_keys(keys.forward, keys.back, keys.strafe, keys.jump);
        }
    }

    /// One step of the character's.
    pub(super) fn step(&mut self, keys: &mut Input) -> Step {
        // Walk: integrate the position and tell the server.
        let dt = self.last_tick.elapsed().as_secs_f32();
        self.last_tick = Instant::now();
        // (the mouse's steering: how far it turned the character this pass, for the message below)
        let steered = keys.face.map(|face| (face - self.heading + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI);
        let (side, mouse_message) = mouse_turn(self.motion.mouse_side, steered);
        self.motion.mouse_side = side;
        if let Some(face) = keys.face {
            self.heading = face;
        }
        let walk = keys.forward as i8 - keys.back as i8;
        // The walk/run toggle (`MOVEMENT_TOGGLEWALK`): the mode changes and the server hears the switch (0x18, 0x19).
        if std::mem::take(&mut self.state.mech_run) {
            self.state.own_walking = false;
            self.send_move(movement::RUN_MODE);
        }
        if keys.walk_toggle != self.seen.walk_toggle {
            // (walk and run are among the actions fly mode marks unusable: the key says so and changes nothing; in a
            // mech `N3Msg_MovementChanged` drops the switch to walking, 0x18, so a mech runs)
            self.seen.walk_toggle = keys.walk_toggle;
            if self.state.own_flying {
                self.pending.messages.push(crate::feedback::plain("Feedback_ActionIsNotAvailable"));
                self.send_move(if self.state.own_walking { movement::WALK_MODE } else { movement::RUN_MODE });
            } else if !(self.state.mechs.contains_key(&self.own) && !self.state.own_walking) {
                self.state.own_walking = !self.state.own_walking;
                self.send_move(if self.state.own_walking { movement::WALK_MODE } else { movement::RUN_MODE });
            }
        }
        // (what the pairs' tiles follow: `actions::shown_number`)
        crate::actions::set_toggles(crate::actions::Toggles {
            fighting: self.state.fighting.contains_key(&self.own),
            sitting: self.sitting,
            walking: self.state.own_walking,
            sneaking: self.state.sneaking.contains(&self.own),
            camping: crate::ui::CAMP.lock().unwrap_or_else(|e| e.into_inner()).is_some(),
            crawling: self.state.own_crawling,
        });
        self.heading += keys.turn as f32 * turn_rate(&self.state.stats, walk != 0 || keys.strafe != 0) * dt;
        // (fighting, the character turns to its target while it stands: `Facing`; any steering counts as moving)
        if let Some(target_at) = self.state.fighting.get(&self.own).and_then(|&t| self.state.position_of(t)) {
            let steering = walk != 0 || keys.turn != 0 || keys.strafe != 0 || keys.face.is_some() || self.motion.airborne;
            self.heading = self.state.facings.entry(self.own).or_default().step(self.heading, self.position, target_at, steering, dt);
        } else {
            self.state.facings.remove(&self.own);
        }
        // (a sidestep on its own shows a polymorph's rolling or sidestepping animation)
        self.state.strafing.insert(self.own, if walk == 0 { keys.strafe.signum() } else { 0 });
        self.state.backing.insert(self.own, walk < 0);
        // (a sneaking character does not tell the vicinity that it is away: `afk.rs`)
        crate::afk::SNEAKING.store(self.state.sneaking.contains(&self.own), std::sync::atomic::Ordering::Relaxed);
        let flying = self.flight();
        let (top_speed, back_speed) = self.speeds(flying);
        // (`CharVehicle_t`'s steering, FUN_10071537: pushed along the facing, forwards or back, with the maximum force, which
        // FUN_1006f9eb makes `2 × mass × the maximum speed`, so full speed comes in half a second; a stop or a change of
        // direction halts it at once, `Vehicle_t::Halt` from the stop transition FUN_1006f0ac and `SetDirection`)
        let top = if walk > 0 { top_speed } else { back_speed };
        // (turned since the last step, by the mouse, the keys or the fight's facing: the velocity turns with it,
        // `vehicle_turned`)
        if self.heading != self.motion.stepped_heading {
            self.motion.velocity = vehicle_turned(self.motion.velocity, self.heading, self.motion.pushed);
        }
        self.motion.stepped_heading = self.heading;
        self.motion.velocity = vehicle_step(self.motion.velocity, self.heading, walk, self.motion.pushed, top, dt);
        self.motion.pushed = walk;
        // Walls stop the step (sliding along them where one axis is free).
        // Strafing adds a step to the right of the heading; diagonals aren't faster.
        let sideways = keys.strafe as f32 * top_speed;
        let (mut vx, mut vz) = (self.motion.velocity[0] + self.heading.cos() * sideways, self.motion.velocity[1] - self.heading.sin() * sideways);
        let total = (vx * vx + vz * vz).sqrt();
        if total > top_speed {
            (vx, vz) = (vx * top_speed / total, vz * top_speed / total);
        }
        let speed = (vx * vx + vz * vz).sqrt() * if walk < 0 { -1.0 } else { 1.0 };
        self.flight_switched(flying);
        self.cross_rooms(keys);
        let elevation = if flying { keys.pitch } else { 0.0 };
        // (`MAO_FLY_TRACE=1`: where the flying character is, every second; with the message log on, every third)
        if flying && (std::env::var_os("MAO_FLY_TRACE").is_some() && self.fly_traced.elapsed() >= Duration::from_secs(1) || crate::settings::LOG_MESSAGES.load(std::sync::atomic::Ordering::Relaxed) && self.fly_traced.elapsed() >= Duration::from_secs(3)) {
            self.fly_traced = Instant::now();
            eprintln!("flight: height {:.2} at ({:.1}, {:.1}), pitch {:.2}, speed ({:.2}, {:.2}), walk {walk}", self.position[1], self.position[0], self.position[2], keys.pitch, self.motion.velocity[0], self.motion.velocity[1]);
        }
        self.reports.pitch = elevation;
        // (in a mech, `N3Msg_MovementChanged` drops the jump, 0xf, while stat 662 is set)
        let in_mech = self.state.stats.get(&MECH_STAT).copied().unwrap_or(0) != 0;
        let start_jump = (keys.jump || std::mem::take(&mut self.autoplay_jump)) && !self.motion.was_jumping && !self.motion.airborne && !self.state.swimming.contains(&self.own) && !flying && !in_mech;
        self.motion.was_jumping = keys.jump;
        // The original's vehicle where the playfield has its collision surfaces (`vehicle.rs`: `Vehicle_t::Run` and
        // `EnsureSurfaceAlignment` against `n3TilemapSurface_t`); the client's own steps elsewhere (a generated dungeon,
        // or noclip).
        let surface = self.land.zones.clone().filter(|_| !keys.noclip).map(|z| crate::vehicle::Ground { zones: z, terrain: self.land.terrain.clone().map(|t| {
            let s = t.height_scale;
            (t, s)
        }), offset: 0.0 });
        if flying {
            self.fly(keys, walk, sideways, top_speed, elevation, dt);
        } else if let Some(surface) = surface.as_ref() {
            self.run_vehicle(surface, [vx, vz], dt, start_jump);
        } else {
            self.step_by_collision(keys, [vx, vz], dt, start_jump);
        }
        // Standing at a booth?
        if let Some(b) = self.land.booths.iter().find(|b| ((b[0] - self.position[0]).powi(2) + (b[2] - self.position[2]).powi(2)).sqrt() < 4.0) {
            self.near_booth = Some((self.land.playfield, *b, Instant::now()));
        }
        self.trace_step(walk);
        Step { dt, walk, speed, elevation, jumped: start_jump, mouse_message }
    }

    /// Flying (fly mode 7). The original switches to it when the server's spell list runs spell 0xcf92 on the character
    /// and back when that list ends (FUN_100a8107; `spelllist::Outcome::Fly`, kept in `flying`). Where no list came
    /// (whether the server sends one for something worn, or at login and after zoning, was not seen) the client reads
    /// the same spell itself: in a running program (`nano_flying`) or in the wear event of something worn, a Ganimedes
    /// jetpack or a Yalmaha (`item::worn_grants_flight`; the worn places are those under the backpack's first, 64).
    /// (by the places the server has agreed to, not by a move still asked: `worn_flight`)
    pub(super) fn flight(&mut self) -> bool {
        self.state.tower_flight_ends(self.position);
        // (the server took the own character out of the sneak mode, `World::leave_sneak`: the movement that leaves it)
        if std::mem::take(&mut self.state.sneak_left) {
            self.send_move(0x24);
        }
        let worn_flight = worn_flight(&self.state.worn, &self.state.moves_asked, &mut |template| {
            *self.flight_items.entry(template).or_insert_with(|| self.db.get(mao_formats::resource::Id { kind: mao_formats::item::TEMPLATE, instance: template }).ok().flatten().is_some_and(|d| mao_formats::item::worn_grants_flight(&d)))
        });
        // (`MAO_FORCE_FLY=1`: flight without a program or an item, to try the flying itself on a character that has neither)
        let worn_flight = worn_flight || std::env::var_os("MAO_FORCE_FLY").is_some();
        // (what ended a flight of these, `end_flight`, holds until neither has the spell; then the next one flies again)
        if !self.state.nano_flying && !worn_flight {
            self.state.flight_cut = false;
        }
        let worn_flight = worn_flight && !self.state.flight_cut;
        let nano_flying = self.state.nano_flying && !self.state.flight_cut;
        let listed_flight = self.state.flying.contains(&self.own);
        if (nano_flying || worn_flight || listed_flight) != self.state.own_flying {
            eprintln!("flight: {} (the server's spell list {}, a program {}, a worn item {})", if self.state.own_flying { "off" } else { "on" }, listed_flight, nano_flying, worn_flight);
        }
        self.state.own_flying = nano_flying || worn_flight || listed_flight;
        self.state.own_flying
    }

    /// The speeds forward and back.
    pub(super) fn speeds(&mut self, flying: bool) -> (f32, f32) {
        // (the speeds the original moves at, from the character's RunSpeed and health; fly mode has its own, forwards,
        // backwards and sideways alike, whatever the walk/run toggle says)
        let speed_stats = self.state.own_moving_stats();
        if flying {
            let s = fly_speed(&speed_stats);
            (s, s)
        } else if self.state.swimming.contains(&self.own) {
            let s = swim_speed(&speed_stats);
            (s, s)
        } else if self.state.own_walking || self.state.sneaking.contains(&self.own) {
            (WALK_SPEED, WALK_SPEED)
        } else {
            movement_speeds(&speed_stats)
        }
    }

    /// The switch to fly mode (FUN_1006e4f8): falling off and the body lifted half a metre as it starts (`SetRelPos` by
    /// 0x1015e0e4); the vehicle faces its motion (`Vehicle_t`'s orientation mode 4, FUN_1000c616), so going forward
    /// follows the elevation the right button gave it.
    /// (whoever sits when its fly mode is switched gets up first, as the fly spell has it, FUN_100a8107; the
    /// server is told nothing by the original either)
    pub(super) fn flight_switched(&mut self, flying: bool) {
        if flying != self.motion.was_flying && self.sitting {
            self.sitting = false;
            self.state.stand_up(self.own);
        }
        // The switch also makes effect 2000 (a kind-1006 flare, `_GfxControlFlare1_t`) at the lifted body, in the
        // colour 0xfff0e0ff (`CreateEffect2` and `SetColor`, the effect handler's category 0x20 set first); the
        // original's switch is the same for every character, so another one new in fly mode makes it too.
        if flying != self.motion.was_flying {
            self.motion.was_flying = flying;
            if flying {
                self.position[1] += FLY_LIFT;
                self.state.placed_effects.push((FLY_FLASH, self.position, Some(FLY_FLASH_COLOUR)));
            }
            (self.motion.airborne, self.motion.vy) = (false, 0.0);
            self.motion.body_reset = true;
        }
        let others_flying: std::collections::BTreeSet<u32> = self.state.flying.iter().copied().filter(|&id| id != self.own).collect();
        for &id in others_flying.difference(&self.seen.others_flying) {
            if let Some(mut at) = self.state.position_of(id) {
                at[1] += FLY_LIFT;
                self.state.placed_effects.push((FLY_FLASH, at, Some(FLY_FLASH_COLOUR)));
            }
        }
        self.seen.others_flying = others_flying;
    }

    /// The rooms: the character crosses from one to another only through a door that lets it (`IsDynelRoomTransitionAllowed`);
    /// the step that would have taken it elsewhere is undone. The rooms it can see are told to the viewer when they change.
    pub(super) fn cross_rooms(&mut self, keys: &Input) {
        if let Some(interior) = &self.rooms.interior {
            self.rooms.state.register(interior, &self.state.door_slots);
            let now = Instant::now();
            let keys_held = self.state.keys_held();
            let open = |n: u8| self.state.doors_open.get(&n).is_some_and(|until| *until > now);
            // (`Door_t`'s FUN_1007fc97: any door that is not locked, shut or not; a locked one asks)
            let passable = |n: u8| self.state.approach_doors.contains(&n) || door_may_pass(self.state.door_stats.get(&n).copied().unwrap_or_default(), true, &|key| keys_held.contains(&key), self.state.owned_inside);
            // (a place the server gave is no step: the room there is the character's, door or no door)
            if std::mem::take(&mut self.rooms.placed) {
                self.rooms.state.placed();
            }
            self.position = self.rooms.state.step(interior, self.position, keys.noclip, &passable);
            let shown = self.rooms.state.shown(interior, now, &open);
            if shown != self.rooms.shown {
                self.rooms.shown = shown.clone();
                self.pending.rooms_shown = Some(shown);
            }
        }
    }

    /// A step in the air of a flyer.
    pub(super) fn fly(&mut self, keys: &Input, walk: i8, sideways: f32, top_speed: f32, elevation: f32, dt: f32) {
        // (forward and back along the pitched facing, the sidestep level; no gravity; walls stop it and the ground
        // holds it up)
        let (rise_share, level_share) = elevation.sin_cos();
        let forward = self.motion.velocity[0].hypot(self.motion.velocity[1]) * if walk < 0 { -1.0 } else { 1.0 };
        let (mut lx, mut lz, mut climb) = (self.motion.velocity[0] * level_share + self.heading.cos() * sideways, self.motion.velocity[1] * level_share - self.heading.sin() * sideways, forward * rise_share);
        // (the fly speed is the vehicle's top speed, `SetMaxVel`, for the whole of its motion: a sidestep while going
        // forward is no faster, as on the ground)
        let total = (lx * lx + lz * lz + climb * climb).sqrt();
        if total > top_speed {
            (lx, lz, climb) = (lx * top_speed / total, lz * top_speed / total, climb * top_speed / total);
        }
        let (dx, dz) = (lx * dt, lz * dt);
        if keys.noclip || !self.land.collision.blocked(self.position[0] + dx, self.position[2] + dz, self.position[1], 0.4, 1.8, 0.5) {
            (self.position[0], self.position[2]) = (self.position[0] + dx, self.position[2] + dz);
        }
        self.position[1] += climb * dt;
        let floor = if keys.noclip { f32::MIN } else { self.land.collision.floor(self.position[0], self.position[2], self.position[1], 0.6, 0.6).unwrap_or(f32::MIN) };
        self.position[1] = self.position[1].max(ground(&self.land.terrain, self.position).max(floor));
        (self.motion.base, self.motion.rise, self.motion.offset) = (self.position[1], 0.0, 0.0);
        self.motion.airborne = false;
    }

    /// The original's vehicle on the playfield's collision surfaces.
    pub(super) fn run_vehicle(&mut self, surface: &crate::vehicle::Ground, velocity: [f32; 2], dt: f32, start_jump: bool) {
        let mut events = Vec::new();
        if start_jump {
            // (the jump's height, FUN_10058994: (Strength + Agility) / 200 + 1, at least 0.5, the sum held to 800
            // unless stat 215 is set; the body's scale, stat 360 in hundredths)
            let stat = |n: u32| self.state.stats.get(&n).copied().unwrap_or(0) as f32;
            let mut sum = stat(16) + stat(17);
            if sum > 800.0 && stat(215) == 0.0 {
                sum = 800.0;
            }
            let height = (sum / 200.0 + 1.0).max(0.5);
            let scale = if stat(360) > 0.0 { stat(360) / 100.0 } else { 1.0 };
            self.motion.body.jump(surface, self.position, height, scale, &mut events);
            self.motion.jumping = true;
        }
        if std::mem::take(&mut self.motion.body_reset) {
            self.motion.body = crate::vehicle::Body::default();
        }
        self.motion.body.run(surface, &mut self.position, velocity, dt, &mut events);
        self.motion.airborne = self.motion.body.falling;
        (self.motion.base, self.motion.rise, self.motion.offset) = (self.position[1], 0.0, 0.0);
        for event in events {
            match event {
                // (`LandNow`'s callback, FUN_1006f442: the jump's stop when the character was jumping)
                crate::vehicle::Event::Landed(_) if self.motion.jumping => {
                    self.motion.jumping = false;
                }
                crate::vehicle::Event::Swim | crate::vehicle::Event::LeaveSwim => {
                    let swim = event == crate::vehicle::Event::Swim;
                    if swim {
                        self.state.swimming.insert(self.own);
                    } else {
                        self.state.swimming.remove(&self.own);
                    }
                    if self.tracing {
                        eprintln!("[{:7.2}] {} at ({:.2}, {:.2}, {:.2})", self.clock.elapsed().as_secs_f32(), if swim { "swimming" } else { "out of the water" }, self.position[0], self.position[1], self.position[2]);
                    }
                    self.reports.last = Instant::now();
                    self.send_move(if swim { movement::SWIM_MODE } else { movement::LEAVE_SWIM });
                }
                _ => {}
            }
        }
    }

    /// The client's own step, where the playfield has no collision surfaces.
    pub(super) fn step_by_collision(&mut self, keys: &Input, [vx, vz]: [f32; 2], dt: f32, start_jump: bool) {
        let (dx, dz) = (vx * dt, vz * dt);
        // (a blocked step slides along the walls in the way, the part of it into them taken off, before an axis alone is tried)
        let slide = if keys.noclip || !self.land.collision.blocked(self.position[0] + dx, self.position[2] + dz, self.motion.base + self.motion.rise, 0.4, 1.8, 0.5) {
            (0.0, 0.0)
        } else {
            self.land.collision.wall_normal(self.position[0] + dx, self.position[2] + dz, self.motion.base + self.motion.rise, 0.4, 1.8, 0.5).map_or((0.0, 0.0), |n| {
                let into = dx * n[0] + dz * n[1];
                if into < 0.0 { (dx - into * n[0], dz - into * n[1]) } else { (0.0, 0.0) }
            })
        };
        for (tx, tz) in [(dx, dz), slide, (dx, 0.0), (0.0, dz)] {
            if tx == 0.0 && tz == 0.0 {
                continue;
            }
            let (nx, nz) = (self.position[0] + tx, self.position[2] + tz);
            if keys.noclip || !self.land.collision.blocked(nx, nz, self.motion.base + self.motion.rise, 0.4, 1.8, 0.5) {
                (self.position[0], self.position[2]) = (nx, nz);
                break;
            }
        }
        if self.motion.airborne {
            self.motion.rise += self.motion.vy * dt;
            self.motion.vy -= GRAVITY * dt;
        }
        if start_jump {
            (self.motion.airborne, self.motion.vy) = (true, JUMP_SPEED);
        }
        // Stand on the ground or on a floor or step within reach.
        // (In the air the surfaces under the feet count too: a jump clears a rock and lands on top of it.)
        let height = self.motion.base + self.motion.rise;
        let floor = if keys.noclip { f32::MIN } else { self.land.collision.floor(self.position[0], self.position[2], height, 0.6, if self.motion.airborne { self.motion.rise + 0.6 } else { 0.6 }).unwrap_or(f32::MIN) };
        self.motion.base = (ground(&self.land.terrain, self.position) + self.motion.offset).max(floor);
        self.motion.rise = height - self.motion.base;
        if self.motion.airborne && self.motion.vy <= 0.0 && self.motion.rise <= 0.0 {
            (self.motion.airborne, self.motion.rise) = (false, 0.0);
        } else if !self.motion.airborne || self.motion.rise < 0.0 {
            self.motion.rise = 0.0;
        }
        let previous_height = self.position[1];
        self.position[1] = self.motion.base + self.motion.rise;
        // Swimming (Vehicle.dll `Vehicle_t::EnsureSurfaceAlignment` 0x1000d1aa, its liquid mode 0): the liquid where the
        // character is (`LiquidMediumData_t::m_vLiquidHeight`, from the surface's `GetLiquidSurfaceHeight`); with the feet
        // under its surface plus 0.1 (`_DAT_100127a8`), more than 1.19 (+0x100, `_DAT_100127a4`) between the surface and
        // the ground is swimming and holds the feet at the surface less 0.01 (`_DAT_100124e0`), less is wading; out of it,
        // or wading, swimming ends. The vehicle's in-liquid flag (+0x120) changing makes the character ask for the swim
        // mode (0x1a; FUN_10044aac) or to leave it (0x23), which the server hears.
        let swimming = self.state.swimming.contains(&self.own);
        let probe = if swimming { previous_height.max(self.position[1]) } else { self.position[1] };
        let liquid = if keys.noclip { None } else { crate::liquid::current().and_then(|l| l.at([self.position[0], probe, self.position[2]])) };
        let swim = liquid.and_then(|l| (self.position[1] < l.height + SWIM_ABOVE).then_some(l.height)).filter(|&surface| surface - self.motion.base > SWIM_DEPTH);
        if let Some(surface) = swim {
            self.position[1] = self.position[1].max(surface - SWIM_SINK);
            (self.motion.airborne, self.motion.vy) = (false, 0.0);
        }
        if swim.is_some() != swimming {
            if swim.is_some() {
                self.state.swimming.insert(self.own);
            } else {
                self.state.swimming.remove(&self.own);
            }
            if self.tracing {
                eprintln!("[{:7.2}] {} at ({:.2}, {:.2}, {:.2})", self.clock.elapsed().as_secs_f32(), if swim.is_some() { "swimming" } else { "out of the water" }, self.position[0], self.position[1], self.position[2]);
            }
            self.reports.last = Instant::now();
            self.send_move(if swim.is_some() { movement::SWIM_MODE } else { movement::LEAVE_SWIM });
        }
    }

    /// `MAO_TRACE`: where the character stands or walks.
    pub(super) fn trace_step(&mut self, walk: i8) {
        if self.tracing && walk == 0 && self.last_report.elapsed() >= Duration::from_secs(2) {
            if let Some(f) = self.state.fighting.get(&self.own).and_then(|f| self.state.entities.get(f)) {
                self.last_report = Instant::now();
                eprintln!("[{:7.2}] standing at ({:.2}, {:.2}), the one fought at ({:.2}, {:.2}), {:.2} m", self.clock.elapsed().as_secs_f32(), self.position[0], self.position[2], f.0[0], f.0[2], ((f.0[0] - self.position[0]).powi(2) + (f.0[2] - self.position[2]).powi(2)).sqrt());
            }
        }
        if self.tracing && walk != 0 && self.last_report.elapsed() >= Duration::from_secs(1) {
            self.last_report = Instant::now();
            eprintln!("[{:7.2}] walking at ({:.1}, {:.1}, {:.1}) heading {:.2} in playfield {current}", self.clock.elapsed().as_secs_f32(), self.position[0], self.position[1], self.position[2], self.heading, current = self.current);
        }
    }
}
