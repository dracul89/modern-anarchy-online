//! `nanoicons <game> <text>` or `nanoicons <game> id <id>...`: nano programs whose name or description holds the text (or
//! the given ids), with their icon (stat 79; with `EFFECT_ICON=1` the effect icon, stat 183, which the NCU lists show),
//! duration (stat 8), flags (stat 0) and whether the icon texture is there; `NANO_STATS=1` adds all stats and the
//! description.
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let db = mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&args[0])).expect("the database");
    let show = |instance: u32, data: Option<Vec<u8>>| {
        let Some(item) = data.as_deref().and_then(mao_formats::item::Item::parse) else { println!("{instance}: no nano template"); return };
        let icon = item.stat(if std::env::var_os("EFFECT_ICON").is_some() { 183 } else { 79 });
        let has = icon.map(|i| db.get(mao_formats::resource::Id { kind: mao_formats::item::ICON_TYPE, instance: i }).ok().flatten().is_some());
        println!("{instance} {:?} icon {:?} there {:?} duration {:?} flags {:#x}", item.name, icon, has, item.stat(8), item.stat(0).unwrap_or(0));
        if std::env::var_os("NANO_STATS").is_some() { println!("  stats {:?}
  desc {:?}", item.stats, item.description); }
    };
    if args[1] == "id" {
        for a in &args[2..] {
            let instance: u32 = a.parse().unwrap();
            show(instance, db.get(mao_formats::resource::Id { kind: mao_formats::item::NANO_TEMPLATE, instance }).ok().flatten().map(|d| d.to_vec()));
        }
        return;
    }
    let text = args[1].to_lowercase();
    for id in db.ids().unwrap().filter_map(Result::ok).filter(|i| i.kind == mao_formats::item::NANO_TEMPLATE) {
        let Some(data) = db.get(id).ok().flatten() else { continue };
        let Some(item) = mao_formats::item::Item::parse(&data) else { continue };
        if item.name.to_lowercase().contains(&text) || item.description.to_lowercase().contains(&text) {
            show(id.instance, Some(data.to_vec()));
        }
    }
}
