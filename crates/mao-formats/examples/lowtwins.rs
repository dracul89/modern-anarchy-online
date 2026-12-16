//! `lowtwins <game>`: the static meshes (type 0xf6951) whose low-detail twin (type 0xf696a, the same instance) has a part
//! framed otherwise than the full mesh's first part: the twins that were drawn out of place while a twin's parts took
//! that first part's world matrix (`mao_render`'s `low_twin_draws`). Each with its name, how far its twin's parts are
//! from that frame (the most a unit point moves, and the shift), and how many statels place it in how many playfields.
use mao_formats::resource::{Id, ResourceDatabase};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let db = ResourceDatabase::open_game(std::path::Path::new(&args[0])).unwrap();
    let index = mao_formats::instances::Instances::parse(&db.get(Id { kind: 0xf424a, instance: 1 }).unwrap().unwrap()).unwrap();
    let names: std::collections::HashMap<u32, String> = index.iter().filter(|&(kind, _, _)| kind == 0xf6951).map(|(_, name, instance)| (instance, name.to_string())).collect();
    let mut placed: std::collections::HashMap<u32, (usize, std::collections::BTreeSet<u32>)> = std::collections::HashMap::new();
    for p in mao_formats::playfield::all(&db) {
        let path = std::path::Path::new(&args[0]).join(format!("cd_image/data/statels/{}.pf", p.number));
        let Some(list) = mao_formats::files::read(&path).ok().and_then(|file| mao_formats::statels::parse(&file).ok()) else { continue };
        for s in list {
            let e = placed.entry(s.mesh).or_default();
            e.0 += 1;
            e.1.insert(p.number);
        }
    }
    let build = |kind: u32, instance: u32| db.get(Id { kind, instance }).ok().flatten().and_then(|o| mao_formats::mesh::parse(&o).ok()).and_then(|m| mao_formats::model::build_placed(&m).ok()).filter(|m| !m.parts.is_empty());
    let (mut twins, mut odd, mut odd_statels) = (0usize, 0usize, 0usize);
    let mut rows = Vec::new();
    for id in db.ids().unwrap().flatten().filter(|i| i.kind == 0xf696a) {
        let (Some(low), Some(full)) = (build(0xf696a, id.instance), build(0xf6951, id.instance)) else { continue };
        twins += 1;
        let head = full.parts[0].world;
        // (how far the twin's frames are from the head's: the turn and scale by the most a unit axis moves, and the shift)
        let (mut turn, mut shift) = (0.0f32, 0.0f32);
        for p in &low.parts {
            for row in 0..3 {
                turn = turn.max((0..3).map(|c| (p.world[row * 4 + c] - head[row * 4 + c]).powi(2)).sum::<f32>().sqrt());
            }
            shift = shift.max((0..3).map(|c| (p.world[12 + c] - head[12 + c]).powi(2)).sum::<f32>().sqrt());
        }
        if turn > 0.01 || shift > 0.05 {
            odd += 1;
            let (count, fields) = placed.get(&id.instance).map(|(n, f)| (*n, f.len())).unwrap_or((0, 0));
            odd_statels += count;
            rows.push((count, format!("{} {:?}: turn {turn:.2}, shift {shift:.1}; {count} statels in {fields} playfields", id.instance, names.get(&id.instance).map(String::as_str).unwrap_or("?"))));
        }
    }
    rows.sort_by_key(|r| std::cmp::Reverse(r.0));
    for (_, row) in &rows {
        println!("{row}");
    }
    println!("{twins} meshes with a low-detail twin; {odd} whose twin is framed otherwise than the full mesh's first part, placed by {odd_statels} statels");
}
