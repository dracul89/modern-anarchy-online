//! The interface's frame: the name tags' sight, the windows laid out, the web page, the mouse's line into the world,
//! and what the windows ask for.
use super::*;

impl App {
    /// Lays the interface out, does what it asks and paints it over the world; gives the profile's clock back.
    pub(super) fn draw_interface(&mut self, event_loop: &ActiveEventLoop, size: (u32, u32), view: &wgpu::TextureView, mut prof_t: std::time::Instant) -> std::time::Instant {
        let Some(w) = self.state.as_ref().filter(|w| w.ui.is_some()) else { return prof_t };
        let (camera, radius) = (w.camera, w.scene.radius);
        let aspect = size.0 as f32 / size.1.max(1) as f32;
        let project = |p: mao_render::glam::Vec3| camera.project(p, aspect, radius);
        self.hud.camera_yaw = w.camera.yaw;
        self.sight_names(size, &project);
        let Some(w) = self.state.as_mut() else { return prof_t };
        let Some(ui) = w.ui.as_mut() else { return prof_t };
        // (the Action window's pictures, however it was opened: its key, `/open`, the control center, or kept open)
        if ui.actions.open {
            ui.actions.load_icons(&self.textures);
        }
        prof_t = crate::prof::lap("ui-sight", prof_t);
        let (frame, mut requests) = ui.run(&w.window, &mut self.settings, &self.hud, &project);
        prof_t = crate::prof::lap("ui", prof_t);
        #[cfg(any(windows, target_os = "macos"))]
        self.place_web_page();
        self.web_page_events();
        self.show_pointer(event_loop, frame.cursor);
        self.chat_requests(event_loop, &mut requests);
        self.session_requests(&mut requests);
        self.character_requests(&mut requests);
        self.info_pages();
        self.mouse_line(camera, radius);
        if let Some((item, at)) = requests.use_on.take() {
            self.use_item_on(item, at, camera, radius);
        }
        self.item_requests(&mut requests);
        let Some(w) = self.state.as_mut() else { return prof_t };
        let Some(ui) = w.ui.as_mut() else { return prof_t };
        if requests.hotbars_changed {
            crate::hotbar::save(&ui.hotbars);
        }
        if requests.shortcuts_changed {
            crate::shortcutbar::save(&ui.shortcut_bars);
        }
        prof_t = crate::prof::lap("ui-requests", prof_t);
        ui.paint(&w.gpu, view, size, frame);
        prof_t = crate::prof::lap("paint", prof_t);
        self.window_requests(event_loop, requests);
        prof_t
    }

    /// A name behind a wall is hidden, as the original's tag sprite in the world is: only the tags that would be drawn are
    /// looked at, and each of those every few frames, `nametag::update_sight`.
    pub(super) fn sight_names(&mut self, size: (u32, u32), project: &dyn Fn(mao_render::glam::Vec3) -> Option<[f32; 2]>) {
        let Some(w) = self.state.as_ref() else { return };
        if let Some(z) = self.zones.as_ref() {
            let e = w.camera.eye();
            let eye = [e.x, e.z, e.y];
            self.sight_frame = self.sight_frame.wrapping_add(1);
            let tall = size.1 as f32;
            let in_view = |t: &crate::nametag::Tag| {
                let centre = mao_render::glam::Vec3::from(t.at);
                match (project(centre), project(centre - mao_render::glam::Vec3::new(0.0, 0.0, 0.3))) {
                    // (on the screen, with a margin for the tag's width, and at least half a pixel tall:
                    // `nametag::draw` leaves out what is under a point tall)
                    (Some(c), Some(low)) => (-0.2..=1.2).contains(&c[0]) && (-0.2..=1.2).contains(&c[1]) && ((low[1] - c[1]) * tall).abs() >= 0.5,
                    _ => false,
                }
            };
            crate::nametag::update_sight(&mut self.hud.nameplates, &mut self.sight_kept, self.sight_frame, &in_view, &mut |t| z.line(eye, [t.at[0], t.at[2], t.at[1]]).is_some());
        }
    }

