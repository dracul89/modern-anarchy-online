//! `npcmesh <game> <template hex>...`: each creature template's name and body mesh (type 0xf6952), then that mesh's
//! materials (name, flags, texture file, opacity) and texture list (name, texture, flag).
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let db = mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&args[0])).expect("the database");
    // (a body's file name, `solitus_male.cir`, is that body mesh itself)
    let index = db.get(mao_formats::resource::Id { kind: 0xf424a, instance: 1 }).ok().flatten().and_then(|d| mao_formats::instances::Instances::parse(&d).ok());
    for t in &args[1..] {
        if t.ends_with(".cir") {
            let Some(mesh) = index.as_ref().and_then(|i| i.find(0xf6952, t)) else { continue };
            let Some(cat) = db.get(mao_formats::resource::Id { kind: 0xf6952, instance: mesh }).ok().flatten().and_then(|d| mao_formats::catmesh::parse(&d).ok()) else { continue };
            println!("{t}: mesh {mesh:x}");
            for m in &cat.materials {
                println!("  material {:?} flags {:x} texture {:?} opacity {}", m.name, m.flags, m.texture, m.opacity);
            }
            continue;
        }
        let instance = u32::from_str_radix(t.trim_start_matches("0x"), 16).unwrap();
        let Some(record) = db.get(mao_formats::resource::Id { kind: mao_formats::npc::TEMPLATE, instance }).ok().flatten().and_then(|d| mao_formats::npc::Template::parse(&d)) else {
            println!("{t}: no template");
            continue;
        };
        println!("{t}: mesh {:?}", record.mesh.map(|m| format!("{m:x}")));
        let Some(cat) = record.mesh.and_then(|m| db.get(mao_formats::resource::Id { kind: 0xf6952, instance: m }).ok().flatten()).and_then(|d| mao_formats::catmesh::parse(&d).ok()) else { continue };
        for m in &cat.materials {
            println!("  material {:?} flags {:x} texture {:?} opacity {}", m.name, m.flags, m.texture, m.opacity);
        }
        for e in &cat.textures {
            println!("  listed {:?} texture {:x} flag {}", e.name, e.value1, e.flag);
        }
    }
}
