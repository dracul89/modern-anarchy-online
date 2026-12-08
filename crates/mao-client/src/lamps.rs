//! The client's own lighting (not the original's): the lamps a playfield's statels place, found by their meshes' file
//! names (`hitech_omnilamp_orange_on`, `lamp_bigwhiteplate_square`, `midtech_lamp_wall_cool_orange`, a fireplace, a
//! torch), each made a point light ([`mao_render::PointLight`]) at the top of its mesh, coloured and sized by its name.
//! The original lights its rooms by their baked light maps and the world by the sun alone; with
//! [`mao_render::Renderer::modern_lighting`] off nothing of this is drawn.

use mao_formats::resource::{Id, ResourceDatabase};

/// What a lamp's mesh name tells: its light's colour (light, not as shown), its reach and its strength; none for a mesh
/// that gives no light (an armour called "light", a lamp switched off, a sword).
pub fn lamp_of(name: &str) -> Option<([f32; 3], f32, f32)> {
    let n = name.to_ascii_lowercase();
    const NOT: [&str; 22] = [
        "_off", "off_", "nolight", "no_light", "armour", "armor", "weapon", "sword", "verylight", "speeder", "fightership", "shoulder", "lighttest", "staff",
        "lightflick", "_test", "cable", "pole_trash", "lightshelf", "skylight", "no_omnilights", "searchlight",
    ];
    if NOT.iter().any(|w| n.contains(w)) {
        return None;
    }
    let fire = ["fireplace", "bonefire", "bonfire", "campfire", "fire_", "_fire", "torch", "candle", "candlebra"].iter().any(|w| n.contains(w));
    let lamp = ["lamp", "lantern", "neon", "bulb", "illumination", "spotlight", "lightpole", "_light", "light_", "lights"].iter().any(|w| n.contains(w));
    if !fire && !lamp {
        return None;
    }
    let colour = if fire {
        [1.0, 0.55, 0.22]
    } else if n.contains("orange") {
        [1.0, 0.62, 0.28]
    } else if n.contains("red") {
        [1.0, 0.3, 0.22]
    } else if n.contains("warmgreen") {
        [0.7, 1.0, 0.4]
    } else if n.contains("green") {
        [0.4, 1.0, 0.55]
    } else if n.contains("cyan") || n.contains("cool") {
        [0.45, 0.85, 1.0]
    } else if n.contains("blue") || n.contains("blu") {
        [0.4, 0.6, 1.0]
    } else if n.contains("yellow") {
        [1.0, 0.85, 0.45]
    } else if n.contains("purple") || n.contains("violet") || n.contains("pink") {
        [0.85, 0.45, 1.0]
    } else {
        // (a white or unnamed lamp: a warm white)
        [1.0, 0.92, 0.8]
    };
    let reach = if n.contains("big") || n.contains("huge") || n.contains("large") {
        13.0
    } else if n.contains("small") || n.contains("desktop") || n.contains("table") || n.contains("candle") {
        5.0
    } else if fire {
        9.0
    } else {
        9.0
    };
    let strength = if fire { 1.2 } else { 1.0 };
    Some((colour, reach, strength))
}

