//! `nanoline <game> <id>...` or `nanoline <game> name <text>`: nano programs' stacking stats as their templates have
//! them (`-`: the template has not that stat): the flags (stat 0), the strain (75), the stacking order (551), the
//! five more lines (546 to 550) and the quality level (54).
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let db = mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&args[0])).expect("the database");
    let show = |id: u32| {
        let Some(item) = db.get(mao_formats::resource::Id { kind: mao_formats::item::NANO_TEMPLATE, instance: id }).ok().flatten().and_then(|d| mao_formats::item::Item::parse(&d)) else { println!("{id}: none"); return };
        let s = |k: u32| item.stat(k).map_or("-".to_string(), |v| (v as i32).to_string());
        println!("{id} {:?} flags {:#x} strain {} order {} lines [{} {} {} {} {}] quality {}", item.name, item.stat(0).unwrap_or(0), s(75), s(551), s(546), s(547), s(548), s(549), s(550), s(54));
    };
    if args.get(1).is_some_and(|a| a == "name") {
        for id in db.ids().unwrap().filter_map(Result::ok).filter(|i| i.kind == mao_formats::item::NANO_TEMPLATE) {
            if let Some(item) = db.get(id).ok().flatten().and_then(|d| mao_formats::item::Item::parse(&d)) {
                if item.name.to_lowercase().contains(&args[2].to_lowercase()) { show(id.instance); }
            }
        }
    } else {
        for a in &args[1..] { show(a.parse().unwrap()); }
    }
}
