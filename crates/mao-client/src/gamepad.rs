//! A controller (an Xbox-style pad, a Steam Deck's own) played with: this client's own, the original has none. The
//! sticks and buttons are read each frame ([`Reader`], the `gilrs` library) and turned into what the keyboard and the
//! mouse already do ([`Pad::step`]): actions of the key table, a turn of the character, a look up or down, and in
//! pointer mode the mouse's pointer and buttons. Nothing of the keyboard's or the mouse's is changed, and nothing
//! happens while no controller is there or the setting `gamepad` is off.
//!
//! **Playing** (the buttons by their place: South is A on an Xbox pad and on the Deck, the cross on a PlayStation
//! pad; East B, West X, North Y):
//!
//! | control | does |
//! |---|---|
//! | left stick | walks forward and back, steps sideways |
//! | right stick | across: turns the character (the camera follows as with the right mouse button); up and down: the camera |
//! | South | jump | East | Escape: closes windows |
//! | West | attack | North | use the target |
//! | R1 / L1 | the next / the previous hostile target |
//! | pad right / left | the next / the previous friendly target |
//! | pad up / down | target oneself / sit down or stand up |
//! | left stick pressed | auto-run |
//! | right stick pressed | first person and back |
//! | R2 held | the shortcut bar: pad left, up, right, down are slots 1 to 4; West, North, East, South slots 5 to 8 |
//! | L2 held | West and North are slots 9 and 10; East the target's info; South walk or run; the right stick up and down zooms |
//! | Select held | the wheel of windows ([`WHEEL`]): the left stick points at one, letting go shows it and goes to pointer mode |
//! | Start | pointer mode, and back |
//!
//! **Pointer mode**, for the windows: the left stick moves the mouse's pointer, South is the left button, West the
//! right one, the right stick up and down the wheel, East or Start goes back to playing. A Steam Deck's trackpads and
//! screen are a mouse already and need none of it.

use crate::settings::Action;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    South,
    East,
    West,
    North,
    L1,
    R1,
    L2,
    R2,
    L3,
    R3,
    Select,
    Start,
    Up,
    Down,
    Left,
    Right,
}

/// A controller at one moment: the sticks (across: right is positive; up and down: up is positive; each from -1 to
/// 1) and the buttons held, a bit each (the triggers count as held past half their way).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub left: [f32; 2],
    pub right: [f32; 2],
    pub buttons: u32,
}

impl Snapshot {
    pub fn down(&self, b: Button) -> bool {
        self.buttons & (1 << b as u32) != 0
    }

    pub fn with(mut self, b: Button) -> Snapshot {
        self.buttons |= 1 << b as u32;
        self
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Play,
    Pointer,
}

/// The wheel of windows: the name shown and the window's name (`Ui::set_window`), from the top clockwise.
pub const WHEEL: [(&str, &str); 8] = [("Inventory", "inventory"), ("Wear", "wear"), ("Skills", "skills"), ("Nano programs", "programs"), ("Planet map", "map"), ("Missions", "missions"), ("Actions", "actions"), ("Preferences", "optionpanel")];

/// A stick inside this far from its middle is at rest.
pub const DEAD: f32 = 0.25;
/// The left stick walks past this far.
pub const WALK: f32 = 0.5;
/// A full right stick turns the character this many radians a second, and looks up or down this many.
pub const TURN: f32 = 2.6;
pub const LOOK: f32 = 1.6;
/// A full left stick moves the pointer this many pixels a second, and a full right stick the wheel this many notches.
pub const POINTER: f32 = 1100.0;
pub const WHEEL_NOTCHES: f32 = 12.0;

/// A stick's way along one axis with the rest taken out: 0 inside [`DEAD`], then from 0 to 1 (or -1), squared so that
/// a little is little.
pub fn eased(v: f32) -> f32 {
    let over = ((v.abs() - DEAD) / (1.0 - DEAD)).clamp(0.0, 1.0);
    over * over * v.signum()
}

/// The slice of the wheel a stick points at: none while it is near its middle; else 0 for up and on clockwise.
pub fn wheel_slice(stick: [f32; 2]) -> Option<usize> {
    if stick[0].hypot(stick[1]) < 0.55 {
        return None;
    }
    let turn = stick[0].atan2(stick[1]) / std::f32::consts::TAU;
    Some(((turn * WHEEL.len() as f32).round() as i32).rem_euclid(WHEEL.len() as i32) as usize)
}

/// What a frame of the controller asks for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Out {
    /// The actions held this frame (walking, jumping, zooming).
    pub held: Vec<Action>,
    /// The actions pressed this frame.
    pub pressed: Vec<Action>,
    /// The character's turn this frame (radians, right positive) and the camera's look up (radians).
    pub steer: f32,
    pub pitch: f32,
    /// Pointer mode: the pointer's way this frame (pixels, down positive), the buttons that went down or up (the right
    /// one; down), and the wheel (notches, up positive).
    pub pointer: [f32; 2],
    pub clicks: Vec<(bool, bool)>,
    pub wheel: f32,
    /// A window picked on the wheel.
    pub open: Option<&'static str>,
}