    /// The web page follows its window: opened when it opens, moved with it, gone when it closes.
    #[cfg(any(windows, target_os = "macos"))]
    pub(super) fn place_web_page(&mut self) {
        let Some(w) = self.state.as_mut() else { return };
        let Some(ui) = w.ui.as_mut() else { return };
        match ui.browser_bounds() {
            Some(bounds) => {
                // (a page for another request replaces it, the old one let go only once the new one is up so that
                // WebView2's browser, and the site's session, stay)
                let mut retired = None;
                if ui.browser.fresh {
                    ui.browser.fresh = false;
                    match w.page.as_mut() {
                        Some(page) if ui.browser.request.as_ref() == Some(&page.request) => page.reopen(),
                        _ => {
                            retired = w.page.take();
                            if retired.as_ref().is_some_and(|p| p.claims_on_close()) {
                                crate::net::request_claims(false);
                            }
                        }
                    }
                }
                if w.page.is_none() {
                    if let Some(request) = ui.browser.request.clone() {
                        let data = crate::settings::Settings::local_path().parent().map_or_else(|| std::path::PathBuf::from("Browser"), |d| d.join("Browser"));
                        match crate::browser::Page::open(&w.window, &request, bounds, data, ui.browser.event_sink()) {
                            Ok(page) => w.page = Some(page),
                            Err(e) => {
                                ui.browser.open = false;
                                eprintln!("the web page could not be opened: {e}");
                            }
                        }
                    }
                }
                if let Some(page) = w.page.as_mut() {
                    // (the interface hidden by its key: the page, a window of its own, goes with it)
                    if ui.is_hidden() {
                        page.hide();
                    } else {
                        page.place(bounds);
                    }
                    for what in std::mem::take(&mut ui.browser.navigate) {
                        page.navigate(what);
                    }
                    ui.browser.status = page.url();
                }
                drop(retired);
            }
            None => {
                if let Some(page) = w.page.as_mut() {
                    // (the daily rewards' window gone: the server is asked to hand over what was claimed)
                    if page.claims_on_close() {
                        crate::net::request_claims(false);
                    }
                    page.hide();
                }
            }
        }
    }

    /// What the web page asks for.
    pub(super) fn web_page_events(&mut self) {
        let Some(ui) = self.state.as_mut().and_then(|w| w.ui.as_mut()) else { return };
        for event in ui.browser.take_events() {
            match event {
                // (SlotOpenMarketSendWindow: only with the Alien Invasion expansion, stat 389's bit 8)
                crate::browser::Event::OpenMarketSendWindow => {
                    if self.hud.stats.get(&389).copied().unwrap_or(0) & 8 != 0 {
                        ui.market_send.show_window();
                    } else {
                        self.hud.say(crate::feedback::plain("Feedback_YouMustHaveAlienInvasion"));
                    }
                }
            }
        }
    }

    /// Over the world the pointer shows what is under it, `InputConfig_t::CheckObjectUnderMouse`: the thing
    /// GetObjectUnderColLine gives, as a right click would take it.
    pub(super) fn show_pointer(&mut self, event_loop: &ActiveEventLoop, cursor: egui::CursorIcon) {
        let world_look = self.live.is_some().then(|| {
            let under = crate::picking::under_line(&self.pointer.line, self.hud.selected);
            let class = under.and_then(|(kind, id)| self.hud.pickables.iter().find(|p| p.kind == kind && p.id == id)).map_or(crate::picking::Class::Nothing, |p| p.class);
            let look = crate::pointer::world(class, self.modifiers.control_key(), self.modifiers.shift_key(), crate::prefs::on("DoubleclickAction"));
            crate::pointer::with_mode(look, crate::prefs::get("MouseCursorMode").map_or(2, |v| v as i64))
        });
        let Some(w) = self.state.as_mut() else { return };
        let Some(ui) = w.ui.as_mut() else { return };
        ui.pointer(event_loop, &w.window, cursor, world_look);
    }