/// Where in its own mesh a lamp shines from: the middle of its box across, four fifths of the way up (a lamp's head),
/// in the mesh's frame; none for a mesh without vertices.
fn head_of(model: &mao_formats::model::Model) -> Option<[f32; 3]> {
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for part in &model.parts {
        for v in &part.vertices {
            let p = transform(&part.world, v.position);
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
    }
    (lo[0] <= hi[0]).then(|| [(lo[0] + hi[0]) / 2.0, lo[1] + 0.8 * (hi[1] - lo[1]), (lo[2] + hi[2]) / 2.0])
}

/// A point through a matrix (the model's row-vector convention: the translation in 12..15).
fn transform(m: &mao_formats::model::Matrix, p: [f32; 3]) -> [f32; 3] {
    [
        p[0] * m[0] + p[1] * m[4] + p[2] * m[8] + m[12],
        p[0] * m[1] + p[1] * m[5] + p[2] * m[9] + m[13],
        p[0] * m[2] + p[1] * m[6] + p[2] * m[10] + m[14],
    ]
}

/// The lamps of a playfield's statels as point lights (world, Z up). Their meshes are read once each.
pub fn lights(game: &str, db: &ResourceDatabase, playfield: u32) -> Vec<mao_render::PointLight> {
    let Some(statels) = crate::placed_statels(game, db, playfield) else { return zone_lights(game, db, playfield) };
    let names: std::collections::HashMap<u32, String> = db
        .get(Id { kind: 0xf424a, instance: 1 })
        .ok()
        .flatten()
        .and_then(|o| mao_formats::instances::Instances::parse(&o).ok())
        .map(|index| index.iter().filter(|&(kind, _, _)| kind == 0xf6951).map(|(_, name, instance)| (instance, name.to_string())).collect())
        .unwrap_or_default();
    // (statel frame → world: y and z swapped, as the statels are placed, `add_statels`)
    let swap = [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0];
    let mut heads: std::collections::HashMap<u32, Option<([f32; 3], ([f32; 3], f32, f32))>> = std::collections::HashMap::new();
    let mut out = Vec::new();
    for s in &statels {
        let head = heads.entry(s.mesh).or_insert_with(|| {
            let lamp = lamp_of(names.get(&s.mesh)?)?;
            let model = crate::load_model(db, Id { kind: 0xf6951, instance: s.mesh }).ok()?;
            Some((head_of(&model)?, lamp))
        });
        let Some((head, (colour, reach, strength))) = *head else { continue };
        let place = mao_formats::model::multiply(&s.matrix(), &swap);
        let at = transform(&place, head);
        let scale = s.scale.abs().clamp(0.25, 4.0);
        out.push(mao_render::PointLight { at: mao_render::glam::Vec3::from(at), reach: reach * scale.sqrt(), colour, strength, attenuation: None });
    }
    out.extend(zone_lights(game, db, playfield));
    out
}

/// The original's own lights of a playfield of rooms (world, Z up): each zone's light objects of kind 2, which the
/// original makes `VisualMesh_t`s and lights by `SetLight` as Direct3D point lights (colour, range and the three
/// attenuation numbers), placed by the zone's room as its statels are. (Kind 4, a spot light, is not drawn; an outdoor
/// playfield's zones are not read for them.)
pub fn zone_lights(game: &str, db: &ResourceDatabase, playfield: u32) -> Vec<mao_render::PointLight> {
    // (`MAO_NO_ZONE_LIGHTS=1`: none, to compare)
    if std::env::var_os("MAO_NO_ZONE_LIGHTS").is_some() {
        return Vec::new();
    }
    let Some(rooms) = crate::load_rooms(db, playfield) else { return Vec::new() };
    let path = std::path::Path::new(game).join(format!("cd_image/data/statels/{playfield}.pf"));
    let Ok(file) = mao_formats::files::read(&path) else { return Vec::new() };
    let Ok((_, zones)) = mao_formats::statels::parse_zones(&file, crate::statel_layout(db, playfield)) else { return Vec::new() };
    // (a generated building's rooms each take their template room's zone)
    let placed: Vec<(mao_formats::rooms::Room, usize)> = match crate::generated_rooms(db, playfield) {
        Some((generated, sources)) => generated.rooms.into_iter().zip(sources).collect(),
        None => rooms.rooms.into_iter().enumerate().map(|(k, r)| (r, k)).collect(),
    };
    let mut out = Vec::new();
    for (room, zone) in &placed {
        let Some(Some(zone)) = zones.get(*zone) else { continue };
        for l in zone.light_meshes.iter().filter(|l| l.kind == 2 && l.range > 0) {
            let (p, _) = mao_formats::rooms::place_statel(room, l.position, l.rotation);
            out.push(mao_render::PointLight {
                at: mao_render::glam::Vec3::new(p[0], p[2], p[1]),
                reach: l.range as f32,
                colour: l.colour,
                strength: 1.0,
                attenuation: Some([l.numbers[0], l.numbers[1], l.numbers[2]]),
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::lamp_of;

    #[test]
    fn lamps_are_found_by_name() {
        // (the clan shop's: a white ceiling plate, orange lamps on and off, a wall lamp)
        assert_eq!(lamp_of("lamp_bigwhiteplate_square.abiff").map(|l| (l.0, l.1)), Some(([1.0, 0.92, 0.8], 13.0)));
        assert_eq!(lamp_of("hitech_omnilamp_orange_on.abiff").map(|l| l.0), Some([1.0, 0.62, 0.28]));
        assert!(lamp_of("midtech_lamp_wall_cool_orange.abiff").is_some());
        assert_eq!(lamp_of("avalon_fireplace_big.abiff").map(|l| l.0), Some([1.0, 0.55, 0.22]));
        for dark in ["wall_lamp_off_omni-lab.abiff", "acg_illumination_obj_03_blue_nolight.abiff", "solitusmale_armour_light.abiff", "weapon_lightsword_test4.abiff", "Pillar_8m_wood.abiff", "village_table1.abiff"] {
            assert_eq!(lamp_of(dark), None, "{dark}");
        }
    }
}
