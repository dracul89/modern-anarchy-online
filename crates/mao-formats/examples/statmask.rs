//! `statmask <game> <stat> <mask> [other stat]`: the item templates whose stat has any of the mask's bits, counted by the
//! bits they have, with some of each (and the other stat's value there).
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let db = mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&args[0])).expect("the database");
    let stat: u32 = args[1].parse().expect("a stat's number");
    let mask = i64::from_str_radix(args[2].trim_start_matches("0x"), 16).expect("a mask in hex");
    let other: Option<u32> = args.get(3).and_then(|s| s.parse().ok());
    let mut by_bits: std::collections::BTreeMap<i64, Vec<(u32, String, Option<i64>)>> = Default::default();
    let mut with_other = 0;
    for id in db.ids().unwrap().filter_map(Result::ok).filter(|i| i.kind == mao_formats::item::TEMPLATE) {
        let Some(item) = db.get(id).ok().flatten().and_then(|d| mao_formats::item::Item::parse(&d)) else { continue };
        let o = other.and_then(|o| item.stat(o)).map(|v| v as i64);
        with_other += usize::from(o.is_some());
        let Some(v) = item.stat(stat).map(|v| v as i64) else { continue };
        if v & mask != 0 {
            by_bits.entry(v & mask).or_default().push((id.instance, item.name.clone(), o));
        }
    }
    for (bits, items) in &by_bits {
        println!("{bits:#x}: {} templates; {:?}", items.len(), items.iter().take(8).collect::<Vec<_>>());
    }
    if let Some(o) = other {
        println!("templates with stat {o}: {with_other}");
    }
}
