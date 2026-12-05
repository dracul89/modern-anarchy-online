//! `pfmeshes <game> <playfield>`: the meshes a playfield's statels place, by name, with how many and where the first is.
use mao_formats::resource::{Id, ResourceDatabase};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let db = ResourceDatabase::open_game(std::path::Path::new(&args[0])).unwrap();
    let index = mao_formats::instances::Instances::parse(&db.get(Id { kind: 0xf424a, instance: 1 }).unwrap().unwrap()).unwrap();
    let names: std::collections::HashMap<u32, String> = index.iter().filter(|(k, _, _)| *k == 0xf6951).map(|(_, n, i)| (i, n.to_string())).collect();
    let path = std::path::Path::new(&args[0]).join(format!("cd_image/data/statels/{}.pf", args[1]));
    let list = mao_formats::statels::parse(&mao_formats::files::read(&path).unwrap()).unwrap();
    let mut by: std::collections::BTreeMap<String, (usize, [f32; 3], u32)> = Default::default();
    for s in &list {
        let name = names.get(&s.mesh).cloned().unwrap_or_else(|| format!("#{}", s.mesh));
        let e = by.entry(name).or_insert((0, s.position, s.colour));
        e.0 += 1;
    }
    for (name, (n, at, colour)) in by {
        println!("{n:4} {name}  first at {at:?} colour {colour:#x}");
    }
}
