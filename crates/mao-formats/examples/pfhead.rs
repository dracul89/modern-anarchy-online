//! `pfhead <game> <playfield>...`: a playfield definition's header (version, number, name, tile-map, room count) and what
//! the readers make of it: rooms or zones, and whether its tile-map reads in the new (CHGA) or old layout.
use mao_formats::resource::{Id, ResourceDatabase};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let db = ResourceDatabase::open_game(std::path::Path::new(&args[0])).unwrap();
    for pf in &args[1..] {
        let instance: u32 = pf.parse().unwrap();
        let Some(object) = db.get(Id { kind: mao_formats::rooms::KIND, instance }).unwrap() else {
            println!("{pf}: no definition");
            continue;
        };
        let word = |at: usize| object.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap())).unwrap_or(0);
        let head = mao_formats::texture::OBJECT_HEAD;
        let name = &object[head + 8..head + 40];
        let name = String::from_utf8_lossy(&name[..name.iter().position(|&b| b == 0).unwrap_or(32)]).into_owned();
        let (version, number, tilemap, extra, count) = (word(head), word(head + 4), word(head + 40), word(head + 44), word(head + 48));
        let rooms = match mao_formats::rooms::parse(&object) {
            Ok(Some(r)) => format!("{} rooms", r.rooms.len()),
            Ok(None) => "no rooms".into(),
            Err(e) => format!("rooms fail: {e:?}"),
        };
        let tm = match db.get(Id { kind: 0xf4249, instance: tilemap }) {
            Ok(Some(t)) => {
                let new = mao_formats::tilemap::parse_new(&t).map(|_| "new").unwrap_or("not new");
                let old = mao_formats::tilemap::parse_old(&t).map(|_| "old").unwrap_or("not old");
                format!("{} bytes, head {:?}, {new}/{old}", t.len(), String::from_utf8_lossy(&t[..t.len().min(4)]))
            }
            _ => "missing".into(),
        };
        let kind = mao_formats::playfield::load_anarchy(&db, instance).map(|a| (a.environment_kind(), a.environment.is_some()));
        println!("{pf}: environment kind {kind:?}; version {version} number {number} {name:?} tile-map {tilemap} ({tm}) word {extra:#x} count {count}; {rooms}; {} bytes", object.len());
    }
}