/// What the interface draws of the controller ([`draw`]).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shown {
    pub mode: Mode,
    /// The wheel is up, and the slice pointed at.
    pub wheel: Option<Option<usize>>,
    /// A trigger is held: the right one (true) or the left.
    pub trigger: Option<bool>,
}

/// The controller's state from frame to frame.
#[derive(Default)]
pub struct Pad {
    before: Snapshot,
    pub mode: Mode,
    wheel: Option<Option<usize>>,
}

impl Pad {
    pub fn shown(&self) -> Shown {
        Shown { mode: self.mode, wheel: self.wheel, trigger: if self.wheel.is_some() || self.mode == Mode::Pointer { None } else if self.before.down(Button::R2) { Some(true) } else if self.before.down(Button::L2) { Some(false) } else { None } }
    }

    /// Lets go of everything (the window lost the keys, the controller went): nothing is held or half pressed.
    pub fn rest(&mut self) {
        self.before = Snapshot::default();
        self.wheel = None;
    }

    /// A frame: the controller as it is `now`, `dt` seconds after the frame before.
    pub fn step(&mut self, now: Snapshot, dt: f32) -> Out {
        let before = std::mem::replace(&mut self.before, now);
        let pressed = |b: Button| now.down(b) && !before.down(b);
        let released = |b: Button| !now.down(b) && before.down(b);
        let mut out = Out::default();
        // (the wheel of windows, while Select is held: the stick points, letting go picks)
        if now.down(Button::Select) {
            let at = wheel_slice(now.left);
            // (a slice once pointed at stays while the stick is on its way back to the middle)
            self.wheel = Some(at.or(self.wheel.flatten()));
            return out;
        }
        if released(Button::Select) {
            if let Some(Some(slice)) = self.wheel.take() {
                out.open = Some(WHEEL[slice].1);
                self.mode = Mode::Pointer;
            }
            self.wheel = None;
            return out;
        }
        if pressed(Button::Start) {
            // (a mouse button held as pointer mode ends is let go)
            if self.mode == Mode::Pointer {
                for (button, right) in [(Button::South, false), (Button::West, true)] {
                    if before.down(button) {
                        out.clicks.push((right, false));
                    }
                }
            }
            self.mode = if self.mode == Mode::Play { Mode::Pointer } else { Mode::Play };
            return out;
        }
        if self.mode == Mode::Pointer {
            if pressed(Button::East) {
                self.mode = Mode::Play;
                for (button, right) in [(Button::South, false), (Button::West, true)] {
                    if before.down(button) {
                        out.clicks.push((right, false));
                    }
                }
                return out;
            }
            out.pointer = [eased(now.left[0]) * POINTER * dt, -eased(now.left[1]) * POINTER * dt];
            out.wheel = eased(now.right[1]) * WHEEL_NOTCHES * dt;
            for (button, right) in [(Button::South, false), (Button::West, true)] {
                if pressed(button) {
                    out.clicks.push((right, true));
                }
                if released(button) {
                    out.clicks.push((right, false));
                }
            }
            return out;
        }
        // Playing.
        if now.left[1] > WALK {
            out.held.push(Action::Forward);
        } else if now.left[1] < -WALK {
            out.held.push(Action::Back);
        }
        if now.left[0] > WALK {
            out.held.push(Action::StrafeRight);
        } else if now.left[0] < -WALK {
            out.held.push(Action::StrafeLeft);
        }
        out.steer = eased(now.right[0]) * TURN * dt;
        let (shortcuts, other) = (now.down(Button::R2), now.down(Button::L2));
        if other && !shortcuts {
            // (the left trigger: the right stick zooms)
            if now.right[1] > WALK {
                out.held.push(Action::CameraZoomIn);
            } else if now.right[1] < -WALK {
                out.held.push(Action::CameraZoomOut);
            }
        } else {
            out.pitch = eased(now.right[1]) * LOOK * dt;
        }
        let table: &[(Button, Action)] = if shortcuts {
            &[(Button::Left, Action::HotbarSlot(0)), (Button::Up, Action::HotbarSlot(1)), (Button::Right, Action::HotbarSlot(2)), (Button::Down, Action::HotbarSlot(3)), (Button::West, Action::HotbarSlot(4)), (Button::North, Action::HotbarSlot(5)), (Button::East, Action::HotbarSlot(6)), (Button::South, Action::HotbarSlot(7))]
        } else if other {
            &[(Button::West, Action::HotbarSlot(8)), (Button::North, Action::HotbarSlot(9)), (Button::East, Action::TargetInfo), (Button::South, Action::ToggleWalk)]
        } else {
            &[
                (Button::East, Action::CloseWindows),
                (Button::West, Action::Attack),
                (Button::North, Action::Use),
                (Button::R1, Action::NextHostileTarget),
                (Button::L1, Action::PrevHostileTarget),
                (Button::Right, Action::NextFriendlyTarget),
                (Button::Left, Action::PrevFriendlyTarget),
                (Button::Up, Action::SelectSelf),
                (Button::Down, Action::SitStand),
                (Button::L3, Action::AutoRun),
                (Button::R3, Action::CameraToggleView),
            ]
        };
        out.pressed.extend(table.iter().filter(|(b, _)| pressed(*b)).map(|(_, a)| *a));
        // (jumping is held, as its key is; not while a trigger gives South another meaning)
        if !shortcuts && !other && now.down(Button::South) {
            out.held.push(Action::Jump);
        }
        out
    }
}

