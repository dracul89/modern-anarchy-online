//! What the interface's windows ask for, done: the chat's commands, what goes to the server, and the window's own
//! settings.
use super::*;

impl App {
    /// The chat window's lines and commands.
    pub(super) fn chat_requests(&mut self, event_loop: &ActiveEventLoop, requests: &mut crate::ui::Requests) {
        let Some(ui) = self.state.as_mut().and_then(|w| w.ui.as_mut()) else { return };
        for out in requests.chat.drain(..) {
            match out {
                // (this one is for the client itself)
                crate::chatwindow::Out::Camp => self.keys.camp = self.keys.camp.wrapping_add(1),
                crate::chatwindow::Out::Pet(line) => crate::net::pet_line(line),
                crate::chatwindow::Out::Tower(rest) => crate::net::tower_line(rest),
                crate::chatwindow::Out::Duel(what) => {
                    self.keys.duel = (self.keys.duel.0.wrapping_add(1), what);
                    // (an answer, typed or pressed, takes the challenge's box down)
                    if what != 0 {
                        self.hud.duel = (self.hud.duel.0.wrapping_add(1), None);
                    }
                }
                crate::chatwindow::Out::PetDuel(what) => self.keys.pet_duel = (self.keys.pet_duel.0.wrapping_add(1), what),
                crate::chatwindow::Out::Server(text) => crate::net::server_command(text),
                crate::chatwindow::Out::TextCommand { action, value } => crate::net::text_command(action, value),
                crate::chatwindow::Out::OrgCommand { command, targeted, text } => crate::net::org_command(command, targeted, text),
                crate::chatwindow::Out::RaidCommand { command, ids } => crate::net::raid_command(command, ids),
                crate::chatwindow::Out::RolePlay => crate::net::role_play(),
                // (the client's own test words, `crate::fxtest`, or a script of the game's)
                crate::chatwindow::Out::FxScript(line) => fx_script(line),
                crate::chatwindow::Out::Perf => {
                    self.settings.perf_overlay = !self.settings.perf_overlay;
                    self.settings.save();
                }
                crate::chatwindow::Out::Quit => event_loop.exit(),
                crate::chatwindow::Out::ToggleWindow { name } => {
                    // (FUN_100b7da5: a name it does not know does nothing)
                    let open = !ui.window_open(name.trim().to_lowercase().as_str());
                    ui.set_window(&name, open);
                }
                crate::chatwindow::Out::Assist { name } => crate::net::assist(name),
                crate::chatwindow::Out::Window { name, open } => {
                    ui.set_window(&name, open);
                }
                crate::chatwindow::Out::Waypoint { x, z } => {
                    self.keys.goto = (self.keys.goto.0.wrapping_add(1), [x, z]);
                    if let Some(live) = &self.live {
                        let _ = live.input.send(self.keys);
                    }
                }
                crate::chatwindow::Out::SelectSelf => self.keys.select_self = self.keys.select_self.wrapping_add(1),
                // (a yes/no value of the original's own, as `ShowFightTargetNCU`: set where the control center
                // keeps them)
                crate::chatwindow::Out::SetOption { name, value } if ui.control_center.as_ref().is_some_and(|cc| matches!(cc.store.get(&name), Some(crate::gui::variant::Variant::Bool(_)))) => {
                    let on = matches!(value.to_lowercase().as_str(), "on" | "true" | "1" | "yes");
                    if let Some(cc) = ui.control_center.as_mut() {
                        cc.store.set_user(&name, crate::gui::variant::Variant::Bool(on));
                    }
                    ui.chat.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, format!("{name} {}", if on { "on" } else { "off" })));
                }
                crate::chatwindow::Out::SetOption { name, value } => {
                    let line = self.settings.set_option(&name, &value);
                    // (a camera chosen so takes over at once)
                    let mode = camera_mode(&self.settings.camera_mode);
                    if self.steering.mode != mode && self.steering.mode != crate::camera::Mode::First {
                        self.steering.set_mode(mode);
                    }
                    ui.chat.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, line));
                    self.settings.save();
                }
                // (`/dvalue`, FUN_100b7716: a value of the original's shown, or set to what the text works out
                // to as an expression, held to the value's range; one that is not there is made)
                crate::chatwindow::Out::DValue { name, value } => stored_value(ui, &self.hud.stats, name, value),
                crate::chatwindow::Out::Follow => self.keys.follow = self.keys.follow.wrapping_add(1),
                // (`/viewdist`, `/chardist`: the original's preference and value set, which the option
                // window shows, and this client's distances from them as the option window maps them)
                crate::chatwindow::Out::ViewDist(share) => {
                    if let Some(cc) = ui.control_center.as_mut() {
                        cc.store.set_user("ViewDistance", crate::gui::variant::Variant::Float(share));
                    }
                    self.settings.view_distance = crate::chat_commands::view_distance_metres(share);
                    self.settings.save();
                }
                crate::chatwindow::Out::CharDist(d) => {
                    if let Some(cc) = ui.control_center.as_mut() {
                        cc.store.set_user("DisplayCharViewDistance", crate::gui::variant::Variant::Int32(d));
                    }
                    self.settings.char_distance = crate::chat_commands::char_distance_metres(d);
                    self.settings.save();
                }
                crate::chatwindow::Out::Vicinity { kind, text } => crate::net::speak(kind, text, Vec::new()),
                crate::chatwindow::Out::Social { id } => self.keys.social = (self.keys.social.0.wrapping_add(1), id),
                other => crate::net::send_chat(other),
            }
        }
    }

    /// What the windows send to the server: the market, missions, conversations, shops and mail; and the lines they tell.
    pub(super) fn session_requests(&mut self, requests: &mut crate::ui::Requests) {
        if let Some(deposit) = requests.market_send.take() {
            self.keys.market = (self.keys.market.0.wrapping_add(1), deposit);
        }
        for command in std::mem::take(&mut requests.mission_log) {
            if let Some(live) = &self.live {
                let _ = live.mission_log.send(command);
            }
        }
        // (FUN_10067956: a waypoint goes for its own mission; FUN_10067d5f: a new one takes the old one's place)
        if let Some(gone) = requests.waypoint_gone.take() {
            if crate::missionlog::waypoint_goes(self.hud.waypoint_of, gone) {
                (self.hud.waypoint, self.hud.waypoint_of) = (None, None);
            }
        }
        if let Some(waypoint) = requests.waypoint.take() {
            (self.hud.waypoint, self.hud.waypoint_of) = (Some(waypoint), requests.waypoint_of.take());
        }
        for line in std::mem::take(&mut requests.lines) {
            self.hud.say(line);
        }
        for name in std::mem::take(&mut requests.feedback) {
            self.hud.say(crate::feedback::plain(name));
        }
        for command in std::mem::take(&mut requests.npc_chat) {
            if let Some(live) = &self.live {
                let _ = live.npc_chat.send(command);
            }
        }
        if let Some(command) = requests.shop.take() {
            if let Some(live) = &self.live {
                let _ = live.shop.send(command);
            }
        }
        if let Some(command) = requests.mail.take() {
            if let Some(live) = &self.live {
                let _ = live.mail.send(command);
            }
        }
        if let Some(command) = requests.mission {
            self.keys.mission = (self.keys.mission.0.wrapping_add(1), command);
            if let Some(live) = &self.live {
                let _ = live.input.send(self.keys);
            }
        }
        // (the AGG/DEF slider let go: `N3Msg_SetAggDef` at once, as the original; stat 51 itself stays as the
        // server has it, the slider keeping the value it was let go at, `vitals::aggdef_shown`)
        if let Some(v) = requests.aggdef {
            self.keys.aggdef = (self.keys.aggdef.0.wrapping_add(1), v);
            if let Some(live) = &self.live {
                let _ = live.input.send(self.keys);
            }
        }
    }

    /// What the windows ask the character to do.
    pub(super) fn character_requests(&mut self, requests: &mut crate::ui::Requests) {
        if let Some(which) = requests.target {
            self.target_button(which);
        }
        if let Some(g) = requests.goto {
            self.keys.goto = (self.keys.goto.0.wrapping_add(1), g);
            if let Some(live) = &self.live {
                let _ = live.input.send(self.keys);
            }
        }
        if let (Some(slot), Some(ui)) = (requests.press, self.state.as_mut().and_then(|w| w.ui.as_mut())) {
            press_slot(ui, slot, &mut self.keys, &mut self.hud);
        }
        if let Some(take) = requests.loot_take.take() {
            self.container_request(take);
        }
        if let Some((rank, train)) = requests.train_perk.take() {
            self.keys.train_perk = (self.keys.train_perk.0.wrapping_add(1), rank, train);
        }
        if let Some(id) = requests.select_id.take() {
            self.keys.select_id = (self.keys.select_id.0.wrapping_add(1), id);
        }
        if let Some((kind, id)) = requests.use_object.take() {
            self.keys.pick = (self.keys.pick.0.wrapping_add(1), kind, id, crate::picking::Deed::SelectAndUse);
        }
        if let Some(nano) = requests.cast_id.take() {
            self.keys.cast = (self.keys.cast.0.wrapping_add(1), nano);
        }
        if let Some(nano) = requests.cancel_nano.take() {
            self.keys.cancel = (self.keys.cancel.0.wrapping_add(1), nano);
        }
        if let Some(answer) = requests.teleport.take() {
            self.keys.grid = (self.keys.grid.0.wrapping_add(1), answer);
        }
        if requests.signup != crate::signup::Ask::None {
            self.keys.signup = (self.keys.signup.0.wrapping_add(1), std::mem::take(&mut requests.signup));
        }
        if let Some(command) = requests.city.take() {
            self.keys.city = (self.keys.city.0.wrapping_add(1), command);
        }
    }

    /// A button of the control center's target view.
    pub(super) fn target_button(&mut self, which: u8) {
        match which {
            0 => self.keys.select_self = self.keys.select_self.wrapping_add(1),
            // (the other control's button: `N3Msg_PerformSpecialAction(0xb)`, GUI.dll 0x10073651, which
            // the attack key does too)
            1 => self.keys.commands[4] = self.keys.commands[4].wrapping_add(1),
            // (the camera modes: first person, third person, and which third person)
            2 => self.steering.set_mode(crate::camera::Mode::First),
            3 => {
                if self.steering.is_first_person() {
                    self.steering.toggle_view();
                }
            }
            _ => {
                self.settings.camera_mode = ["lock", "rubber", "trail"][(which as usize - 4).min(2)].to_string();
                self.settings.save();
                // (changed without a word: the game's texts have none for it)
                self.steering.set_mode(camera_mode(&self.settings.camera_mode));
            }
        }
        if let Some(live) = &self.live {
            let _ = live.input.send(self.keys);
        }
    }

    /// Something moved in or out of an open container.
    pub(super) fn container_request(&mut self, take: crate::loot::Take) {
        match take {
            crate::loot::Take::One { handle, place } => {
                self.keys.take = (self.keys.take.0.wrapping_add(1), handle, place);
                // (the item leaves its window at once: the shared one's, or a backpack's by the handle)
                if let Some(loot) = self.hud.loot.iter_mut().find(|l| l.handle == handle) {
                    loot.items.retain(|i| i.slot != place);
                }
                if let Some(bag) = self.hud.bags.iter_mut().find(|b| b.handle == handle) {
                    bag.items.retain(|i| i.slot != place);
                }
            }
            crate::loot::Take::Put { identity, from } => {
                self.keys.put = (self.keys.put.0.wrapping_add(1), identity.0, identity.1, from);
            }
            // (nothing moves in the windows until the server's answer, as with an inventory item put in)
            crate::loot::Take::Across { handle, place, into } => {
                self.keys.across = (self.keys.across.0.wrapping_add(1), handle, place, into.0, into.1);
            }
            crate::loot::Take::Join { handle, onto, held } => {
                self.keys.bag_join = (self.keys.bag_join.0.wrapping_add(1), handle, onto, held);
            }
            crate::loot::Take::Split { handle, place, count } => {
                self.keys.bag_split = (self.keys.bag_split.0.wrapping_add(1), handle, place, count);
            }
            crate::loot::Take::Delete { handle, place, low, high } => {
                self.keys.bag_delete = (self.keys.bag_delete.0.wrapping_add(1), handle, place, low, high);
            }
            crate::loot::Take::Use { handle, place } => {
                self.keys.bag_use = (self.keys.bag_use.0.wrapping_add(1), handle, place);
            }
        }
    }

    /// What is done with the inventory's items, and an action clicked.
    pub(super) fn item_requests(&mut self, requests: &mut crate::ui::Requests) {
        if let Some((item, position)) = requests.item_drop.take() {
            self.keys.drop = (self.keys.drop.0.wrapping_add(1), item, position);
        }
        for place in requests.item_uses.drain(..) {
            self.keys.fire = (self.keys.fire.0.wrapping_add(1), place);
        }
        for (from, onto) in requests.item_combines.drain(..) {
            self.keys.combine = (self.keys.combine.0.wrapping_add(1), from, onto);
        }
        // (an item used on another of one's own: the same message as an item used on something in the world)
        for (item, onto) in requests.item_use_ons.drain(..) {
            self.keys.use_on = (self.keys.use_on.0.wrapping_add(1), item, onto);
        }
        for (onto, held) in requests.item_joins.drain(..) {
            self.keys.join = (self.keys.join.0.wrapping_add(1), onto, held);
        }
        for (place, count) in requests.item_splits.drain(..) {
            self.keys.split = (self.keys.split.0.wrapping_add(1), place, count);
        }
        for place in requests.item_deletes.drain(..) {
            self.keys.delete = (self.keys.delete.0.wrapping_add(1), place);
        }
        for (from, to) in requests.item_moves.drain(..) {
            self.keys.mv = (self.keys.mv.0.wrapping_add(1), from, to);
        }
        if let Some(action) = requests.action.take() {
            fire_action(&action, &mut self.keys, &mut self.hud);
            if let Some(live) = &self.live {
                let _ = live.input.send(self.keys);
            }
        }
    }

    /// What the options window asks of the window itself, and the settings kept.
    pub(super) fn window_requests(&mut self, event_loop: &ActiveEventLoop, requests: crate::ui::Requests) {
        let Some(w) = self.state.as_mut() else { return };
        let Some(ui) = w.ui.as_mut() else { return };
        if let Some(theme) = requests.theme {
            self.settings.theme = theme;
            ui.switch_theme(&self.settings);
            self.settings.save();
        }
        if let Some(dir) = requests.gui_dir {
            self.settings.gui_dir = dir;
            ui.switch_theme(&self.settings);
            self.settings.save();
        }
        if let Some(preset) = requests.preset {
            preset.apply(&mut self.settings);
        }
        // (a stack being split by the mouse: the pointer goes back to where the button went down after every
        // move, `WindowController_c::SetMousePosition` in FUN_10041ca4)
        if let Some((x, y)) = crate::gear::count_hold() {
            let _ = w.window.set_cursor_position(winit::dpi::PhysicalPosition::new(x, y));
        }
        if let Some(mode) = requests.mode {
            self.settings.mode = mode;
            apply_mode(&w.window, mode, &self.settings.monitors, self.settings.span_fill);
            self.settings.save();
        }
        if let Some((width, height)) = requests.size {
            // (a window over a span of monitors keeps the span's size: the size set is the framed window's)
            if !super::spanned() {
                let _ = w.window.request_inner_size(PhysicalSize::new(width, height));
            }
            if self.settings.mode == WindowMode::Windowed {
                keep_on_screen(&w.window);
            }
            self.settings.save();
        }
        if requests.save {
            self.settings.save();
        }
        if requests.quit {
            event_loop.exit();
        }
    }
}

