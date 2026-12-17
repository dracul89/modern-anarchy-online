//! `mao-client net <game dir> crowdtime <capture dump.txt>[;<dump.txt>...] <count>...`: what a crowd costs, offline, as
//! the live client makes it: the characters the captures announced (players in their own clothes first) stood round one's
//! own, posed, skinned and sent to the card again and again, and drawn. Medians, in milliseconds.
//!
//! `MAO_CROWD_AT=<playfield>,<x>,<y>,<z>`: in that playfield at that place (an empty world without it).
//! `MAO_CROWD_RADIUS` (40): how far the crowd stands, in metres. `MAO_CROWD_IMAGE=<out.png>`: the last crowd's picture.
//! `MAO_CROWD_CREATURES=1`: creatures in place of players. `MAO_CROWD_ALL=1`: those out of the view made too, as when
//! everyone stands in front of the camera.

use super::*;
use mao_render::glam::Vec3;
use mao_render::{Camera, Gpu, Renderer, wgpu};

/// What a character of a capture looks like.
#[derive(Clone)]
struct Look {
    player: bool,
    info: mao_net::n3::EntityInfo,
    equipment: Option<Vec<(u8, u32, u32)>>,
    weapons: Vec<(u8, u32)>,
}

fn looks(dump: &str, out: &mut BTreeMap<u32, Look>) -> Result<(), String> {
    let text = String::from_utf8_lossy(&std::fs::read(dump).map_err(|e| format!("{dump}: {e}"))?).into_owned();
    let hex = |s: &str| (0..s.len() / 2).filter_map(|i| u8::from_str_radix(s.get(2 * i..2 * i + 2)?, 16).ok()).collect::<Vec<u8>>();
    let mut w = World::default();
    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().take(8).collect();
        if words.len() < 8 || words[4] != "kind" || words[6] != "identity" || words[2] == "C>S" {
            continue;
        }
        let Ok(kind) = u32::from_str_radix(words[5], 16) else { continue };
        let Some((a, b)) = words[7].trim_matches(|c| c == '(' || c == ')').split_once(',') else { continue };
        let (Ok(a), Ok(b)) = (u32::from_str_radix(a, 16), u32::from_str_radix(b, 16)) else { continue };
        w.add(&Message { kind, identity: (a, b), data: hex(line.rsplit_once("bytes: ").map_or("", |p| p.1).trim()) }.frame(1));
        if a == 0xc350 && let Some(info) = w.infos.get(&b) {
            let weapons = (0u8..16).filter_map(|s| w.weapons.get(&(b, s)).map(|&t| (s, t))).collect();
            let player = w.names.get(&b).is_some_and(|n| n.1) && info.is_humanoid();
            out.insert(b, Look { player, info: info.clone(), equipment: w.equipment.get(&b).cloned(), weapons });
        }
    }
    Ok(())
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v.get(v.len() / 2).copied().unwrap_or(f64::NAN)
}

