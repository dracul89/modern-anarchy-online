//! The screenshot key's picture and its notes.
use super::*;

impl App {
    /// Saves the picture: the window as it shows, with its open windows and the web page (`screenshot.rs`); else the scene
    /// and the HUD rendered offscreen.
    pub(super) fn save_screenshot(&mut self, camera: Camera, size: (u32, u32)) {
        let Some(w) = self.state.as_mut() else { return };
        #[cfg(windows)]
        let shown = crate::screenshot::capture(&w.window);
        #[cfg(not(windows))]
        let shown = None;
        // (the interface hidden by its key: the offscreen shot is the world alone, as the window shows it)
        let hidden = w.ui.as_ref().is_some_and(|ui| ui.is_hidden());
        let (width, height, pixels) = shown.unwrap_or_else(|| {
            let (width, height) = size;
            let (aspect, radius, shot_camera) = (width as f32 / height.max(1) as f32, w.scene.radius, camera);
            let format = w.config.format;
            let pixels = w.renderer.render_to_image_with(&w.gpu, &w.scene, &camera, width, height, &mut |image| {
                let project = |p: mao_render::glam::Vec3| shot_camera.project(p, aspect, radius);
                if hidden {
                    return;
                }
                let mut settings = Settings::load();
                crate::ui::paint_headless(&w.gpu, image, format, (width, height), &mut settings, &self.hud, &project, false);
            });
            (width, height, pixels)
        });
        let name = crate::screenshot::local_stamp().unwrap_or_else(|| {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
            let (day, time) = crate::chatlog::stamp(now);
            format!("{}-{}", day.trim_end_matches(".txt"), time.replace(':', ""))
        });
        let dir = Settings::local_file("screenshots");
        let path = dir.join(format!("{name}.png"));
        let saved = std::fs::create_dir_all(&dir).is_ok() && image::save_buffer(&path, &pixels, width, height, image::ColorType::Rgba8).is_ok();
        // (the picture's notes, `shotnotes`: where it was taken and what the server said of the characters' looks)
        if saved && self.live.is_some() {
            let eye = camera.eye();
            let mut heading = vec![
                format!("screenshot {name}"),
                format!("place {:?}, the character at {:?} (x, height, z)", self.hud.location, self.hud.position),
                format!("camera eye ({:.1}, {:.1}, {:.1}) (x, z, height)", eye.x, eye.y, eye.z),
                format!("target {:?}", self.hud.target),
            ];
            // (and what the frame draws round the eye that is no part of the playfield: `drawn_notes`)
            heading.push(String::new());
            heading.push(format!("view distance {}, fog {:?} (the sky's {:?}), area fog {:?}, planes {:?}, under a liquid {}", self.settings.view_distance, w.scene.fog, sky_fog(&w.scene), w.scene.area_fog, w.scene.clip, w.scene.under_water));
            heading.extend(drawn_notes(&w.scene.backdrops, &self.sky_labels, &w.scene.shells, &w.scene.particles, &|s| w.renderer.has_sprite(s), [eye.x, eye.y, eye.z]));
            let _ = std::fs::write(dir.join(format!("{name}.txt")), crate::shotnotes::text(&heading, self.hud.target.as_deref()));
        }
        // (nothing is said: `FlowControlModule_t::SlotScreenshot`, 0x1002848e, only asks for the picture; a
        // failure goes to the log)
        if !saved {
            eprintln!("the screenshot could not be saved to {}", path.display());
        }
    }
}
