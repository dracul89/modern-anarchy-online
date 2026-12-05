//! `entity_look <dump.txt> <name>`: the entity messages (`271b3a6b`) of a capture's dump whose name has `name` in it: the
//! entity's template, scale, texture list and clothes as the client reads them, a line each (first of each identity).
fn hex(text: &str) -> Vec<u8> {
    (0..text.len() / 2).map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap_or(0)).collect()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let text = std::fs::read_to_string(&args[0]).expect("the dump");
    let mut seen = std::collections::BTreeSet::new();
    for line in text.lines().filter(|l| l.contains(" kind 271b3a6b ")) {
        let Some(data) = line.split("bytes: ").nth(1).map(hex) else { continue };
        let identity = line.split("identity (").nth(1).and_then(|r| r.split(')').next()).unwrap_or("");
        let message = mao_net::n3::Message { kind: 0x271b3a6b, identity: (0, 0), data };
        let Some(info) = message.entity_info() else { continue };
        if !info.name.contains(args[1].as_str()) || !seen.insert(identity.to_string()) {
            continue;
        }
        println!("{identity} {:?} template {:?} scale {:?} flags {:x} textures {:?} clothes {:?}", info.name, info.template, info.scale, info.flags, info.textures, info.clothes);
    }
}