/// `/fxscript`: the client's own test words, or a script of the game's.
fn fx_script(line: String) {
    match crate::fxtest::parse(&line) {
        Some(crate::fxtest::Test::Strike { metres, count }) => {
            let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.subsec_nanos());
            for k in 0..count {
                let right = (crate::lightning::unit(seed, k * 2) - 0.5) * metres * if count > 1 { 0.6 } else { 0.0 };
                crate::fxtest::queue(k as f32 * 1.3, crate::fxtest::Place::Ahead { ahead: metres, right }, seed.wrapping_add(k.wrapping_mul(0x9e37_79b1)));
            }
        }
        Some(crate::fxtest::Test::Weather(v)) => crate::precipitation::hold(v),
        Some(crate::fxtest::Test::Confetti(on)) => crate::confetti::hold(on),
        Some(crate::fxtest::Test::Victory(side)) => crate::victory::hold(side),
        Some(crate::fxtest::Test::List) => {}
        None => crate::net::fxs_command(line),
    }
}

/// `/dvalue`, FUN_100b7716: a value of the original's shown, or set to what the text works out to as an expression, held
/// to the value's range; one that is not there is made.
fn stored_value(ui: &mut Ui, stats: &std::collections::BTreeMap<u32, i64>, name: String, value: Option<String>) {
    let escape = |t: &str| t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let shown = |v: &crate::gui::variant::Variant| escape(&String::from_utf8_lossy(&v.as_string()));
    let line = match (ui.control_center.as_mut(), value) {
        (None, _) => "The stored settings are not loaded.".to_string(),
        (Some(cc), None) => match cc.store.get(&name) {
            Some(v) => format!("Variable &lt;{}&gt; is &lt;{}&gt;", escape(&name), shown(v)),
            None => format!("Can't find option &lt;{}&gt;.", escape(&name)),
        },
        (Some(cc), Some(text)) => {
            let old = cc.store.get(&name).map_or("none".to_string(), shown);
            match cc.store.eval(&text, stats, &|_| None) {
                Some(mut new) => {
                    if let Some((low, high)) = cc.store.range(&name) {
                        let n = new.as_double();
                        if n < low || n > high {
                            let held = n.clamp(low, high);
                            new = match new {
                                crate::gui::variant::Variant::Float(_) => crate::gui::variant::Variant::Float(held as f32),
                                crate::gui::variant::Variant::Double(_) => crate::gui::variant::Variant::Double(held),
                                _ => crate::gui::variant::Variant::Int32(held as i32),
                            };
                        }
                    }
                    let said = shown(&new);
                    cc.store.set_user(&name, new);
                    format!("Changed variable &lt;{}&gt; from &lt;{old}&gt; to &lt;{said}&gt;", escape(&name))
                }
                None => format!("Invalid syntax: {} . Use /dvalue &lt;OptionName&gt; [value]", escape(&text)),
            }
        }
    };
    ui.chat.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, mao_net::chat::plain(&line)).with_markup("", &line));
}
