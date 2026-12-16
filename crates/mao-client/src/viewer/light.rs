//! What the frame is drawn under: the day's light and the fogs, the settings' looks, the camera held over the
//! ground, the blob shadows and the liquid the eye is in.
use super::*;

impl App {
    /// The day's light and the area's fog on the scene.
    pub(super) fn light_the_scene(&mut self) {
        let Some(w) = self.state.as_mut() else { return };
        w.scene.fog = fog_for(self.settings.view_distance);
        w.scene.clip = Some(game_clip(self.settings.view_distance));
        // (an interior has no ground: it is seen against the dark, not the daylight sky)
        let interior = self.ground.is_none() && self.behind_set;
        w.scene.sky = if interior { mao_render::DARK_SKY } else { mao_render::DAY_SKY };
        // The day's light and the area's environment (`Environment_t`'s per-frame work, see `mao_formats::areas`): an
        // interior is lit as it is; outside, the area's ambient is kept against the sky light and its fog, when it has
        // one, is lit by the fog light (`AddFogLightIntensity`: the day's intensity, at least a half).
        // (the effect scripts' lighting and, outdoors, their haze: the atmosphere's fog colour; an interior has no
        // directional light at all, `indoor_lighting`)
        w.scene.lighting = if interior { Some(indoor_lighting(self.fxs_frame.as_ref())) } else { self.fxs_frame.as_ref().and_then(|f| f.lights.ground.map(|g| (f.lights.ambient, g.colour))) };
        let script_fog = self.fxs_frame.as_ref().and_then(|f| f.fog).filter(|_| !interior);
        if let Some((colour, _)) = script_fog {
            w.scene.sky.0 = colour;
        }
        let e = self.environment;
        // (the clouds' `1 − [2] / 2.333`, `environment::Environment::sky`, reaches only the effect scripts'
        // `CloudTranspariency`: the light and the sky are not dimmed by it)
        w.scene.daylight = if interior { 1.0 } else { self.daylight };
        // (a playfield of rooms takes no sun shadows: its light is its rooms' own)
        w.scene.interior = interior || self.interior.is_some();
        // (the playfield's lamps, given again to a scene uploaded anew)
        if w.scene.lights.len() != self.lamps.len() {
            w.scene.lights = self.lamps.clone();
        }
        w.scene.ambient = e.ambient;
        // (the atmosphere's `AddFog` is gathered with the area's into the one `VisualFog_t` fog, lit by the
        // same fog light: the original hazes every outdoor playfield whose scripts add one, the Shadowlands at
        // 0.1, Rubi-Ka at 0.025)
        self.area_fog_base = if interior { None } else { script_fog.map_or(e.fog, |(colour, weight)| crate::environment::add_fog(e.fog, colour, weight, e.fog_light).or(e.fog)) };
        w.scene.area_fog = fog_mode(self.area_fog_base, crate::prefs::get("FogMode"));
        if self.keys.char_distance != self.settings.char_distance || self.keys.auto_loot != self.settings.auto_loot {
            self.keys.char_distance = self.settings.char_distance;
            self.keys.auto_loot = self.settings.auto_loot;
            if let Some(live) = &self.live {
                let _ = live.input.send(self.keys);
            }
        }
    }

    /// The settings' looks handed to the renderer.
    pub(super) fn renderer_settings(&mut self) {
        let Some(w) = self.state.as_mut() else { return };
        w.renderer.render_scale = self.settings.render_scale;
        w.renderer.sharpness = self.settings.sharpness;
        w.renderer.antialiasing = self.settings.antialiasing;
        w.renderer.modern_water = self.settings.modern_water;
        w.renderer.modern_vapour = self.settings.modern_smoke;
        w.renderer.modern_lighting = self.settings.modern_lighting;
        w.renderer.modern_underwater = self.settings.modern_underwater;
        w.renderer.modern_bloom = self.settings.modern_bloom;
        w.renderer.modern_effect_lights = self.settings.modern_effect_lights;
        w.renderer.modern_ao = self.settings.modern_ao;
        w.renderer.modern_liquids = self.settings.modern_liquids;
        w.renderer.modern_fog = self.settings.modern_fog;
        // (the options window's other choices, each as it changes: the shadow map made anew at its size, the
        // textures uploaded from now on in blocks or plain, the wait for the monitor's refresh)
        if self.applied_shadows != self.settings.shadows {
            self.applied_shadows = self.settings.shadows;
            w.renderer.set_shadows(&w.gpu, self.settings.shadows);
        }
        w.renderer.compress_textures = self.settings.texture_compression;
    }

