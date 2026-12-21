//! The character and the camera between two updates: they move on at the speed the character was walking at, so they
//! glide at the frame rate instead of stepping with the network.
use super::*;

impl App {
    /// Moves the character on and steps the game's camera after it: the original's steered vehicle (see `camera.rs`),
    /// looking at the head, in the server's frame; the terrain stands in for its lines of sight.
    pub(super) fn follow_character(&mut self, dt: f32) {
        let ([px, y, pz], [vx, vz]) = self.glide();
        self.run_script([px, y, pz]);
        let inputs = self.camera_inputs();
        // (the own character's head, for its fading as the camera comes close)
        let own_head = self.casters.iter().find(|c| c.own).map(|c| c.shifted(self.follow_shift)).and_then(|c| c.attractors.iter().find(|(n, _)| n == "Attractor01_head").map(|(_, m)| [m[12], m[13], m[14]]));
        let (look, shown_heading) = self.look_point(dt, [px, y, pz]);
        let ground = self.ground.clone();
        // (the playfield as the camera's vehicle asks for it, `camera::Surface`: the zones' surfaces and the tile-map
        // ground as `n3TilemapSurface_t` has them, the rooms, and without surfaces the props' meshes)
        let mut surface = CameraSurface {
            ground: self.zones.clone().map(|z| crate::vehicle::Ground { zones: z, terrain: ground.as_ref().map(|(t, _)| (t.clone(), t.height_scale)), offset: ground.as_ref().map_or(0.0, |(_, o)| *o) }),
            terrain: ground.clone(),
            collision: self.collision.clone(),
            interior: self.interior.clone(),
            rooms_shown: self.rooms_shown.clone(),
            hint: self.room_hint,
            body: &mut self.camera_body,
        };
        let mut los = |a: [f32; 3], b: [f32; 3]| -> bool { crate::camera::Surface::line_of_sight(&mut surface, a, b) };
        let speed = (vx * vx + vz * vz).sqrt();
        // The room's camera attractors (`n3Playfield_t::RunCameraSelectionCollChecks`, every tenth of a second): of
        // the room's enabled vantage points that see the character, the one of least cost (`PointCameraAttractor_t`'s
        // table, slot 3) — the squared distance, or 10000 when it stands within half a unit of the character; a
        // thousand per unit the character is beyond the guide's radius; a hundred when it looks at the character the
        // way the camera's present point does; 10000 for a point under a tenth of a unit high. None, and the camera
        // steers as usual.
        if self.attractor_at.elapsed() >= std::time::Duration::from_millis(100) {
            self.attractor_at = std::time::Instant::now();
            let guide_now = self.steering.attractor.unwrap_or(look);
            self.steering.attractor = self.interior.as_ref().and_then(|interior| room_attractor(interior, &mut self.room_hint, [px, y, pz], look, guide_now, &mut los));
        }
        let (eye, at) = self.steering.update(dt, look, shown_heading, speed, inputs, &mut surface);
        // (the own body: not drawn in first person unless `ShowMyCharacter` is on, N3.dll's
        // `n3VisualDynel_t::Run` 0x10019927; else faded as the camera nears its head, `own_fade`)
        self.own_alpha = self.own_solid(eye, own_head);
        // (`MAO_CAMERA_TRACE=1`: every frame's time, eye, look target and feet, to measure how steadily the
        // camera goes)
        static TRACE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if *TRACE.get_or_init(|| std::env::var_os("MAO_CAMERA_TRACE").is_some()) {
            eprintln!("cam-trace {:.4} eye {:.4} {:.4} {:.4} look {:.4} {:.4} {:.4} feet {:.4} {:.4} {:.4}", self.script_clock.elapsed().as_secs_f64(), eye[0], eye[1], eye[2], at[0], at[1], at[2], px, y, pz);
        }
        let Some(w) = self.state.as_mut() else { return };
        w.camera = mao_render::Camera::looking(mao_render::glam::Vec3::new(eye[0], eye[2], eye[1]), mao_render::glam::Vec3::new(at[0], at[2], at[1]));
        if self.steering.is_first_person() {
            // (looking out of the head: the target is a step ahead, the eye at the head)
            w.camera.distance = 0.01;
        }
    }