/// The controllers of the machine, read through `gilrs`.
pub struct Reader {
    gilrs: gilrs::Gilrs,
    /// The controller last used.
    active: Option<gilrs::GamepadId>,
}

impl Reader {
    /// None where the system gives no access to controllers (said once on the error stream).
    pub fn new() -> Option<Reader> {
        match gilrs::Gilrs::new() {
            Ok(gilrs) => {
                for (_, pad) in gilrs.gamepads() {
                    eprintln!("controller: {} ({:?})", pad.name(), pad.power_info());
                }
                Some(Reader { gilrs, active: None })
            }
            Err(e) => {
                eprintln!("controllers cannot be read here: {e}");
                None
            }
        }
    }

    /// The controller last used as it is now; none without one.
    pub fn snapshot(&mut self) -> Option<Snapshot> {
        while let Some(event) = self.gilrs.next_event() {
            match event.event {
                gilrs::EventType::Connected => eprintln!("controller connected: {}", self.gilrs.gamepad(event.id).name()),
                gilrs::EventType::Disconnected => {
                    eprintln!("controller gone: {}", self.gilrs.gamepad(event.id).name());
                    if self.active == Some(event.id) {
                        self.active = None;
                    }
                }
                gilrs::EventType::ButtonPressed(..) | gilrs::EventType::ButtonChanged(..) | gilrs::EventType::AxisChanged(..) => self.active = Some(event.id),
                _ => {}
            }
        }
        let id = self.active.filter(|id| self.gilrs.connected_gamepad(*id).is_some()).or_else(|| self.gilrs.gamepads().next().map(|(id, _)| id))?;
        let pad = self.gilrs.connected_gamepad(id)?;
        use gilrs::{Axis, Button as B};
        let mut s = Snapshot { left: [pad.value(Axis::LeftStickX), pad.value(Axis::LeftStickY)], right: [pad.value(Axis::RightStickX), pad.value(Axis::RightStickY)], buttons: 0 };
        for (theirs, ours) in [(B::South, Button::South), (B::East, Button::East), (B::West, Button::West), (B::North, Button::North), (B::LeftTrigger, Button::L1), (B::RightTrigger, Button::R1), (B::LeftThumb, Button::L3), (B::RightThumb, Button::R3), (B::Select, Button::Select), (B::Start, Button::Start), (B::DPadUp, Button::Up), (B::DPadDown, Button::Down), (B::DPadLeft, Button::Left), (B::DPadRight, Button::Right)] {
            if pad.is_pressed(theirs) {
                s = s.with(ours);
            }
        }
        // (the triggers have a way: held past half of it, or as a button where the pad has them so)
        for (theirs, ours) in [(B::LeftTrigger2, Button::L2), (B::RightTrigger2, Button::R2)] {
            if pad.button_data(theirs).is_some_and(|d| d.value() > 0.5) || pad.is_pressed(theirs) {
                s = s.with(ours);
            }
        }
        Some(s)
    }
}

