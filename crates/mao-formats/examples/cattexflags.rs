//! `cattexflags <game> [name part]`: every CAT mesh's (type 0xf6952) texture list entries whose picture has alpha under
//! 255: the mesh, the entry's name, its texture, its flag (set: alpha mode 5, light; clear: 0) and how much alpha the
//! picture has; with a name part, only the meshes or textures whose name has it. Then the counts by flag.
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let db = mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&args[0])).expect("the database");
    let part = args.get(1).map(|s| s.to_ascii_lowercase());
    let mut alpha_of: std::collections::HashMap<u32, (u8, usize, usize)> = std::collections::HashMap::new();
    let (mut set, mut clear) = (0, 0);
    let ids: Vec<_> = db.ids().expect("ids").flatten().filter(|id| id.kind == 0xf6952).collect();
    for id in ids {
        let Some(bytes) = db.get(id).ok().flatten() else { continue };
        let Ok(cat) = mao_formats::catmesh::parse(&bytes) else { continue };
        for t in &cat.textures {
            let instance = t.value1 as u32;
            let (least, under, total) = *alpha_of.entry(instance).or_insert_with(|| {
                let Some(data) = db.get(mao_formats::resource::Id { kind: 0xf6954, instance }).ok().flatten() else { return (255, 0, 0) };
                match image::load_from_memory(data.get(12..).unwrap_or_default()) {
                    Ok(img) => {
                        let rgba = img.to_rgba8();
                        let a: Vec<u8> = rgba.pixels().map(|p| p.0[3]).collect();
                        (a.iter().copied().min().unwrap_or(255), a.iter().filter(|v| **v < 255).count(), a.len())
                    }
                    Err(_) => (255, 0, 0),
                }
            });
            if under == 0 {
                continue;
            }
            let material = cat.materials.iter().find(|m| m.name.eq_ignore_ascii_case(&t.name));
            let file = material.map(|m| format!("{} opacity {} flags {:x}", m.texture, m.opacity, m.flags)).unwrap_or_default();
            if part.as_ref().is_some_and(|p| ![&cat.name, &t.name, &file].iter().any(|s| s.to_ascii_lowercase().contains(p))) {
                continue;
            }
            let colour = db.get(mao_formats::resource::Id { kind: 0xf6954, instance }).ok().flatten().and_then(|d| d.get(12 + 24..12 + 26).map(|b| format!("png depth {} type {}", b[0], b[1]))).unwrap_or_default();
            if t.flag != 0 { set += 1 } else { clear += 1 }
            println!("{:x} {:?} {:?} {file:?} texture {:x} flag {} {colour} alpha least {least}, {under} of {total} under 255", id.instance, cat.name, t.name, instance, t.flag);
        }
    }
    eprintln!("with alpha: flag set {set}, clear {clear}");
}