    /// The info view's item pages: N3's item descriptions, built here from the database; a mission's from the journal's
    /// list.
    pub(super) fn info_pages(&mut self) {
        let Some(ui) = self.state.as_mut().and_then(|w| w.ui.as_mut()) else { return };
        for url in ui.info.take_requests() {
            // (a mission's experience is told by who reads it and where: `missionlog::Reader`)
            let record = self.textures.db().get(mao_formats::resource::Id { kind: mao_formats::playfield::KIND, instance: self.hud.playfield }).ok().flatten();
            let shadowlands = record.as_deref().and_then(mao_formats::playfield::flag_words).is_some_and(|w| w[0] & 2 != 0);
            let reader = crate::missionlog::Reader::of(&self.hud.stats, shadowlands);
            let mission = ui.mission_log.page(&url, crate::gametime::server_now(), reader, self.textures.db()).or_else(|| ui.mission.page(&url, crate::gametime::server_now(), reader, self.textures.db()));
            if let Some(page) = mission.or_else(|| crate::gui::iteminfo::page(self.textures.db(), &url, &self.hud.stats)) {
                ui.info.show_page(&url, &page);
            }
        }
    }

    /// The mouse's line, cut short where it meets the ground or a surface of the playfield, and what it meets now and then
    /// (`picking`; `n3Camera_t::SetMousePos`, FUN_1001fe47). What is under the pointer is looked at every frame
    /// (`InputConfig_t::CheckObjectUnderMouse`).
    pub(super) fn mouse_line(&mut self, camera: Camera, radius: f32) {
        let Some(w) = self.state.as_ref() else { return };
        if self.live.is_some() {
            if self.pointer.due(std::time::Instant::now()) {
                let size = w.window.inner_size();
                let aspect = size.width as f32 / size.height.max(1) as f32;
                let (from, along) = camera.ray(self.last.0 as f32 / size.width.max(1) as f32, self.last.1 as f32 / size.height.max(1) as f32, aspect, radius);
                let mut to = from + along * crate::picking::LENGTH;
                if let Some((hit, _)) = self.zones.as_ref().and_then(|z| z.line([from.x, from.z, from.y], [to.x, to.z, to.y])) {
                    to = mao_render::glam::Vec3::new(hit[0], hit[2], hit[1]);
                }
                if let Some(p) = self.ground.as_ref().and_then(|(terrain, offset)| ground_on_line(from, along, &|x, y| terrain.height_at(x, y, terrain.height_scale) + offset)) {
                    let p = mao_render::glam::Vec3::new(p[0], p[2], p[1]);
                    if (p - from).length() < (to - from).length() {
                        to = p;
                    }
                }
                self.pointer.line = crate::picking::on_line(&self.hud.pickables, from.into(), to.into(), self.steering.is_first_person());
            }
            let under = crate::picking::under_line(&self.pointer.line, self.hud.selected);
            self.pointer.under.set(under, std::time::Instant::now());
        }
    }

    /// An item let go over something in the world is used on it: `N3Msg_UseItemOnItem`.
    pub(super) fn use_item_on(&mut self, item: (u32, u32), at: (f32, f32), camera: Camera, radius: f32) {
        let Some(w) = self.state.as_ref() else { return };
        let size = w.window.inner_size();
        match self.pointer.under.get() {
            // (the identity type 0x9c52 takes nothing: GUI.dll's FUN_100cbcb5)
            Some((0x9c52, _)) => crate::dropitem::forget(),
            Some((kind, id)) => {
                crate::dropitem::forget();
                self.keys.use_on = (self.keys.use_on.0.wrapping_add(1), item, (kind, id));
                if let Some(live) = &self.live {
                    let _ = live.input.send(self.keys);
                }
            }
            // (nothing there but the ground: the drop's tests and boxes, `dropitem`. Where there is no
            // terrain, inside, nothing is met and nothing happens.)
            None => {
                let (from, along) = camera.ray(at.0 / size.width.max(1) as f32, at.1 / size.height.max(1) as f32, size.width as f32 / size.height.max(1) as f32, radius);
                let met = self.ground.as_ref().and_then(|(terrain, offset)| ground_on_line(from, along, &|x, y| terrain.height_at(x, y, terrain.height_scale) + offset));
                match (met, self.hud.position) {
                    (Some(point), Some(own)) => {
                        let distance = ((point[0] - own[0]).powi(2) + (point[1] - own[1]).powi(2) + (point[2] - own[2]).powi(2)).sqrt();
                        crate::dropitem::over_terrain(point, distance);
                    }
                    _ => crate::dropitem::forget(),
                }
            }
        }
    }
}