    /// The character's place now: its feet (server coordinates) and its speed over the ground.
    pub(super) fn glide(&mut self) -> ([f32; 3], [f32; 2]) {
        let ahead = self.own_at.elapsed().as_secs_f32().min(0.12);
        let [x, y, z] = self.own_base;
        // (turned on as the mouse or the keys turn it since: `own_turned`; the body about its feet)
        // (the mouse's steering let go: the character stays at the heading it was steered to, which the
        // network thread has taken, rather than going back to the last update's for a moment)
        match self.keys.face {
            Some(face) => self.steered_to = Some(face),
            None => {
                if let Some(face) = self.steered_to.take().filter(|_| self.own_steerable) {
                    self.heading = face;
                }
            }
        }
        // (the keys' turn only while a turn key is still held here: let go, it stops at the update's heading)
        self.follow_turn = own_turned(self.heading, self.keys.face, self.own_steerable, if self.keys.turn != 0 { self.own_turn } else { 0.0 }, ahead);
        let [vx, _, vz] = turned_motion(self.own_velocity, self.follow_turn);
        let (px, pz) = (x + vx * ahead, z + vz * ahead);
        // (its height carried on the same way, and the body a frame further on its way to the newest update's pose:
        // `owntween`. The pose is written before the body is moved, as a write leaves the parts' moves alone and an
        // upload forgets them.)
        let now = std::time::Instant::now();
        let rise = self.own_height.at(crate::owntween::carried(y, self.own_velocity[1], ahead, self.own_floor), self.own_tween.left(now)) - y;
        if let Some(w) = self.state.as_mut() {
            if let Some(body) = self.own_tween.frame(now) {
                if !w.renderer.repose_follow(&w.gpu, &mut w.scene, body) {
                    w.renderer.reupload_follow(&w.gpu, &mut w.scene, body, &mut |k, i| self.textures.get_for_upload(k, i));
                }
                crate::prof::add("pose-own", now.elapsed());
            }
            w.scene.move_follow_turned(&w.gpu, mao_render::glam::Vec3::new(vx * ahead, vz * ahead, rise), mao_render::glam::Vec3::new(x, z, y), -self.follow_turn);
        }
        self.follow_shift = [vx * ahead, vz * ahead, rise];
        // (and its name tag with it: `nametag::Tag::own`)
        for t in self.hud.nameplates.iter_mut().filter(|t| t.own) {
            (t.at[0], t.at[1]) = (px, pz);
            if let Some(height) = self.own_tag_height {
                t.at[2] = height + rise;
            }
        }
        if let Some(w) = self.state.as_mut() {
            // The player's feet: the sun's shadow map is drawn round them.
            w.scene.player = Some(mao_render::glam::Vec3::new(px, pz, y + rise));
        }
        ([px, y + rise, pz], [vx, vz])
    }

    /// The camera script's keys (see `camera_script`) whose time has come, and the movement keys it holds.
    pub(super) fn run_script(&mut self, feet: [f32; 3]) {
        let now = std::time::Instant::now();
        let mut script_pressed = false;
        while self.camera_script.first().is_some_and(|(t, _)| self.script_clock.elapsed().as_secs_f32() >= *t) {
            let (_, what) = self.camera_script.remove(0);
            // (a step for the interface: its argument may hold a slash, as a chat command does)
            // (`pitch@<radians>`: the flying character's elevation, as the right button's mouse gives it)
            if let Some(v) = what.strip_prefix("pitch@") {
                self.keys.pitch = v.trim().parse().unwrap_or(0.0);
                continue;
            }
            // (`face@<radians>`: the heading the held right button's mouse steers the character to;
            // `face@off`: the button let go)
            if let Some(v) = what.strip_prefix("face@") {
                self.keys.face = v.trim().parse().ok();
                continue;
            }
            if what.contains('@') {
                if !self.state.as_mut().and_then(|w| w.ui.as_mut()).is_some_and(|ui| ui.script(&what)) {
                    eprintln!("camera script: no step {what:?}");
                }
                continue;
            }
            script_pressed |= self.script_step(&what, now, feet);
        }
        self.script_held.retain(|(_, until)| *until > now);
        // (the script's movement keys, held as long as the step says, go to the character as the keyboard's do)
        let scripted = |a: Action| self.script_held.iter().any(|(x, _)| *x == a);
        let moves = (scripted(Action::Forward), scripted(Action::Back), scripted(Action::Jump), scripted(Action::TurnRight) as i8 - scripted(Action::TurnLeft) as i8, scripted(Action::StrafeRight) as i8 - scripted(Action::StrafeLeft) as i8);
        if moves != self.script_moves || script_pressed {
            self.script_moves = moves;
            let real = |a: Action| self.held.contains(&a) || self.pad_held.contains(&a);
            self.keys.forward = real(Action::Forward) || self.autorun || moves.0;
            self.keys.back = real(Action::Back) || moves.1;
            self.keys.jump = real(Action::Jump) || moves.2;
            self.keys.turn = (real(Action::TurnRight) as i8 - real(Action::TurnLeft) as i8 + moves.3).clamp(-1, 1);
            self.keys.strafe = (real(Action::StrafeRight) as i8 - real(Action::StrafeLeft) as i8 + moves.4).clamp(-1, 1);
            if let Some(live) = &self.live {
                let _ = live.input.send(self.keys);
            }
        }
    }