pub(super) fn run(game: &str, dumps: &str, counts: &[usize]) -> Result<(), String> {
    let db = Arc::new(ResourceDatabase::open_game(Path::new(game)).map_err(|e| e.to_string())?);
    let _ = ITEM_DB.set(db.clone());
    let mut all = BTreeMap::new();
    for d in dumps.split(';') {
        looks(d, &mut all)?;
    }
    let creatures = std::env::var_os("MAO_CROWD_CREATURES").is_some();
    let (players, others): (Vec<Look>, Vec<Look>) = all.into_values().partition(|l| l.player);
    eprintln!("{} players and {} creatures in the captures", players.len(), others.len());
    let pool = if creatures { others.into_iter().filter(|l| l.info.template.is_some()).collect() } else { players };
    if pool.is_empty() {
        return Err("nobody in the captures".into());
    }
    let at: Vec<f32> = std::env::var("MAO_CROWD_AT").unwrap_or_default().split(',').filter_map(|n| n.trim().parse().ok()).collect();
    let everyone = std::env::var_os("MAO_CROWD_ALL").is_some();
    let radius: f32 = std::env::var("MAO_CROWD_RADIUS").ok().and_then(|v| v.parse().ok()).unwrap_or(40.0);

    let gpu = Gpu::headless()?;
    eprintln!("card: {}", gpu.adapter.get_info().name);
    let mut renderer = Renderer::new(&gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
    let textures = crate::Textures::new(db.clone());
    crate::viewer::liquid_textures(&mut renderer, &gpu, &textures);
    let (mut scene, centre, terrain) = if let [pf, x, y, z] = at[..] {
        let area = load_area_with(game, &db, pf as u32, Some(&textures))?;
        (renderer.upload(&gpu, &area.scene, &mut |k, i| textures.get_for_upload(k, i)), [x, y, z], area.terrain.clone())
    } else {
        (renderer.upload(&gpu, &Model::default(), &mut |k, i| textures.get_for_upload(k, i)), [0.0; 3], None)
    };
    scene.fog = crate::viewer::fog_for(2000.0);
    // (the game's own planes: without them an empty world is drawn a few metres deep)
    scene.clip = Some(crate::viewer::game_clip(2000.0));
    let height = |x: f32, z: f32| terrain.as_ref().map_or(centre[1], |t| t.height_at(x, z, t.height_scale));
    let (width, tall) = (2560u32, 1440u32);
    let target = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("crowd"),
        size: wgpu::Extent3d { width, height: tall, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let view = target.create_view(&wgpu::TextureViewDescriptor::default());

    println!("{:>5} | {:>7} | {:>6} {:>6} | {:>6} {:>6} {:>6} | {:>5} {:>8} {:>6}", "crowd", "build", "upload", "free", "blobs", "draw", "card", "seen", "vertices", "parts");
    for &count in counts {
        let mut w = World { own: 1, ..World::default() };
        let mut characters = Characters::new(db.clone()).ok();
        for n in 0..=count {
            let look = &pool[(n * 7919) % pool.len()];
            let id = n as u32 + 1;
            // (a sunflower's seeds: evenly over the circle; one's own in the middle)
            let (r, a) = (radius * (n as f32 / count.max(1) as f32).sqrt(), n as f32 * 2.399_963);
            let (x, z) = (centre[0] + r * a.cos(), centre[2] + r * a.sin());
            w.entities.insert(id, ([x, height(x, z), z], 0));
            w.rotations.insert(id, [0.0, (a / 2.0).sin(), 0.0, (a / 2.0).cos()]);
            w.names.insert(id, (format!("crowd {n}"), look.player));
            w.infos.insert(id, look.info.clone());
            if let Some(e) = &look.equipment {
                w.equipment.insert(id, e.clone());
            }
            for &(slot, t) in &look.weapons {
                w.weapons.insert((id, slot), t);
            }
        }
        let own = w.entities[&1].0;
        let feet = Vec3::new(own[0], own[2], own[1]);
        let cameras: Vec<Camera> = (0..8)
            .map(|k| {
                let a = k as f32 * std::f32::consts::TAU / 8.0;
                Camera::looking(feet + Vec3::new(6.0 * a.cos(), 6.0 * a.sin(), 3.0), feet + Vec3::new(0.0, 0.0, 1.5))
            })
            .collect();
        scene.player = Some(feet);
        // (as `App::blob_shadows` lays them)
        let shadows = |casters: &[crate::blobshadow::Caster], camera: &Camera| -> Vec<mao_render::BlobVertex> {
            let (light, eye) = (-mao_render::sun(), camera.eye());
            let laid = |c: &crate::blobshadow::Caster| {
                let f = c.translation;
                let ground = crate::blobshadow::Ground { point: [f[0], f[1], height(f[0], f[1])], normal: [0.0, 0.0, 1.0], height: Some(&height) };
                crate::blobshadow::blob(c, [light.x, light.y, light.z], [eye.x, eye.y, eye.z], &ground, crate::blobshadow::ALPHA_OUTDOORS)
            };
            casters.iter().flat_map(laid).map(|(position, colour)| mao_render::BlobVertex { position, colour }).collect()
        };
        let mut times: BTreeMap<&str, Vec<f64>> = BTreeMap::new();
        let (mut vertices, mut parts, mut seen) = (0, 0, 0.0);
        let ms = |d: Duration| d.as_secs_f64() * 1000.0;
        let rounds = 60;
        // (the crowd arriving, one more with every update, as many times a second as the game makes them: what the first
        // sight of a character costs the update and then the window. `MAO_CROWD_AT_ONCE`: all with the first update)
        let mut waiting: Vec<(u32, ([f32; 3], usize))> = w.entities.iter().filter(|e| *e.0 != 1).map(|(id, e)| (*id, *e)).collect();
        w.entities.retain(|id, _| *id == 1);
        let mut newcomers = super::newcomers::Newcomers::default();
        let (mut costs, mut last_came, mut late) = (Vec::new(), Instant::now(), 0);
        for tick in 0..count * 4 {
            let began = Instant::now();
            let coming = if std::env::var_os("MAO_CROWD_AT_ONCE").is_some() { waiting.len() } else { waiting.len().min(1) };
            for (id, e) in waiting.drain(..coming) {
                w.entities.insert(id, e);
                last_came = began;
            }
            let (mut model, _, ranges) = overlay_model(&w, &BTreeMap::new(), &mut characters, &|id| id != 1, true, None);
            let all = model.instances.len();
            let built = began.elapsed();
            newcomers.settle(&mut model, &ranges, &textures);
            let settled = began.elapsed() - built;
            let t = Instant::now();
            renderer.reupload_overlay(&gpu, &mut scene, &model, &mut |k, i| textures.get_for_upload(k, i));
            costs.push([ms(built), ms(settled), ms(t.elapsed())]);
            // (as a frame does after each update: the staging memory of the writes comes back with it)
            gpu.queue.submit([]);
            let _ = gpu.device.poll(wgpu::PollType::Poll);
            if model.instances.len() == all && waiting.is_empty() {
                late = last_came.elapsed().as_millis();
                costs.truncate(tick + 1);
                break;
            }
            std::thread::sleep(Duration::from_millis(33).saturating_sub(began.elapsed()));
        }
        let of = |k: usize| {
            let mut v: Vec<f64> = costs.iter().map(|a| a[k]).collect();
            v.sort_by(f64::total_cmp);
            let at = |q: f64| v[((v.len() - 1) as f64 * q) as usize];
            format!("{:.1} / {:.1} / {:.1}", at(0.5), at(0.9), at(1.0))
        };
        println!("{count} arriving over {} updates, ms (middle / tenth worst / worst): made {}, textures {}, upload {}; the last shown {late} ms after it came", costs.len(), of(0), of(1), of(2));
        for round in 0..rounds + 10 {
            // (every other one walks)
            let now = Instant::now();
            for id in (2..=count as u32 + 1).step_by(2) {
                w.last_move.insert(id, now);
            }
            // (the camera jumps an eighth of the way round each time, so each view is taken as one that stands)
            let sight = (!everyone).then(|| crate::sight::View::of(&cameras[round % cameras.len()], width as f32 / tall as f32, None, 0.0));
            let t = Instant::now();
            let (model, mut casters, _) = overlay_model(&w, &BTreeMap::new(), &mut characters, &|id| id != 1, true, sight.as_ref());
            let (own_model, own_casters, _) = overlay_model(&w, &BTreeMap::new(), &mut characters, &|id| id == 1, false, None);
            casters.extend(own_casters);
            let built = t.elapsed();
            textures.prefetch_new(&model);
            textures.prefetch_new(&own_model);
            let t = Instant::now();
            renderer.reupload_follow(&gpu, &mut scene, &own_model, &mut |k, i| textures.get_for_upload(k, i));
            renderer.reupload_overlay(&gpu, &mut scene, &model, &mut |k, i| textures.get_for_upload(k, i));
            let uploaded = t.elapsed();
            vertices = model.parts.iter().chain(&own_model.parts).map(|p| p.vertices.len()).sum::<usize>();
            parts = model.parts.len() + own_model.parts.len();
            let camera = &cameras[round % cameras.len()];
            let t = Instant::now();
            scene.blobs = shadows(&casters, camera);
            let shadowed = t.elapsed();
            let t = Instant::now();
            renderer.draw(&gpu, &scene, camera, &view, (width, tall));
            let drawn = t.elapsed();
            let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
            let t = Instant::now();
            drop((model, own_model, casters));
            let freed = t.elapsed();
            if round < 10 {
                continue;
            }
            for (name, d) in [("build", built), ("upload", uploaded), ("free", freed), ("blobs", shadowed), ("draw", drawn)] {
                times.entry(name).or_default().push(ms(d));
            }
            if let Some(g) = renderer.gpu_ms {
                times.entry("card").or_default().push(g as f64);
            }
        }
        let aspect = width as f32 / tall as f32;
        for camera in &cameras {
            let shown = w.entities.iter().filter(|(id, _)| **id != 1).filter(|(_, (p, _))| {
                camera.project(Vec3::new(p[0], p[2], p[1] + 1.0), aspect, scene.radius).is_some_and(|s| (-0.05..=1.05).contains(&s[0]) && (-0.05..=1.05).contains(&s[1]))
            });
            seen += shown.count() as f64 / count.max(1) as f64 / cameras.len() as f64;
        }
        let m = |n: &str| median(times.get(n).cloned().unwrap_or_default());
        println!(
            "{count:>5} | {:>7.2} | {:>6.2} {:>6.2} | {:>6.2} {:>6.2} {:>6.2} | {:>4.0}% {vertices:>8} {parts:>6}",
            m("build"),
            m("upload"),
            m("free"),
            m("blobs"),
            m("draw"),
            m("card"),
            seen * 100.0
        );
        if let Ok(out) = std::env::var("MAO_CROWD_IMAGE") {
            let sight = (!everyone).then(|| crate::sight::View::of(&cameras[0], 1600.0 / 900.0, None, 0.0));
            let (model, casters, _) = overlay_model(&w, &BTreeMap::new(), &mut characters, &|id| id != 1, true, sight.as_ref());
            scene.blobs = shadows(&casters, &cameras[0]);
            renderer.reupload_overlay(&gpu, &mut scene, &model, &mut |k, i| textures.get_for_upload(k, i));
            let pixels = renderer.render_to_image(&gpu, &scene, &cameras[0], 1600, 900);
            image::save_buffer(&out, &pixels, 1600, 900, image::ColorType::Rgba8).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