/// `mao-client controller [seconds]`: the controllers found, then for that long what is read of the one last used
/// and what it would ask of the game, a line at each change. For finding out what a pad's buttons are taken for.
pub fn watch(seconds: f32) -> Result<(), String> {
    let mut reader = Reader::new().ok_or("the system gives no access to controllers")?;
    println!("Watching for {seconds:.0} seconds: press buttons and move the sticks.");
    let (mut pad, mut last, mut at, started) = (Pad::default(), None, std::time::Instant::now(), std::time::Instant::now());
    while started.elapsed().as_secs_f32() < seconds {
        std::thread::sleep(std::time::Duration::from_millis(16));
        let dt = std::mem::replace(&mut at, std::time::Instant::now()).elapsed().as_secs_f32();
        let Some(now) = reader.snapshot() else { continue };
        // (the sticks to a tenth, so that their trembling is no change)
        let tenth = |v: [f32; 2]| [(v[0] * 10.0).round() / 10.0, (v[1] * 10.0).round() / 10.0];
        let seen = (tenth(now.left), tenth(now.right), now.buttons);
        let out = pad.step(now, dt);
        if last != Some(seen) {
            last = Some(seen);
            let names = [Button::South, Button::East, Button::West, Button::North, Button::L1, Button::R1, Button::L2, Button::R2, Button::L3, Button::R3, Button::Select, Button::Start, Button::Up, Button::Down, Button::Left, Button::Right];
            let down: Vec<String> = names.iter().filter(|b| now.down(**b)).map(|b| format!("{b:?}")).collect();
            println!("left {:?} right {:?} buttons [{}] -> held {:?} pressed {:?} mode {:?}{}", seen.0, seen.1, down.join(" "), out.held, out.pressed, pad.mode, pad.shown().wheel.map_or(String::new(), |w| format!(" wheel {w:?}")));
        }
    }
    if last.is_none() {
        println!("No controller was read.");
    }
    Ok(())
}

