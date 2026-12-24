//! A frame of the window: what came from the network taken in, the character and the camera moved on, the effects
//! gathered, the world drawn, the interface over it, and the picture shown.
use super::*;

impl App {
    /// Draws a frame.
    pub(super) fn draw_frame(&mut self, event_loop: &ActiveEventLoop) {
        let mut prof_t = std::time::Instant::now();
        self.queued_presses();
        // The game's camera is stepped once the character's place for this frame is known (below).
        let dt = self.last_follow.elapsed().as_secs_f32().min(0.25);
        self.last_follow = std::time::Instant::now();
        if self.live.is_some() {
            self.take_updates(event_loop);
            if self.hud.position.is_some() {
                self.follow_character(dt);
            }
        }
        self.gather_effects();
        prof_t = crate::prof::lap("update", prof_t);
        self.apply_vsync();
        let Some(w) = self.state.as_mut() else { return };
        // (a zoning under way: no frame, the last picture stays, as the original's 3D view is off between
        // `TeleportStartedMessage` and the new playfield: `loading::frozen`)
        if crate::loading::frozen() {
            flush_uploads(&w.gpu);
            return;
        }
        let Some(frame) = self.next_picture() else { return };
        let window_view = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());
        prof_t = crate::prof::lap("acquire", prof_t);
        let Some(w) = self.state.as_mut() else { return };
        let size = (w.config.width, w.config.height);
        // (the colour filter for players who do not tell some colours apart, the client's own: with it on the
        // frame, world and interface, is drawn into the filter's picture and that goes to the window through the
        // filter's matrix at the end; off, the frame goes to the window as before and the pass is let go)
        let filter_matrix = (self.settings.colour_filter != mao_render::colourfilter::ColourVision::Usual && self.settings.colour_strength > 0.0)
            .then(|| mao_render::colourfilter::matrix(self.settings.colour_filter, self.settings.colour_strength));
        let view = match filter_matrix {
            Some(_) => w.filter.get_or_insert_with(|| mao_render::colourfilter::ColourFilter::new(&w.gpu, w.config.format)).target(&w.gpu, size),
            None => {
                w.filter = None;
                window_view.clone()
            }
        };
        if self.live.is_some() {
            self.light_the_scene();
        }
        self.renderer_settings();
        let camera = self.frame_camera();
        self.tell_view(&camera, size, dt);
        self.blob_shadows(&camera);
        self.under_liquid(&camera);
        if std::mem::take(&mut self.screenshot) {
            self.save_screenshot(camera, size);
        }
        let Some(w) = self.state.as_mut() else { return };
        prof_t = crate::prof::lap("scene", prof_t);
        w.renderer.draw(&w.gpu, &w.scene, &camera, &view, size);
        prof_t = crate::prof::lap("draw", prof_t);
        self.note_stats(size);
        prof_t = self.draw_interface(event_loop, size, &view, prof_t);
        let Some(w) = self.state.as_mut() else { return };
        if let (Some(matrix), Some(filter)) = (&filter_matrix, &w.filter) {
            filter.apply(&w.gpu, matrix, &window_view);
        }
        w.window.pre_present_notify();
        w.gpu.queue.present(frame);
        if w.window.is_visible() == Some(false) {
            w.window.set_visible(true);
        }
        self.picture_shown();
        crate::prof::lap("present", prof_t);
        crate::prof::frame();
        quit_after(event_loop);
    }

    /// Queued hotbar presses fire as soon as something in their slot is ready.
    pub(super) fn queued_presses(&mut self) {
        let Some(ui) = self.state.as_mut().and_then(|w| w.ui.as_mut()) else { return };
        let now = ui.now();
        for action in ui.hotbars.tick(now) {
            fire_action(&action, &mut self.keys, &mut self.hud);
        }
        // (what the client said since the last frame goes to the chat window as its feedback lines, where
        // the original writes its messages: there is no message box of the client's own)
        if let Some(text) = crate::span::told() {
            self.hud.told.push(text);
        }
        for text in self.hud.told.drain(..) {
            ui.chat.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, text));
        }
        self.send_keys();
    }

    /// What the player does, for the network thread: only a change goes (a redraw can come thousands of times a second).
    fn send_keys(&mut self) {
        let Some(live) = self.live.as_ref().filter(|_| self.keys != self.last_sent) else { return };
        self.last_sent = self.keys;
        let _ = live.input.send(self.keys);
    }

    /// The frame's view, at once, for the characters it will show next.
    fn tell_view(&mut self, camera: &Camera, (width, height): (u32, u32), dt: f32) {
        self.keys.view = Some(crate::sight::View::of(camera, width as f32 / height.max(1) as f32, self.keys.view, dt));
        self.send_keys();
    }

    /// The wait for the monitor's refresh, when the options window changed it: the surface is set up anew between two
    /// frames, before this one's picture is taken from it.
    pub(super) fn apply_vsync(&mut self) {
        let Some(w) = self.state.as_mut() else { return };
        if self.applied_vsync != self.settings.vsync {
            self.applied_vsync = self.settings.vsync;
            w.config.present_mode = present_mode(&w.surface, &w.gpu, self.settings.vsync);
            w.surface.configure(&w.gpu.device, &w.config);
            eprintln!("present mode: {:?}", w.config.present_mode);
        }
    }

    /// The window's next picture to draw into; none when there is none now.
    pub(super) fn next_picture(&mut self) -> Option<wgpu::SurfaceTexture> {
        let w = self.state.as_mut()?;
        match w.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => Some(frame),
            // (macOS: a window not on the screen is given no picture to draw into, so the window that waits hidden
            // for its first frame would wait for ever, drawing nothing and setting the surface up anew at every
            // turn, which cost graphics memory by the gigabyte. It is shown, and its next frame is drawn. A window
            // that is truly out of sight, minimized or on another desktop, is left alone and asked again shortly.)
            wgpu::CurrentSurfaceTexture::Occluded | wgpu::CurrentSurfaceTexture::Timeout => {
                flush_uploads(&w.gpu);
                if w.window.is_visible() == Some(false) {
                    w.window.set_visible(true);
                } else {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                None
            }
            _ => {
                flush_uploads(&w.gpu);
                w.surface.configure(&w.gpu.device, &w.config);
                None
            }
        }
    }

    /// What the renderer says of the frame, for the profile and the performance overlay.
    pub(super) fn note_stats(&mut self, size: (u32, u32)) {
        let Some(w) = self.state.as_mut() else { return };
        let stats = w.renderer.stats;
        for (name, took) in stats.times {
            if !name.is_empty() {
                crate::prof::add(name, took);
            }
        }
        self.hud.draw_info = format!("{} of {} parts in {} draws, {} in shadow", stats.drawn, stats.parts, stats.calls, stats.shadow_drawn);
        if self.settings.perf_overlay {
            let g = &mut self.hud.gpu;
            if g.adapter.is_empty() {
                let info = w.gpu.adapter.get_info();
                g.adapter = format!("{}, {:?}", info.name, info.backend);
            }
            g.gpu_ms = w.renderer.gpu_ms;
            // (the memory report walks every allocation: once in a while is enough)
            if self.perf_memory_at.elapsed() > std::time::Duration::from_secs(2) {
                self.perf_memory_at = std::time::Instant::now();
                g.gpu_memory = Renderer::gpu_memory(&w.gpu);
            }
            g.drawn = (stats.drawn, stats.parts, stats.shadow_drawn, stats.calls);
            let scale = w.renderer.render_scale.clamp(0.4, 1.0);
            g.window_size = size;
            g.render_size = if scale < 0.999 { ((size.0 as f32 * scale).round() as u32, (size.1 as f32 * scale).round() as u32) } else { size };
            g.antialiasing = w.renderer.antialiasing.name();
        }
    }

    /// A picture was presented.
    pub(super) fn picture_shown(&self) {
        // (`MAO_WINDOW_UP=<file>`: written once the window shows what it draws, the third frame presented; the
        // character list's window, which kept the loading screen up until now, goes when it sees it: `launcher.rs`)
        let shown = FRAMES_SHOWN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if shown == 2
            && let Some(file) = std::env::var_os("MAO_WINDOW_UP")
        {
            let _ = std::fs::write(file, b"up");
        }
        // (the login's loading screen starts to go once the world is in and the window shows it: the window's
        // first frames take seconds, all that is in sight read in them, and begun with the first update the
        // screen was half gone before it was seen)
        if shown >= 2 && self.world_in && !LOAD_CLOSED.swap(true, std::sync::atomic::Ordering::Relaxed) {
            crate::loading::done();
        }
    }
}

/// `MAO_QUIT_AFTER=<seconds>`: the window closes by itself that long after it opened, for a timed run such as a
/// `MAO_PROFILE` one.
fn quit_after(event_loop: &ActiveEventLoop) {
    static QUIT_AFTER: std::sync::OnceLock<Option<(std::time::Instant, f32)>> = std::sync::OnceLock::new();
    if let Some((opened, after)) = QUIT_AFTER.get_or_init(|| std::env::var("MAO_QUIT_AFTER").ok().and_then(|v| v.parse().ok()).map(|s| (std::time::Instant::now(), s)))
        && opened.elapsed().as_secs_f32() >= *after
    {
        event_loop.exit();
    }
}
