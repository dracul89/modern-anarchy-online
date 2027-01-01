//! `npc_weapons <dump.txt>...`: the creatures and NPCs (entities with a template) of captures' dumps that the server told
//! to hold a weapon (`WeaponItemFullUpdate`, 3b1d2268): a line each with the body's template, breed and sex, the worn
//! meshes its full update lists (as drawn: place, mesh, texture) and the weapons by place and template. Then, marked
//! `natural`, each kind of creature announced with natural weapons: the weapons' templates and codes.
fn hex(text: &str) -> Vec<u8> {
    (0..text.len() / 2).map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap_or(0)).collect()
}

fn main() {
    for path in std::env::args().skip(1) {
        let text = std::fs::read_to_string(&path).expect("the dump");
        let mut infos = std::collections::BTreeMap::new();
        let mut weapons: std::collections::BTreeMap<u32, std::collections::BTreeSet<(u8, u32)>> = Default::default();
        for line in text.lines() {
            let Some(data) = line.split("bytes: ").nth(1).map(|h| hex(h.trim())) else { continue };
            if line.contains(" kind 271b3a6b ") {
                let identity = line.split("identity (").nth(1).and_then(|r| r.split(')').next()).and_then(|r| r.split(',').nth(1)).and_then(|i| u32::from_str_radix(i, 16).ok()).unwrap_or(0);
                if let Some(info) = (mao_net::n3::Message { kind: 0x271b3a6b, identity: (0xc350, identity), data }).entity_info() {
                    infos.insert(identity, info);
                }
            } else if line.contains(" kind 3b1d2268 ") && data.len() > 27 {
                let owner = u32::from_be_bytes(data[9..13].try_into().unwrap());
                let template = data.windows(8).find(|w| w[..4] == [0, 0, 2, 0xbe]).map(|w| u32::from_be_bytes(w[4..].try_into().unwrap()));
                if let Some(template) = template {
                    weapons.entry(owner).or_default().insert((data[26], template));
                }
            }
        }
        for (owner, held) in weapons {
            let Some(info) = infos.get(&owner).filter(|i| i.template.is_some()) else { continue };
            println!("{:?}\ttemplate {:x}\tbody {} {}\tmeshes {:x?}\tweapons {:x?}", info.name, info.template.unwrap_or(0), info.breed, info.sex, info.meshes, held);
        }
        let mut told = std::collections::BTreeSet::new();
        for info in infos.values().filter(|i| i.template.is_some() && !i.natural_weapons.is_empty()) {
            if told.insert((info.name.clone(), info.template)) {
                println!("natural\t{:?}\ttemplate {:x}\tmeshes {:x?}\tweapons {:x?}", info.name, info.template.unwrap_or(0), info.meshes, info.natural_weapons);
            }
        }
    }
}
