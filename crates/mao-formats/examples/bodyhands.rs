//! `bodyhands <game> [text | template hex]...`: the creature records (type 0xfde97) whose body mesh's name has one of the
//! texts in it, or whose number is one of the templates: the body mesh by name and which of the hands' attachment points
//! it has (`Attractor02_righthand`, `Attractor03_lefthand`: where a held weapon's mesh hangs). With no more words, a count
//! of all the bodies by the hands they have.
use mao_formats::resource::{Id, ResourceDatabase};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let db = ResourceDatabase::open_game(std::path::Path::new(&args[0])).unwrap();
    let index = mao_formats::instances::Instances::parse(&db.get(Id { kind: 0xf424a, instance: 1 }).unwrap().unwrap()).unwrap();
    let names: std::collections::HashMap<u32, String> = index.iter().filter(|(k, ..)| *k == 0xf6952).map(|(_, n, i)| (i, n.to_lowercase())).collect();
    let wanted: Vec<String> = args[1..].iter().map(|a| a.to_lowercase()).collect();
    let numbers: Vec<u32> = wanted.iter().filter_map(|w| u32::from_str_radix(w, 16).ok()).collect();
    let mut hands: std::collections::HashMap<u32, (bool, bool)> = Default::default();
    let mut count: std::collections::BTreeMap<(bool, bool), usize> = Default::default();
    let mut shown: std::collections::BTreeMap<String, Vec<u32>> = Default::default();
    for id in db.ids().unwrap().filter_map(Result::ok).filter(|i| i.kind == mao_formats::npc::TEMPLATE) {
        let Some(record) = db.get(id).ok().flatten().and_then(|d| mao_formats::npc::Template::parse(&d)) else { continue };
        let Some(mesh) = record.mesh else { continue };
        let has = *hands.entry(mesh).or_insert_with(|| {
            let Some(body) = db.get(Id { kind: 0xf6952, instance: mesh }).ok().flatten().and_then(|d| mao_formats::catmesh::parse(&d).ok()) else { return (false, false) };
            let has = |w: &str| body.groups.iter().flat_map(|g| &g.attractors).any(|a| a.name.trim().eq_ignore_ascii_case(w));
            (has("Attractor02_righthand"), has("Attractor03_lefthand"))
        });
        *count.entry(has).or_default() += 1;
        let name = names.get(&mesh).cloned().unwrap_or_default();
        if numbers.contains(&id.instance) || wanted.iter().any(|w| name.contains(w.as_str())) {
            shown.entry(format!("{name} ({mesh}) right {} left {}", has.0, has.1)).or_default().push(id.instance);
        }
    }
    for (body, templates) in shown {
        println!("{body}: {} templates {:x?}", templates.len(), &templates[..templates.len().min(12)]);
    }
    println!("creature records by (right hand, left hand): {count:?}");
}
