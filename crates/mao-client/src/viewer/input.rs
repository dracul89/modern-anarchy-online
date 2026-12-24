//! What the window's keys and mouse do: a dead character's input dropped, the interface asked first, then the
//! world's clicks and the keys of the settings; the offline views' own keys.
use super::*;
use winit::event::KeyEvent;

impl App {
    /// Dead, every key, mouse button, wheel step and pointer move is dropped and the pointer is off, until the
    /// character is alive again: `net::INPUT_STOPPED`. What was held when it began is let go, and nothing is held when it
    /// ends. The window itself can still be closed. True when this event is dropped.
    pub(super) fn input_dropped(&mut self, event: &WindowEvent) -> bool {
        let Some(w) = self.state.as_mut() else { return false };
        let stopped = self.live.is_some() && crate::net::INPUT_STOPPED.load(std::sync::atomic::Ordering::Relaxed);
        if stopped != self.input_stopped {
            self.input_stopped = stopped;
            self.held.clear();
            self.buttons = [false; 2];
            self.mouse_look = (0.0, 0.0);
            self.wheel = 0.0;
            self.autorun = false;
            w.window.set_cursor_visible(!stopped);
        }
        if stopped && matches!(event, WindowEvent::KeyboardInput { .. } | WindowEvent::MouseInput { .. } | WindowEvent::MouseWheel { .. } | WindowEvent::CursorMoved { .. } | WindowEvent::Ime(_)) {
            // (the program still hands it to `AddUserInput`, for being away: a press, not a release)
            if matches!(event, WindowEvent::KeyboardInput { event: k, .. } if k.state == ElementState::Pressed) || matches!(event, WindowEvent::MouseInput { state: ElementState::Pressed, .. } | WindowEvent::MouseWheel { .. } | WindowEvent::CursorMoved { .. }) {
                crate::afk::INPUT_WHILE_STOPPED.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            // (two key chords are let through, pressed: `FrameProcess` keeps the inputs 0x8002a and 0xe002f)
            let chord = matches!(event, WindowEvent::KeyboardInput { event: k, .. } if k.state == ElementState::Pressed && passes_input_stop(k.physical_key, self.modifiers));
            if !chord {
                return true;
            }
        }
        false
    }

    /// The interface is asked first: true when it took the event, which is not the world's then.
    pub(super) fn interface_takes(&mut self, event: &WindowEvent) -> bool {
        let Some(w) = self.state.as_mut() else { return false };
        let Some(ui) = w.ui.as_mut() else { return false };
        // The key the options window waits for goes to it, not to the interface.
        let capturing = (ui.rebinding.is_some() || ui.option_panel.wants_key()) && matches!(event, WindowEvent::KeyboardInput { .. });
        // (a button let go that went down in the world is the world's, wherever the pointer is now)
        let world_release = match event {
            WindowEvent::MouseInput { state: ElementState::Released, button: MouseButton::Left, .. } => self.buttons[0],
            WindowEvent::MouseInput { state: ElementState::Released, button: MouseButton::Right, .. } => self.buttons[1],
            _ => false,
        };
        // (the keys held, Shift, Ctrl and Alt: the interface is told of them and takes nothing by it)
        ui.held_keys(&w.window, event);
        let taken = !capturing && !matches!(event, WindowEvent::RedrawRequested | WindowEvent::ModifiersChanged(_) | WindowEvent::CloseRequested | WindowEvent::Resized(_)) && ui.event(&w.window, event);
        if taken && !world_release {
            // (MAO_MOUSE_LOG=1: where the buttons go and what the mouse picks)
            if let (WindowEvent::MouseInput { state, button, .. }, true) = (event, std::env::var_os("MAO_MOUSE_LOG").is_some()) {
                eprintln!("mouse {button:?} {state:?} at {:?}: taken by the interface ({})", self.last, ui.under_pointer());
            }
            if matches!(event, WindowEvent::MouseInput { state: ElementState::Released, .. }) {
                self.dragging = false;
                if self.buttons != [false; 2] {
                    self.buttons = [false; 2];
                    self.look_right = None;
                    w.window.set_cursor_visible(true);
                    let _ = w.window.set_cursor_grab(CursorGrabMode::None);
                    self.keys.face = None;
                    self.keys.looking = false;
                    if let Some(live) = &self.live {
                        let _ = live.input.send(self.keys);
                    }
                }
            }
            w.window.request_redraw();
            return true;
        }
        false
    }

    /// Playing, the left or right mouse button over the world: GUI.dll's `ActionViewMouseHandler_c`. Held and moved
    /// (FUN_1002ccbe), the left button looks round with the camera (`LMBMouseLook`, on by default:
    /// `N3Msg_CameraMouseLookMovement`) and the right one turns the character (`N3Msg_MouseMovement`; with Ctrl the camera
    /// only). A click without moving the mouse (its mouse-up FUN_1002cfac): the left button selects what is under the
    /// pointer, the right one uses it (a character's default action, `N3Msg_DefaultActionOnDynel`; anything else
    /// `N3Msg_UseItem`). The middle button does nothing (FUN_1002ce31 acts on buttons 1 and 2 only, and no key of the
    /// default table is bound to it; the client's own camera reset on it went on 2026-11-25: the reset keeps its key,
    /// `Action::CameraReset`). The wheel zooms.
    pub(super) fn world_button(&mut self, state: ElementState, button: MouseButton) {
        let Some(w) = self.state.as_mut() else { return };
        if state == ElementState::Pressed && !self.buttons[0] && !self.buttons[1] {
            self.moved = 0.0;
        }
        // (with an item in hand the buttons do nothing here: FUN_1002ce31 and FUN_1002cfac ask for no drag object)
        // (an item of a container window in hand is one too: until 2026-11-23 a right click on a statue with a
        // bag's garden key in hand was also taken as a use of the statue alone)
        let free = crate::gear::held().is_none() && !crate::loot::item_in_hand();
        // (the second press of a double click: `N3Msg_DefaultActionOnDynel` at once, FUN_1002ce31)
        if state == ElementState::Pressed && button == MouseButton::Left && free && self.pointer.second_press(std::time::Instant::now(), self.last) {
            let own = self.hud.pickables.iter().find(|p| p.own).map(|p| p.id);
            if let Some(((kind, id), deed)) = crate::picking::double_click(self.pointer.under.get(), own, crate::prefs::on("DoubleclickAction")) {
                eprintln!("double click: {kind:x} {id:x}");
                self.keys.pick = (self.keys.pick.0.wrapping_add(1), kind, id, deed);
            }
        }
        // (a release is a click unless the mouse went on a look round: the left button only looks round with
        // `LMBMouseLook`. Neither button asks about the other.)
        let looked = self.moved >= crate::picking::CLICK_TRAVEL && (button == MouseButton::Right || crate::prefs::on("LMBMouseLook"));
        let released = state == ElementState::Released && !looked && free;
        let clicked = if released && button == MouseButton::Left && self.buttons[0] {
            Some(false)
        } else if released && button == MouseButton::Right && self.buttons[1] {
            Some(true)
        } else {
            None
        };
        self.buttons[(button == MouseButton::Right) as usize] = state == ElementState::Pressed;
        // (the last button pressed is the look's; letting go of either ends it, the other held or not)
        self.look_right = (state == ElementState::Pressed).then_some(button == MouseButton::Right);
        let log = std::env::var_os("MAO_MOUSE_LOG").is_some();
        if log {
            eprintln!("mouse {button:?} {state:?} at {:?}: moved {:.3}, click {:?}, {} pickables", self.last, self.moved, clicked, self.hud.pickables.len());
        }
        // (GUI.dll FUN_1002cfac: `picking`'s clicks, on what the pointer is on)
        if let Some(right) = clicked {
            let under = self.pointer.under.get();
            let picked = if right {
                crate::picking::right_click(under)
            } else {
                crate::picking::left_click(&self.pointer.line, self.hud.selected, under, self.modifiers.control_key(), self.modifiers.shift_key())
            };
            // (for the log: what a click met and took, by id)
            eprintln!("click ({}): on the line {:x?}, under the pointer {:x?}, selected {:x?}, took {:x?}", if right { "right" } else { "left" }, self.pointer.line.iter().map(|l| l.1).collect::<Vec<_>>(), under.map(|u| u.1), self.hud.selected, picked);
            if let Some(((kind, id), deed)) = picked {
                self.keys.pick = (self.keys.pick.0.wrapping_add(1), kind, id, deed);
            }
        }
        // (the left button looks round only with `LMBMouseLook`)
        let any = match self.look_right {
            Some(true) => true,
            Some(false) => crate::prefs::on("LMBMouseLook"),
            None => false,
        };
        if !any {
            self.keys.looking = false;
        }
        w.window.set_cursor_visible(!any);
        if any {
            if w.window.set_cursor_grab(CursorGrabMode::Locked).is_err() {
                let _ = w.window.set_cursor_grab(CursorGrabMode::Confined);
            }
        } else {
            let _ = w.window.set_cursor_grab(CursorGrabMode::None);
        }
        // (a press turns nothing: the right button's steering starts from the heading the character has, at its
        // first movement; FUN_1002ce31 only sets the look's kind. Until 2026-11-21 the character was swung round
        // here to face the camera.)
        self.keys.face = None;
        self.keys.forward = self.held.contains(&Action::Forward) || self.pad_held.contains(&Action::Forward) || self.autorun;
        if let Some(live) = &self.live {
            let _ = live.input.send(self.keys);
        }
    }

    /// The pointer moved; in an offline view with the button held it turns the camera.
    pub(super) fn pointer_moved(&mut self, position: winit::dpi::PhysicalPosition<f64>) {
        let Some(w) = self.state.as_mut() else { return };
        if self.dragging && self.live.is_none() {
            w.camera.yaw -= (position.x - self.last.0) as f32 * 0.01;
            w.camera.pitch = (w.camera.pitch + (position.y - self.last.1) as f32 * 0.01).clamp(-1.5, 1.5);
            w.window.request_redraw();
        }
        self.last = (position.x, position.y);
    }

    /// Playing (a live window): the keys come from the settings.
    pub(super) fn playing_key(&mut self, event_loop: &ActiveEventLoop, event: &KeyEvent) {
        let Some(w) = self.state.as_mut() else { return };
        let PhysicalKey::Code(code) = event.physical_key else { return };
        let down = event.state == ElementState::Pressed;
        if down && w.ui.as_ref().is_some_and(|u| u.option_panel.wants_key()) {
            // The option window's "Bind Key" box takes the key with the modifiers held (BindView_c FUN_100bcc67);
            // a modifier by itself is no key here, nor is a key this client has no name for.
            let modifier_only = matches!(code, KeyCode::ShiftLeft | KeyCode::ShiftRight | KeyCode::ControlLeft | KeyCode::ControlRight | KeyCode::AltLeft | KeyCode::AltRight | KeyCode::SuperLeft | KeyCode::SuperRight);
            let binding = Binding { key: code, shift: self.modifiers.shift_key(), ctrl: self.modifiers.control_key(), alt: self.modifiers.alt_key() };
            if !modifier_only && crate::settings::parse_binding(&crate::settings::binding_name(&binding)).is_some() {
                if let Some(ui) = w.ui.as_mut() {
                    ui.option_panel.key_entered(binding);
                }
                w.window.request_redraw();
            }
            return;
        }
        if let Some(action) = w.ui.as_ref().and_then(|u| u.rebinding).filter(|_| down) {
            // The options window is waiting for this key.
            let modifier_only = matches!(code, KeyCode::ShiftLeft | KeyCode::ShiftRight | KeyCode::ControlLeft | KeyCode::ControlRight | KeyCode::AltLeft | KeyCode::AltRight | KeyCode::SuperLeft | KeyCode::SuperRight);
            if !modifier_only {
                if let Some(ui) = w.ui.as_mut() {
                    ui.rebinding = None;
                }
                if code != KeyCode::Escape || self.modifiers.shift_key() || self.modifiers.control_key() || self.modifiers.alt_key() {
                    let binding = Binding { key: code, shift: self.modifiers.shift_key(), ctrl: self.modifiers.control_key(), alt: self.modifiers.alt_key() };
                    self.settings.keymap.assign(action, binding);
                    self.settings.save();
                }
                w.window.request_redraw();
            }
            return;
        }
        if !down {
            // A released key ends every held action it started.
            for action in self.settings.keymap.actions_for_key(code) {
                self.held.remove(&action);
            }
        } else {
            // (every action the key is bound to acts, as the original's providers do: `Keymap::actions`)
            for action in self.settings.keymap.actions(code, self.modifiers) {
                if self.act(event_loop, action, event.repeat) {
                    return;
                }
            }
        }
        self.send_moves();
        if let Some(w) = self.state.as_ref() {
            w.window.request_redraw();
        }
    }

    /// An offline view's window mode keys.
    pub(super) fn mode_key(&mut self, event: &KeyEvent) {
        let Some(w) = self.state.as_mut() else { return };
        let action = self.settings.keymap.action_any(event.physical_key, self.modifiers);
        self.settings.mode = if action == Some(Action::CycleWindowMode) {
            self.settings.mode.next()
        } else if self.settings.mode == WindowMode::Windowed {
            WindowMode::Borderless
        } else {
            WindowMode::Windowed
        };
        apply_mode(&w.window, self.settings.mode, &self.settings.monitors, self.settings.span_fill);
        eprintln!("window mode: {}", self.settings.mode.name());
    }

    /// An offline view's keys.
    pub(super) fn view_key(&mut self, event_loop: &ActiveEventLoop, event: &KeyEvent) {
        let Some(w) = self.state.as_mut() else { return };
        // WASD moves the view point over the ground (relative to where the
        // camera faces), Q and E down and up; the step grows with the distance.
        let step = w.camera.distance * 0.05;
        let (sin, cos) = w.camera.yaw.sin_cos();
        let forward = mao_render::glam::Vec3::new(-cos, -sin, 0.0);
        let right = mao_render::glam::Vec3::new(sin, -cos, 0.0);
        let delta = match event.physical_key {
            PhysicalKey::Code(KeyCode::KeyW) => forward * step,
            PhysicalKey::Code(KeyCode::KeyS) => -forward * step,
            PhysicalKey::Code(KeyCode::KeyA) => -right * step,
            PhysicalKey::Code(KeyCode::KeyD) => right * step,
            PhysicalKey::Code(KeyCode::KeyE) => mao_render::glam::Vec3::Z * step,
            PhysicalKey::Code(KeyCode::KeyQ) => -mao_render::glam::Vec3::Z * step,
            PhysicalKey::Code(KeyCode::Escape) => {
                event_loop.exit();
                return;
            }
            _ => return,
        };
        w.camera.target += delta;
        w.window.request_redraw();
    }

    /// The mouse's wheel over the world.
    pub(super) fn wheel_turned(&mut self, delta: MouseScrollDelta) {
        let Some(w) = self.state.as_mut() else { return };
        let lines = match delta {
            MouseScrollDelta::LineDelta(_, y) => y,
            MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.0,
        };
        if self.live.is_some() {
            // (a notch up zooms the game's camera in, when the wheel over the world is set to zoom:
            // `MouseWheel` 0, which N3.dll's camera connects its zoom by, 0x100215c8. 1 scrolls the rollup
            // column instead (`rollup::wheel`); 2 does nothing.)
            // (a notch moves the camera `ZoomSpeed` / 10 units, 2 at the default 20: N3.dll FUN_100200ef)
            let mode = crate::prefs::get("MouseWheel").unwrap_or(0.0);
            if mode == 0.0 {
                self.wheel -= lines * crate::prefs::get("ZoomSpeed").unwrap_or(20.0) as f32 / 10.0;
            } else if mode == 1.0 {
                crate::rollup::wheel(lines);
            }
        } else {
            let closest = w.scene.radius * 0.1;
            w.camera.distance = (w.camera.distance * (1.0 - lines * 0.1)).max(closest);
        }
        w.window.request_redraw();
    }
}