/// Draws what the controller shows over the game: the wheel of windows while it is up, the shortcut slots' buttons
/// while a trigger is held, and a line that says pointer mode is on.
pub fn draw(ctx: &egui::Context, palette: &crate::theme::Palette, shown: &Shown) {
    let (accent, text, panel) = (crate::chrome::rgb(palette.accent), crate::chrome::rgb(palette.text), crate::chrome::rgb(palette.panel));
    let screen = ctx.content_rect();
    if let Some(at) = shown.wheel {
        egui::Area::new(egui::Id::unique("controller-wheel")).order(egui::Order::Foreground).fixed_pos(screen.min).interactable(false).show(ctx, |ui| {
            let painter = ui.painter();
            let (centre, radius) = (screen.center(), (screen.height() * 0.28).clamp(120.0, 230.0));
            painter.circle_filled(centre, radius + 58.0, panel.gamma_multiply(0.82));
            painter.circle_stroke(centre, radius + 58.0, egui::Stroke::new(1.0, accent.gamma_multiply(0.6)));
            painter.circle_stroke(centre, radius * 0.42, egui::Stroke::new(1.0, accent.gamma_multiply(0.3)));
            for (n, (name, _)) in WHEEL.iter().enumerate() {
                let turn = n as f32 / WHEEL.len() as f32 * std::f32::consts::TAU;
                let place = centre + egui::vec2(turn.sin(), -turn.cos()) * radius;
                let chosen = at == Some(n);
                if chosen {
                    painter.circle_filled(place, 46.0, accent.gamma_multiply(0.28));
                    painter.circle_stroke(place, 46.0, egui::Stroke::new(1.5, accent));
                }
                painter.text(place, egui::Align2::CENTER_CENTER, *name, egui::FontId::proportional(if chosen { 15.0 } else { 13.0 }), if chosen { accent } else { text });
            }
            let middle = match at {
                Some(n) => format!("Let go: {}", WHEEL[n].0),
                None => "Point with the left stick".to_string(),
            };
            painter.text(centre, egui::Align2::CENTER_CENTER, middle, egui::FontId::proportional(12.0), text.gamma_multiply(0.75));
        });
        return;
    }
    let line = match (shown.mode, shown.trigger) {
        (Mode::Pointer, _) => Some("Pointer:  left stick moves   A click   X right click   right stick scrolls   B back to playing".to_string()),
        (Mode::Play, Some(true)) => Some("Shortcuts:  pad left 1   up 2   right 3   down 4   X 5   Y 6   B 7   A 8".to_string()),
        (Mode::Play, Some(false)) => Some("X shortcut 9   Y shortcut 10   B target's info   A walk or run   right stick zooms".to_string()),
        (Mode::Play, None) => None,
    };
    if let Some(line) = line {
        egui::Area::new(egui::Id::unique("controller-line")).order(egui::Order::Foreground).fixed_pos(screen.min).interactable(false).show(ctx, |ui| {
            let painter = ui.painter();
            let at = egui::pos2(screen.center().x, screen.bottom() - 158.0);
            let galley = painter.layout_no_wrap(line, egui::FontId::proportional(12.0), text);
            let rect = egui::Rect::from_center_size(at, galley.size() + egui::vec2(24.0, 12.0));
            painter.rect_filled(rect, 8.0, panel.gamma_multiply(0.88));
            painter.rect_stroke(rect, 8.0, egui::Stroke::new(1.0, accent.gamma_multiply(0.5)), egui::StrokeKind::Inside);
            painter.galley(rect.center() - galley.size() / 2.0, galley, text);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(buttons: &[Button]) -> Snapshot {
        buttons.iter().fold(Snapshot::default(), |s, b| s.with(*b))
    }

    #[test]
    fn a_stick_at_rest_is_nothing_and_a_little_is_little() {
        assert_eq!((eased(0.0), eased(0.2), eased(-0.25)), (0.0, 0.0, -0.0));
        assert!((eased(1.0) - 1.0).abs() < 1e-6 && (eased(-1.0) + 1.0).abs() < 1e-6);
        // (half way past the rest is a quarter)
        assert!((eased(0.625) - 0.25).abs() < 1e-6);
        assert!(eased(0.4) < 0.05 && eased(0.4) > 0.0 && eased(-0.4) < 0.0);
        // (a stick out of its range is held to it)
        assert_eq!(eased(1.3), 1.0);
    }

    #[test]
    fn the_wheel_s_slices() {
        assert_eq!(wheel_slice([0.0, 0.0]), None);
        assert_eq!(wheel_slice([0.3, 0.3]), None);
        assert_eq!((wheel_slice([0.0, 1.0]), wheel_slice([1.0, 0.0]), wheel_slice([0.0, -1.0]), wheel_slice([-1.0, 0.0])), (Some(0), Some(2), Some(4), Some(6)));
        assert_eq!((wheel_slice([0.7, 0.7]), wheel_slice([0.7, -0.7]), wheel_slice([-0.7, -0.7]), wheel_slice([-0.7, 0.7])), (Some(1), Some(3), Some(5), Some(7)));
        // (just left of up is still up)
        assert_eq!(wheel_slice([-0.2, 0.98]), Some(0));
        assert_eq!(WHEEL.len(), 8);
    }

    #[test]
    fn playing() {
        let mut pad = Pad::default();
        // (the left stick walks and steps aside; the right one turns and looks)
        let out = pad.step(Snapshot { left: [-0.9, 0.9], right: [1.0, -1.0], buttons: 0 }, 0.5);
        assert_eq!(out.held, [Action::Forward, Action::StrafeLeft]);
        assert!((out.steer - TURN * 0.5).abs() < 1e-5 && (out.pitch + LOOK * 0.5).abs() < 1e-5);
        assert!(out.pressed.is_empty() && out.clicks.is_empty() && out.pointer == [0.0, 0.0]);
        // (a stick a little off its middle does nothing)
        let out = pad.step(Snapshot { left: [0.3, -0.4], right: [0.1, 0.2], buttons: 0 }, 0.5);
        assert_eq!(out, Out::default());
        let out = pad.step(Snapshot { left: [0.0, -1.0], ..Default::default() }, 0.1);
        assert_eq!(out.held, [Action::Back]);
        // (a button acts as it goes down, once; jumping is held)
        let out = pad.step(held(&[Button::West, Button::South, Button::R1]), 0.1);
        assert_eq!((out.pressed, out.held), (vec![Action::Attack, Action::NextHostileTarget], vec![Action::Jump]));
        let out = pad.step(held(&[Button::West, Button::South, Button::R1]), 0.1);
        assert_eq!((out.pressed, out.held), (vec![], vec![Action::Jump]));
        let out = pad.step(held(&[Button::North, Button::East, Button::L1, Button::Up, Button::Down, Button::Left, Button::Right, Button::L3, Button::R3]), 0.1);
        assert_eq!(out.pressed, [Action::CloseWindows, Action::Use, Action::PrevHostileTarget, Action::NextFriendlyTarget, Action::PrevFriendlyTarget, Action::SelectSelf, Action::SitStand, Action::AutoRun, Action::CameraToggleView]);
    }

    #[test]
    fn the_triggers_give_the_buttons_other_meanings() {
        let mut pad = Pad::default();
        assert_eq!(pad.step(held(&[Button::R2]), 0.1), Out::default());
        assert_eq!(pad.shown().trigger, Some(true));
        let all = [Button::R2, Button::Left, Button::Up, Button::Right, Button::Down, Button::West, Button::North, Button::East, Button::South];
        let out = pad.step(held(&all), 0.1);
        assert_eq!(out.pressed, (0..8).map(Action::HotbarSlot).collect::<Vec<_>>());
        // (South is a slot then, not a jump)
        assert!(out.held.is_empty());
        let mut pad = Pad::default();
        pad.step(held(&[Button::L2]), 0.1);
        assert_eq!(pad.shown().trigger, Some(false));
        let out = pad.step(Snapshot { right: [0.0, 1.0], ..held(&[Button::L2, Button::West, Button::North, Button::East, Button::South]) }, 0.1);
        assert_eq!(out.pressed, [Action::HotbarSlot(8), Action::HotbarSlot(9), Action::TargetInfo, Action::ToggleWalk]);
        // (with the left trigger the right stick zooms and does not look)
        assert_eq!((out.held, out.pitch), (vec![Action::CameraZoomIn], 0.0));
        let out = pad.step(Snapshot { right: [0.0, -1.0], ..held(&[Button::L2]) }, 0.1);
        assert_eq!(out.held, [Action::CameraZoomOut]);
    }

    #[test]
    fn the_wheel_of_windows() {
        let mut pad = Pad::default();
        // (Select held: the wheel is up and the stick walks nobody)
        assert_eq!(pad.step(Snapshot { left: [0.0, 1.0], ..held(&[Button::Select]) }, 0.1), Out::default());
        assert_eq!(pad.shown().wheel, Some(Some(0)));
        pad.step(Snapshot { left: [1.0, 0.0], ..held(&[Button::Select]) }, 0.1);
        assert_eq!(pad.shown().wheel, Some(Some(2)));
        // (the stick let go first: the slice stays)
        pad.step(held(&[Button::Select]), 0.1);
        assert_eq!(pad.shown().wheel, Some(Some(2)));
        // (Select let go: the window, and pointer mode for it)
        let out = pad.step(Snapshot::default(), 0.1);
        assert_eq!((out.open, pad.mode, pad.shown().wheel), (Some("skills"), Mode::Pointer, None));
        // (pointed at nothing: nothing opens and the mode stays)
        let mut pad = Pad::default();
        pad.step(held(&[Button::Select]), 0.1);
        assert_eq!(pad.shown().wheel, Some(None));
        let out = pad.step(Snapshot::default(), 0.1);
        assert_eq!((out, pad.mode), (Out::default(), Mode::Play));
    }

    #[test]
    fn pointer_mode() {
        let mut pad = Pad::default();
        assert_eq!(pad.step(held(&[Button::Start]), 0.1), Out::default());
        assert_eq!((pad.mode, pad.shown().mode), (Mode::Pointer, Mode::Pointer));
        // (the left stick is the pointer: up on the stick is up on the screen; the right one the wheel; nobody walks)
        let out = pad.step(Snapshot { left: [1.0, 1.0], right: [0.0, 1.0], buttons: 0 }, 0.5);
        assert!((out.pointer[0] - POINTER * 0.5).abs() < 1e-3 && (out.pointer[1] + POINTER * 0.5).abs() < 1e-3 && (out.wheel - WHEEL_NOTCHES * 0.5).abs() < 1e-4);
        assert!(out.held.is_empty() && out.pressed.is_empty() && out.steer == 0.0);
        // (South is the left button, down and up; West the right one)
        assert_eq!(pad.step(held(&[Button::South]), 0.1).clicks, [(false, true)]);
        assert_eq!(pad.step(held(&[Button::South, Button::West]), 0.1).clicks, [(true, true)]);
        assert_eq!(pad.step(held(&[Button::West]), 0.1).clicks, [(false, false)]);
        // (East goes back to playing, and a button still held is let go; East closes no window by it)
        let out = pad.step(held(&[Button::West, Button::East]), 0.1);
        assert_eq!((out.clicks, out.pressed, pad.mode), (vec![(true, false)], vec![], Mode::Play));
        // (still held in the next frame, East is no new press)
        assert!(pad.step(held(&[Button::East]), 0.1).pressed.is_empty());
        // (Start again from pointer mode, a button held: let go)
        pad.step(held(&[Button::Start]), 0.1);
        pad.step(held(&[Button::South]), 0.1);
        let out = pad.step(held(&[Button::South, Button::Start]), 0.1);
        assert_eq!((out.clicks, pad.mode), (vec![(false, false)], Mode::Play));
    }

    #[test]
    fn at_rest() {
        let mut pad = Pad::default();
        pad.step(held(&[Button::Select, Button::West]), 0.1);
        pad.rest();
        assert_eq!(pad.shown(), Shown::default());
        // (a button held through the rest acts again: it was let go of)
        assert_eq!(pad.step(held(&[Button::West]), 0.1).pressed, [Action::Attack]);
    }
}
