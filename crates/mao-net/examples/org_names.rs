//! `org_names <dump.txt>...`: the players (entities with no template) a capture's dump announces, each with the
//! organization its own announcement names (the flags' bit 26) and the one the server named for it apart
//! (`OrgInfoPacket`, 2e2a4a6b), a `-` where there is none.
fn hex(text: &str) -> Vec<u8> {
    (0..text.len() / 2).map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap_or(0)).collect()
}

fn main() {
    for path in std::env::args().skip(1) {
        let text = std::fs::read_to_string(&path).expect("the dump");
        let mut players = std::collections::BTreeMap::new();
        let mut orgs = std::collections::BTreeMap::new();
        for line in text.lines() {
            let Some(data) = line.split("bytes: ").nth(1).map(|h| hex(h.trim())) else { continue };
            let identity = line.split("identity (").nth(1).and_then(|r| r.split(')').next()).and_then(|r| r.split(',').nth(1)).and_then(|i| u32::from_str_radix(i, 16).ok()).unwrap_or(0);
            if line.contains(" kind 271b3a6b ") {
                if let Some(info) = (mao_net::n3::Message { kind: 0x271b3a6b, identity: (0xc350, identity), data }).entity_info() {
                    if info.template.is_none() {
                        players.insert(identity, (info.name, info.organization.map(|o| o.1)));
                    }
                }
            } else if line.contains(" kind 2e2a4a6b ") && data.len() > 7 {
                orgs.insert(identity, String::from_utf8_lossy(&data[7..]).into_owned());
            }
        }
        let announced = players.values().filter(|p| p.1.is_some()).count();
        let apart = players.keys().filter(|id| orgs.contains_key(id)).count();
        println!("{path}: {} players, {announced} with an organization in the announcement, {apart} with one named apart", players.len());
        for (id, (name, own)) in &players {
            println!("  {id:08x}\t{name:?}\t{}\t{}", own.as_deref().unwrap_or("-"), orgs.get(id).map_or("-", String::as_str));
        }
        for (id, org) in orgs.iter().filter(|(id, _)| !players.contains_key(id)) {
            println!("  {id:08x}\t(no player announced)\t{org}");
        }
    }
}
