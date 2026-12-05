//! `texheads <game> [kind hex]`: every texture record of a kind (default 0xf6954, the meshes' and characters'): the three
//! words of its head, the picture's format (PNG colour type and bit depth, or JPEG) and its alpha (the least and how many
//! pixels are under 255), a line each; then the head's third word counted against whether the picture has alpha.
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let db = mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&args[0])).expect("the database");
    let kind = args.get(1).map_or(0xf6954, |k| u32::from_str_radix(k.trim_start_matches("0x"), 16).unwrap());
    let mut tally: std::collections::BTreeMap<(u32, &str), usize> = std::collections::BTreeMap::new();
    for id in db.ids().expect("ids").flatten().filter(|id| id.kind == kind) {
        let Some(data) = db.get(id).ok().flatten() else { continue };
        if data.len() < 16 {
            continue;
        }
        let word = |at: usize| u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]);
        let pic = &data[12..];
        let format = if pic.starts_with(&[0x89, b'P', b'N', b'G']) && pic.len() > 26 { format!("png type {} depth {}", pic[25], pic[24]) } else if pic.starts_with(&[0xff, 0xd8]) { "jpeg".to_string() } else { "other".to_string() };
        let (least, under) = match image::load_from_memory(pic) {
            Ok(img) => {
                let rgba = img.to_rgba8();
                let a: Vec<u8> = rgba.pixels().map(|p| p.0[3]).collect();
                (a.iter().copied().min().unwrap_or(255), a.iter().filter(|v| **v < 255).count())
            }
            Err(_) => (255, 0),
        };
        let alpha = if under == 0 { "none" } else if least < 8 { "near 0" } else { "partial" };
        *tally.entry((word(8), alpha)).or_default() += 1;
        println!("{:x} {:08x} {:08x} {:08x} {format} least {least} under {under}", id.instance, word(0), word(4), word(8));
    }
    for ((w, alpha), n) in tally {
        eprintln!("third word {w:08x}, alpha {alpha}: {n}");
    }
}