    /// A step of the camera script that is a key's or a word's; true when a key that acts once was pressed.
    pub(super) fn script_step(&mut self, what: &str, now: std::time::Instant, feet: [f32; 3]) -> bool {
        let Some(w) = self.state.as_mut() else { return false };
        let [px, y, pz] = feet;
        let mut script_pressed = false;
        let (name, secs) = what.split_once('/').map_or((what, 1.0), |(n, s)| (n, s.parse().unwrap_or(1.0)));
        match name {
            "screenshot" => self.screenshot = true,
            "log" => {
                // (the damage meter's figures, for a test of a fight)
                eprintln!("damage meter (all fights, pets apart):
{}taken:
{}", crate::damage::with(|m| m.report(&crate::damage::Query { view: crate::damage::View::All, ..Default::default() })), crate::damage::with(|m| m.report(&crate::damage::Query { view: crate::damage::View::All, mode: crate::damage::Mode::Taken, ..Default::default() })));
                let (e, t) = (w.camera.eye(), w.camera.target);
                eprintln!("camera: eye ({:.2}, {:.2}, {:.2}) target ({:.2}, {:.2}, {:.2}) look {:?} feet ({px:.2}, {y:.2}, {pz:.2}) {} own casters {:?}", e.x, e.z, e.y, t.x, t.z, t.y, self.look_target.local, self.steering.debug(), self.casters.iter().filter(|c| c.own).map(|c| (c.translation, c.attractors.iter().map(|(n, m)| (n.clone(), [m[12], m[13], m[14]])).collect::<Vec<_>>())).collect::<Vec<_>>());
                let nearest = self.falls.as_ref().and_then(|(_, feet, _)| feet.iter().map(|f| ((f[0] - e.x).powi(2) + (f[1] - e.y).powi(2) + (f[2] - e.z).powi(2)).sqrt()).fold(None, |m: Option<f32>, d| Some(m.map_or(d, |m| m.min(d)))));
                eprintln!("falls: {} feet, nearest {:?} from the eye, environment effects {}", self.falls.as_ref().map_or(0, |(_, f, _)| f.len()), nearest, crate::prefs::effect_category_active(crate::prefs::ENVIRONMENT));
            }
            _ => match crate::settings::ACTIONS.iter().find(|(_, n, _)| *n == name) {
                Some((a, _, _)) => {
                    // (the keys that act once as they go down: the same counters the keyboard steps)
                    let slot = match a {
                        Action::NextHostileTarget => Some(0),
                        Action::PrevHostileTarget => Some(1),
                        Action::NextFriendlyTarget => Some(2),
                        Action::PrevFriendlyTarget => Some(3),
                        Action::Attack => Some(4),
                        Action::SitStand => Some(5),
                        Action::Use => Some(6),
                        _ => None,
                    };
                    if let Some(slot) = slot {
                        self.keys.commands[slot] = self.keys.commands[slot].wrapping_add(1);
                        script_pressed = true;
                    }
                    // (and the options' key)
                    if *a == Action::ToggleOptions {
                        if let Some(ui) = w.ui.as_mut() {
                            ui.toggle_options();
                        }
                    }
                    if *a == Action::SelectSelf {
                        self.keys.select_self = self.keys.select_self.wrapping_add(1);
                        script_pressed = true;
                    }
                    self.script_held.push((*a, now + std::time::Duration::from_secs_f32(secs)))
                }
                None => eprintln!("camera script: no action {name:?}"),
            },
        }
        script_pressed
    }

    /// What the keys, the mouse and the controller ask of the camera since the last frame.
    pub(super) fn camera_inputs(&mut self) -> crate::camera::Inputs {
        let held = |a: Action| self.held.contains(&a) || self.pad_held.contains(&a) || self.script_held.iter().any(|(x, _)| *x == a);
        // (the controller's look up or down goes with the mouse's)
        let pad_look = std::mem::take(&mut self.pad_look);
        let inputs = crate::camera::Inputs {
            rotate_left: held(Action::CameraRotateLeft),
            rotate_right: held(Action::CameraRotateRight),
            rotate_up: held(Action::CameraRotateUp),
            rotate_down: held(Action::CameraRotateDown),
            zoom_in: held(Action::CameraZoomIn),
            zoom_out: held(Action::CameraZoomOut),
            mouse: if self.buttons == [false; 2] { (0.0, pad_look) } else { (self.mouse_look.0, self.mouse_look.1 + pad_look) },
            wheel: std::mem::take(&mut self.wheel),
            reset: std::mem::take(&mut self.cam_reset),
            hold_third: !crate::prefs::on("ZoomTo1stPerson"),
        };
        self.mouse_look = (0.0, 0.0);
        inputs
    }

    /// The look target: the body's camera attractor in the character's frame (the posed body moved on with the
    /// character), smoothed as the original smooths it, then turned by the facing and put at the feet; and the facing.
    pub(super) fn look_point(&mut self, dt: f32, feet: [f32; 3]) -> ([f32; 3], f32) {
        let [px, y, pz] = feet;
        let attractor = self.casters.iter().find(|c| c.own).map(|c| c.shifted(self.follow_shift)).and_then(|c| {
            let find = |name: &str| c.attractors.iter().find(|(n, _)| n == name).map(|(_, m)| [m[12] - px, m[13] - y, m[14] - pz]);
            // (no player body has the camera attractor: the head's, `AttractorMesh::GetName(0)`, stands in as in the original)
            find("Attractor31_camera").or_else(|| find("Attractor01_head"))
        });
        let no_bob = crate::prefs::get("UseNoBobCamera").is_some_and(|v| v != 0.0);
        // (`MAO_CAMERA_PER_FRAME=1`: the smoothing by the frame, as the original has it and as it was here until
        // 2026-11-11, to compare: see `camera::ORIGINAL_FPS`)
        static PER_FRAME: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        let per_frame = *PER_FRAME.get_or_init(|| std::env::var_os("MAO_CAMERA_PER_FRAME").is_some());
        let local = self.look_target.update(if per_frame { 1.0 } else { dt * crate::camera::ORIGINAL_FPS }, attractor.map(|a| crate::camera::rotate_y(a, -self.heading)), self.steering.is_first_person(), no_bob);
        // (the attractor stands as the update posed the body, at `self.heading`; the body is drawn turned on
        // by `follow_turn`, and the camera goes with it)
        let shown_heading = self.heading + self.follow_turn;
        let look = {
            let t = crate::camera::rotate_y(local, shown_heading);
            [px + t[0], y + t[1], pz + t[2]]
        };
        (look, shown_heading)
    }

    /// How solid the own body is drawn, seen from `eye`.
    pub(super) fn own_solid(&self, eye: [f32; 3], own_head: Option<[f32; 3]>) -> f32 {
        if self.steering.is_first_person() && !crate::prefs::get("ShowMyCharacter").is_some_and(|v| v != 0.0) {
            0.0
        } else {
            let pref = |name: &str, or: f32| crate::prefs::get(name).map_or(or, |v| v as f32);
            let distance = own_head.map(|h| ((h[0] - eye[0]).powi(2) + (h[1] - eye[1]).powi(2) + (h[2] - eye[2]).powi(2)).sqrt());
            match distance {
                Some(d) if pref("FadeCharacter", 1.0) != 0.0 => own_fade(d, pref("FadeCharacterStartDist", 1.5), pref("FadeCharacterEndDist", 0.7), pref("FadeCharacterEndAlpha", 0.15)),
                _ => 1.0,
            }
        }
    }
}

/// The room's camera attractor for a character at `feet` looked at at `target`, `guide_now` being the point the camera
/// goes by at present; the room found goes to `hint`.
fn room_attractor(interior: &crate::interior::Interior, hint: &mut Option<usize>, feet: [f32; 3], target: [f32; 3], guide_now: [f32; 3], los: &mut dyn FnMut([f32; 3], [f32; 3]) -> bool) -> Option<[f32; 3]> {
    let room = interior.room_at(feet, *hint)?;
    *hint = Some(room);
    let mut best: Option<(f32, [f32; 3])> = None;
    for a in interior.rooms.rooms[room].attractors.iter().filter(|a| a.enabled()) {
        if !los(a.position, target) {
            continue;
        }
        let d = [target[0] - a.position[0], target[1] - a.position[1], target[2] - a.position[2]];
        let mut cost = if d[0].hypot(d[2]) >= 0.5 { d[0] * d[0] + d[1] * d[1] + d[2] * d[2] } else { 10000.0 };
        let g = ((a.guide[0] - target[0]).powi(2) + (a.guide[1] - target[1]).powi(2) + (a.guide[2] - target[2]).powi(2)).sqrt();
        if g > a.radius {
            cost += (g - a.radius) * 1000.0;
        }
        let n = [guide_now[0] - a.position[0], guide_now[1] - a.position[1], guide_now[2] - a.position[2]];
        let (ln, ld) = ((n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt(), (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt());
        if ln > 0.5 && ld > 0.0 && (n[0] * d[0] + n[1] * d[1] + n[2] * d[2]) / (ln * ld) > 0.9 {
            cost += 100.0;
        }
        if a.position[1] < 0.1 {
            cost += 10000.0;
        }
        if best.is_none_or(|(c, _)| cost < c) {
            best = Some((cost, a.position));
        }
    }
    best.map(|(_, at)| at)
}
