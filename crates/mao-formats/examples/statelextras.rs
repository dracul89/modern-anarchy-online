//! `statelextras <game> <playfield> [x z radius]`: a ground playfield's statels with texture overrides (the extras of
//! mask 0: material number, texture instance of type 0xf6954), counted by mesh, with the parts of the mesh and of its
//! low-detail twin (type 0xf696a, the same instance) and the textures each part's material has.
use mao_formats::resource::{Id, ResourceDatabase};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let db = ResourceDatabase::open_game(std::path::Path::new(&args[0])).unwrap();
    let playfield: u32 = args[1].parse().unwrap();
    let near: Option<(f32, f32, f32)> = (args.len() >= 5).then(|| (args[2].parse().unwrap(), args[3].parse().unwrap(), args[4].parse().unwrap()));
    let index = mao_formats::instances::Instances::parse(&db.get(Id { kind: 0xf424a, instance: 1 }).unwrap().unwrap()).unwrap();
    let names: std::collections::HashMap<u32, String> = index.iter().filter(|&(kind, _, _)| kind == 0xf6951).map(|(_, name, instance)| (instance, name.to_string())).collect();
    let path = std::path::Path::new(&args[0]).join(format!("cd_image/data/statels/{playfield}.pf"));
    let list = mao_formats::statels::parse(&mao_formats::files::read(&path).unwrap()).unwrap();
    let mut by_mesh: std::collections::BTreeMap<u32, (usize, usize, std::collections::BTreeSet<Vec<(u32, u32)>>)> = Default::default();
    for s in &list {
        if let Some((x, z, r)) = near {
            if (s.position[0] - x).hypot(s.position[2] - z) > r {
                continue;
            }
        }
        let overrides: Vec<(u32, u32)> = s.extras.iter().filter(|e| e.0 == 0).map(|e| (e.1, e.2)).collect();
        let e = by_mesh.entry(s.mesh).or_default();
        e.0 += 1;
        if !overrides.is_empty() {
            e.1 += 1;
            e.2.insert(overrides);
        }
    }
    let build = |kind: u32, instance: u32| db.get(Id { kind, instance }).ok().flatten().and_then(|o| mao_formats::mesh::parse(&o).ok()).and_then(|m| mao_formats::model::build_placed(&m).ok());
    for (mesh, (count, overridden, sets)) in by_mesh {
        let twin = build(0xf696a, mesh);
        if overridden == 0 && near.is_none() {
            continue;
        }
        println!("{mesh} {:?}: {count} statels, {overridden} with overrides {:?}; twin {}", names.get(&mesh), sets.iter().take(3).collect::<Vec<_>>(), if twin.is_some() { "yes" } else { "no" });
        for (label, model) in [("full", build(0xf6951, mesh)), ("low", twin)] {
            for (k, part) in model.iter().flat_map(|m| m.parts.iter()).enumerate() {
                println!("    {label} part {k} {:?}: material {:?} textures {:?}", part.name, part.material.name, part.material.textures);
            }
        }
    }
}
