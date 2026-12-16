//! The movement messages to the server.

use super::*;

impl Play {
    /// Whether a full report is due.
    pub(super) fn report_due(&mut self, keys: &Input, step: &Step) -> bool {
        self.reports.this_pass = false;
        self.reports.failed = false;
        let Step { walk, elevation, .. } = *step;
        // (`CheckMotionUpdate`, Gamecode 0x10018f20: a full report after 5 s in motion without another movement message, or
        // after 0.25 s when the facing turned more than 0.17 rad since the last one other than by the turn keys, which send
        // their own; `MAO_OLD_REPORTS=1` sends one every 0.4 s in motion as the client did)
        let since = self.reports.last.elapsed();
        let turned = keys.turn == 0 && (self.heading - self.reports.sent_heading + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI > 0.17 || keys.turn == 0 && (self.heading - self.reports.sent_heading + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI < -0.17;
        if self.reports.old {
            since >= Duration::from_millis(400) && (walk != 0 || keys.turn != 0 || keys.strafe != 0 || keys.face.is_some() || self.motion.airborne)
        } else {
            (since > Duration::from_secs(5) && (walk != 0 || keys.strafe != 0 || self.motion.airborne)) || (since > Duration::from_millis(250) && (turned || (elevation - self.reports.sent_pitch).abs() > 0.17))
        }
    }

    /// The messages this pass's movement asks for; the connection is over when one cannot be sent.
    ///
    /// Touching a door starts a teleport try, as the original's collision with a `Door_t` does (`StartTeleportTry`): one full
    /// position report, and the server zones us (a playfield message) or does not; after 30 s the try is given up with the
    /// original's feedback. A new try needs the door left and touched again.
    pub(super) fn send_reports(&mut self, keys: &Input, step: &Step, due: bool) -> ControlFlow<()> {
        let Step { walk, elevation, mouse_message, jumped: start_jump, .. } = *step;
        // (the server zones from a door only within about half a metre of its place: measured live, a report 1.1 m off was
        // ignored and one 0.24 m off zoned; a zone's way out is its outline, `n3Zone_t::IsPosInTeleportal` FUN_10058b35)
        let at_door = self.state.door_slots.values().any(|(_, d)| ((d[0] - self.position[0]).powi(2) + (d[2] - self.position[2]).powi(2)).sqrt() < DOOR_REACH && (d[1] - self.position[1]).abs() < 3.0)
            || self.land.teleportals.iter().any(|t| t.contains(self.position[0], self.position[2]));
        match self.teleport_try {
            None if at_door => {
                self.teleport_try = Some(Instant::now());
                self.report(movement::FULL, elevation);
                eprintln!("[{:6.1}] teleport try at a door, from {position:?}", self.clock.elapsed().as_secs_f32(), position = self.position);
            }
            Some(began) if began.elapsed() >= Duration::from_secs(30) => {
                self.teleport_try = None;
                // (Gamecode `TeleportTrier_t::TeleportFailed`, 0x10037fcd)
                self.pending.messages.push(crate::feedback::plain("Feedback_AreaChangeNotInitiated"));
            }
            Some(_) if !at_door => self.teleport_try = None,
            _ => {}
        }
        if start_jump {
            self.state.jumped.insert(self.own, Instant::now());
            self.report(movement::JUMP, elevation);
        }
        if walk != self.motion.moving && walk == 0 {
            self.last_overlay = Instant::now() - Duration::from_secs(1);
        }
        if walk != self.motion.moving {
            match (self.motion.moving, walk) {
                (_, 1) => self.report(movement::FORWARD_START, elevation),
                (_, -1) => self.report(movement::BACKWARD_START, elevation),
                (1, 0) => self.report(movement::FORWARD_STOP, elevation),
                _ => self.report(movement::BACKWARD_STOP, elevation),
            }
        }
        if let Some(kind) = mouse_message {
            self.report(kind, elevation);
        }
        if keys.turn != self.motion.turning {
            self.report(turn_message(self.motion.turning, keys.turn), elevation);
        } else if due && !self.reports.this_pass {
            // (a movement message just sent this pass counts as the last one: no report on its heels)
            // (the periodic report is the original's full one, 0x16. Nothing is sent as the character lands: the
            // original sends no jump's stop, see `movement::JUMP_START`)
            self.report(movement::FULL, elevation);
        }
        if keys.strafe != self.motion.strafing {
            // The strafe start and stop types (the protocol's `MovementType`: `StrafeRightStart` 5, `StrafeRightStop` 6,
            // `StrafeLeftStart` 7, `StrafeLeftStop` 8; the captures carry them for the other characters about).
            let kind = match (self.motion.strafing, keys.strafe) {
                (_, -1) => movement::STRAFE_LEFT_START,
                (_, 1) => movement::STRAFE_RIGHT_START,
                (-1, _) => movement::STRAFE_LEFT_STOP,
                _ => movement::STRAFE_RIGHT_STOP,
            };
            self.report(kind, elevation);
        }
        if self.reports.failed {
            return ControlFlow::Break(());
        }
        self.motion.moving = walk;
        self.motion.turning = keys.turn;
        self.motion.strafing = keys.strafe;
        ControlFlow::Continue(())
    }

    /// A movement message with the character's place and facing as they are; `false` when it could not be sent.
    pub(super) fn send_move(&mut self, kind: u8) -> bool {
        let ms = self.reports.sent.elapsed().as_millis().min(u32::MAX as u128) as u32;
        self.reports.sent = Instant::now();
        self.connection.send(&n3::position_update_pitched(self.own, kind, self.heading, self.reports.pitch, self.position, ms)).is_ok()
    }

    /// A movement message of this pass's step: the next full report counts from it.
    fn report(&mut self, kind: u8, elevation: f32) {
        self.reports.this_pass = true;
        if self.tracing {
            eprintln!("[{:7.2}] sent move {kind} at ({:.2}, {:.2}, {:.2}) heading {:.2}", self.clock.elapsed().as_secs_f32(), self.position[0], self.position[1], self.position[2], self.heading);
        }
        self.reports.last = Instant::now();
        self.reports.sent_heading = self.heading;
        self.reports.sent_pitch = elevation;
        self.reports.told.push_back((self.position, Instant::now()));
        self.reports.failed |= !self.send_move(kind);
    }
}
