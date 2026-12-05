//! `mao-client net <game dir> zonetime <playfield>...`: a zone change timed offline, stage by stage, as the live client
//! makes it. The playfields are entered in turn on one headless card with one texture handle, so the first is the
//! login's (the pipelines made, nothing on the card yet) and each after it a zoning from the one before.
//!
//! The stages are the network thread's (`net::live`'s arrival: `load_area_with`, the table's lists, the map's ground
//! picture) and the window thread's (the scene's upload and the first frame drawn, read back so the card has finished).
//! `MAO_ZONETIME_SIZE=<w>x<h>` sets the frame's size (1920x1080).

use std::sync::Arc;
use std::time::{Duration, Instant};

use mao_formats::resource::ResourceDatabase;
use mao_render::wgpu;
use mao_render::{Camera, Gpu, Renderer};

/// One playfield's stages, in order, with their times.
pub struct Timing {
    pub playfield: u32,
    pub stages: Vec<(&'static str, Duration)>,
}

impl Timing {
    pub fn total(&self) -> Duration {
        self.stages.iter().map(|s| s.1).sum()
    }
}

pub fn run(game: &str, playfields: &[u32]) -> Result<Vec<Timing>, String> {
    let db = Arc::new(ResourceDatabase::open_game(std::path::Path::new(game)).map_err(|e| e.to_string())?);
    let gpu = Gpu::headless()?;
    eprintln!("adapter: {:?}", gpu.adapter.get_info().name);
    let mut renderer = Renderer::new(&gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
    let textures = crate::Textures::new(db.clone());
    crate::viewer::liquid_textures(&mut renderer, &gpu, &textures);
    let (width, height) = std::env::var("MAO_ZONETIME_SIZE").ok().and_then(|s| s.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))).unwrap_or((1920u32, 1080u32));
    let tile_blocks = crate::automap::TileBlocks::default();
    let mut out = Vec::new();
    for &playfield in playfields {
        let mut stages: Vec<(&'static str, Duration)> = Vec::new();
        let mut at = Instant::now();
        let mut lap = |name: &'static str, stages: &mut Vec<(&'static str, Duration)>| {
            let now = Instant::now();
            stages.push((name, now - at));
            at = now;
        };
        // The network thread: the playfield read and built, the map's ground picture made beside it (as `net::live`'s
        // zoning makes it).
        let ground_of = |t: &mao_formats::terrain::Terrain| crate::automap::ground_picture_with(t, |instance| textures.get(0xf6966, instance).map(|t| (t.width as usize, t.height as usize, t.rgba)), &tile_blocks);
        let (area, ground) = std::thread::scope(|scope| {
            let ground = scope.spawn(|| crate::load_terrain_data(&db, playfield).ok().map(|t| ground_of(&t)));
            let area = crate::net::load_area_with(game, &db, playfield, Some(&textures));
            (area, ground.join().expect("the ground picture"))
        });
        let area = area?;
        lap("load_area+map", &mut stages);
        let props = crate::static_props(&db, playfield);
        let _ = crate::static_prop_textures(&db, playfield);
        let _ = crate::static_prop_anims(&db, playfield);
        let _ = crate::approach_doors(&db, playfield);
        let _ = crate::door_stats(&db, playfield);
        let _ = crate::net::table_door_sounds(&db, playfield);
        let _ = crate::table_dynels(&db, playfield);
        let _ = crate::table_pick_meshes(&db, playfield);
        let _ = crate::mission_terminals(&db, playfield);
        let _ = area.terrain.is_none() && crate::load_rooms(&db, playfield).is_none();
        lap("table lists", &mut stages);
        let _ = crate::net::is_grid(&area.areas);
        // The window's thread: the upload, then the first frame (read back, so the card's work is in it).
        let mut scene = renderer.upload(&gpu, &area.scene, &mut |k, i| textures.get_for_upload(k, i));
        lap("upload", &mut stages);
        if textures.waiting() > 0 {
            eprintln!("zonetime {playfield}: {} textures decoded ahead were not taken by the upload", textures.waiting());
        }
        scene.fog = crate::viewer::fog_for(2000.0);
        let camera = Camera::fit(&scene);
        let image = renderer.render_to_image(&gpu, &scene, &camera, width, height);
        lap("first frame", &mut stages);
        let _ = (props.len(), ground.map(|g| g.size), image.len());
        let timing = Timing { playfield, stages };
        eprintln!(
            "zonetime {playfield}: {:.0} ms ({}) {} parts, {} instances, {} collision triangles",
            timing.total().as_secs_f64() * 1000.0,
            timing.stages.iter().map(|(n, d)| format!("{n} {:.0}", d.as_secs_f64() * 1000.0)).collect::<Vec<_>>().join(", "),
            area.scene.parts.len(),
            area.scene.instances.len(),
            area.collision.len()
        );
        out.push(timing);
    }
    Ok(out)
}