    /// The frame's camera, shaken. It stays above the ground (else the ground's back is culled and the sky shows through it).
    pub(super) fn frame_camera(&mut self) -> Camera {
        let Some(w) = self.state.as_ref() else { return Camera { target: mao_render::glam::Vec3::ZERO, distance: 1.0, yaw: 0.0, pitch: 0.0, half_height: None, up: None } };
        let mut camera = w.camera;
        // (a ground shake moves the eye by a random vector of its size each frame: `n3Camera_t` +0x1d4)
        // (the environment's quake shakes it too: Y up made Z up)
        camera.target += mao_render::glam::Vec3::new(self.quake_offset[0], self.quake_offset[2], self.quake_offset[1]);
        if self.shake.0 > 0.0 {
            self.shake.1 = self.shake.1.wrapping_add(1);
            let r = |salt: u32| {
                let mut x = self.shake.1.wrapping_mul(0x9e37_79b1) ^ salt.wrapping_mul(0x85eb_ca6b);
                x ^= x >> 15;
                x = x.wrapping_mul(0x2c1b_3c6d);
                x ^= x >> 12;
                (x & 0xffff) as f32 / 65535.0 * 2.0 - 1.0
            };
            camera.target += mao_render::glam::Vec3::new(r(1), r(2), r(3)) * self.shake.0;
        }
        // (not where the camera's vehicle has settled against the playfield's surfaces and tile-map ground, as the
        // original's does, `Vehicle_t::EnsureSurfaceAlignment`: only where it had none to settle against)
        let settled = self.hud.position.is_some() && self.zones.is_some();
        if let Some((terrain, offset)) = self.ground.as_ref().filter(|_| !settled) {
            for _ in 0..24 {
                let eye = camera.eye();
                if eye.z >= terrain.height_at(eye.x, eye.y, terrain.height_scale) + offset + 0.6 || camera.distance < 0.8 {
                    break;
                }
                camera.distance *= 0.88;
            }
        }
        camera
    }

    /// The characters' blob shadows (the original's only cast shadows), laid on the ground under each.
    pub(super) fn blob_shadows(&mut self, camera: &Camera) {
        let Some(w) = self.state.as_mut() else { return };
        let eye = camera.eye();
        let light = -mao_render::sun();
        let interior = self.ground.is_none();
        let height = self.ground.as_ref().map(|(t, o)| (t.clone(), *o));
        let height_at = |x: f32, y: f32| height.as_ref().map_or(0.0, |(t, o)| t.height_at(x, y, t.height_scale) + o);
        let mut blobs = Vec::new();
        // (the ground shadows while `Shadows` is on: the option panel's Effects page)
        for caster in self.casters.iter().filter(|_| crate::prefs::on("Shadows")) {
            let shifted;
            let caster = if caster.own {
                shifted = caster.shifted(self.follow_shift);
                &shifted
            } else {
                caster
            };
            let feet = caster.translation;
            let (ground, alpha) = if interior {
                (crate::blobshadow::Ground { point: feet, normal: [0.0, 0.0, 1.0], height: None }, crate::blobshadow::ALPHA_DUNGEON)
            } else {
                let h = height_at(feet[0], feet[1]);
                if (feet[2] - h).abs() > 0.2 {
                    // standing on something other than the ground: the plane at the feet, nothing laid on the heightmap
                    (crate::blobshadow::Ground { point: feet, normal: [0.0, 0.0, 1.0], height: None }, crate::blobshadow::ALPHA_OUTDOORS)
                } else {
                    let (dx, dy) = ((height_at(feet[0] + 0.5, feet[1]) - height_at(feet[0] - 0.5, feet[1])) / 1.0, (height_at(feet[0], feet[1] + 0.5) - height_at(feet[0], feet[1] - 0.5)) / 1.0);
                    let len = (dx * dx + dy * dy + 1.0).sqrt();
                    (crate::blobshadow::Ground { point: [feet[0], feet[1], h], normal: [-dx / len, -dy / len, 1.0 / len], height: Some(&height_at) }, crate::blobshadow::ALPHA_OUTDOORS)
                }
            };
            let light = if interior { [0.0, 0.0, -1.0] } else { [light.x, light.y, light.z] };
            for (p, c) in crate::blobshadow::blob(caster, light, [eye.x, eye.y, eye.z], &ground, alpha) {
                blobs.push(mao_render::BlobVertex { position: p, colour: c });
            }
        }
        w.scene.blobs = blobs;
    }

    /// The camera under a liquid (Gamecode's FUN_100b77cb each frame of the playfield's state: the liquid's surface at the
    /// eye, a tenth lower, above it): the liquid is drawn 0.2 higher (`VisualLiquid_t`'s frame) and the view is fogged in the
    /// liquid's colour (`VisualFog_t::AddFog`, gathered after the environment's fogs).
    pub(super) fn under_liquid(&mut self, camera: &Camera) {
        let Some(w) = self.state.as_mut() else { return };
        let under = under_water(camera.eye());
        w.scene.under_water = under.is_some();
        // (the client's own underwater look, where it is on, takes the place of that fog: `mao_render` drops it)
        w.scene.water_medium = water_medium(camera.eye());
        if let Some((colour, weight)) = under.and_then(under_water_fog) {
            w.scene.area_fog = fog_mode(crate::environment::add_fog(self.area_fog_base, colour, weight, self.environment.fog_light), crate::prefs::get("FogMode"));
        }
    }
}
