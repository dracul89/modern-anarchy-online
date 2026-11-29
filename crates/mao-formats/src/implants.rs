//! The implants of the game's database, as a catalog: for each of the thirteen places an implant goes, the nano
//! clusters that fit its Shining, Bright and Faded slot, and for every filling of the three the item templates that
//! are that implant.
//!
//! The database has every implant as items of its own: an implant with a given filling is four templates, at quality
//! 1 and 200 and, as a refined one, at 201 and 300 (the items between are worked out from each pair, as for any item).
//! Its place is stat 298 (the slot's bit: 2 the eye, 4 the head ... 8192 the feet), and its description names the
//! clusters, a line each: `Faded NanoCluster: Pistol`, `Bright NanoCluster: Empty`. So nothing of the implants' rules
//! is written here: what a cluster adds and what the implant asks of its wearer are read off those items
//! (`item::wear_spells`, `item::actions`).
//!
//! Every filling of every place is there: 11,007 implants, 44,028 templates.

use std::collections::BTreeMap;

/// The implant's place on the body: stat 298 of the item, the bit of its slot.
pub const PLACE: u32 = 298;
/// The quality level of a template.
pub const QUALITY: u32 = 54;

/// The qualities an implant's four templates have.
pub const QUALITIES: [u32; 4] = [1, 200, 201, 300];

/// A cluster's kind, in the order of the catalog's lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Shining,
    Bright,
    Faded,
}

pub const KINDS: [Kind; 3] = [Kind::Shining, Kind::Bright, Kind::Faded];

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Shining => "Shining",
            Kind::Bright => "Bright",
            Kind::Faded => "Faded",
        }
    }
}

/// The clusters a description names: Shining, Bright, Faded; none for an empty slot. None when the text is not an
/// implant's (it has to name all three). One cluster of the game's has no name in these texts (the Jobe cluster for
/// the nano delta: the line ends after the colon): it is the empty string here, and [`Catalog::build`] names it.
pub fn clusters(description: &str) -> Option<[Option<&str>; 3]> {
    let mut found: [Option<Option<&str>>; 3] = [None; 3];
    for line in description.split(['\r', '\n']) {
        for (at, kind) in KINDS.iter().enumerate() {
            if let Some(name) = line.trim().strip_prefix(kind.name()).and_then(|rest| rest.trim_start().strip_prefix("NanoCluster:")) {
                let name = name.trim();
                found[at] = Some((name != "Empty").then_some(name));
            }
        }
    }
    Some([found[0]?, found[1]?, found[2]?])
}

/// A place's name from an implant's name: what stands before " Implant" ("Right-Arm Implant: ...").
pub fn place_name(item_name: &str) -> Option<&str> {
    item_name.split_once(" Implant").map(|(place, _)| place.trim()).filter(|p| !p.is_empty())
}

/// One place: its bit, its name, the clusters of each kind by name (sorted), and the templates of each filling.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Place {
    pub bit: u32,
    pub name: String,
    /// The clusters that fit, by [`Kind`]: Shining, Bright, Faded.
    pub clusters: [Vec<String>; 3],
    /// A filling (each kind's cluster as its place in the list plus one; 0 for empty) and its templates at
    /// [`QUALITIES`] (0 where the database has none).
    fillings: BTreeMap<[u16; 3], [u32; 4]>,
}

impl Place {
    /// The templates of a filling (each kind's cluster by its place in the list, or none), at [`QUALITIES`]; none
    /// when the database has no such implant, or not all four of its templates.
    pub fn templates(&self, filling: [Option<usize>; 3]) -> Option<[u32; 4]> {
        let key = filling.map(|c| c.map_or(0, |c| c as u16 + 1));
        self.fillings.get(&key).copied().filter(|t| t.iter().all(|id| *id != 0))
    }

    /// The fillings the database has whole.
    pub fn count(&self) -> usize {
        self.fillings.values().filter(|t| t.iter().all(|id| *id != 0)).count()
    }
}

/// The pair of templates an implant of a quality is worked out from, and the quality held to what they span:
/// the first two up to 200, the refined two from 201.
pub fn pair(templates: [u32; 4], quality: u32) -> (u32, u32, u32) {
    let quality = quality.clamp(QUALITIES[0], QUALITIES[3]);
    if quality <= QUALITIES[1] { (templates[0], templates[1], quality) } else { (templates[2], templates[3], quality) }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Catalog {
    /// The places, by their bit.
    pub places: Vec<Place>,
}

impl Catalog {
    /// The catalog of the implants among some items: each as its template's id, its name, its description, its
    /// place (stat 298) and its quality (stat 54). Items that are no implant are passed over.
    pub fn build<'a>(items: impl Iterator<Item = (u32, &'a str, &'a str, u32, u32)>) -> Catalog {
        // (place bit -> its name and the implants seen: the clusters' names and the template by quality)
        let mut seen: BTreeMap<u32, (String, Vec<([Option<String>; 3], u32, u32)>)> = BTreeMap::new();
        // (the cluster the descriptions do not name, by place and kind: what the implant with it alone is called)
        let mut unnamed: BTreeMap<(u32, usize), String> = BTreeMap::new();
        for (id, name, description, place, quality) in items {
            let (Some(place_name), Some(filled)) = (place_name(name), clusters(description)) else { continue };
            if place == 0 || !place.is_power_of_two() || !QUALITIES.contains(&quality) {
                continue;
            }
            if let (1, Some(kind)) = (filled.iter().flatten().count(), filled.iter().position(|c| *c == Some(""))) {
                let called = name.split_once(": ").map_or("", |(_, rest)| rest.split(',').next().unwrap_or("").trim());
                unnamed.entry((place, kind)).or_insert_with(|| if called.is_empty() { "Unnamed".to_string() } else { called.to_string() });
            }
            let entry = seen.entry(place).or_insert_with(|| (place_name.to_string(), Vec::new()));
            entry.1.push((filled.map(|c| c.map(str::to_string)), quality, id));
        }
        for (place, (_, implants)) in seen.iter_mut() {
            for (filled, ..) in implants.iter_mut() {
                for (kind, c) in filled.iter_mut().enumerate() {
                    if c.as_deref() == Some("") {
                        *c = Some(unnamed.get(&(*place, kind)).cloned().unwrap_or_else(|| "Unnamed".to_string()));
                    }
                }
            }
        }
        let mut places = Vec::new();
        for (bit, (name, implants)) in seen {
            // (a cluster counts when an implant of all four qualities has it: a few stray items of one quality
            // name clusters no real implant has)
            let mut whole: BTreeMap<&[Option<String>; 3], [u32; 4]> = BTreeMap::new();
            for (filled, quality, id) in &implants {
                let at = QUALITIES.iter().position(|q| q == quality).unwrap_or(0);
                whole.entry(filled).or_insert([0; 4])[at] = *id;
            }
            whole.retain(|_, t| t.iter().all(|id| *id != 0));
            let mut clusters: [Vec<String>; 3] = Default::default();
            for filled in whole.keys() {
                for (at, c) in filled.iter().enumerate() {
                    if let Some(c) = c {
                        if !clusters[at].contains(c) {
                            clusters[at].push(c.clone());
                        }
                    }
                }
            }
            for list in &mut clusters {
                list.sort();
            }
            let index = |at: usize, c: &Option<String>| c.as_ref().map_or(0, |c| clusters[at].iter().position(|x| x == c).map_or(0, |i| i as u16 + 1));
            let fillings = whole.iter().filter(|(f, _)| f.iter().any(Option::is_some)).map(|(f, t)| ([index(0, &f[0]), index(1, &f[1]), index(2, &f[2])], *t)).collect();
            places.push(Place { bit, name, clusters, fillings });
        }
        Catalog { places }
    }

    /// The catalog of a game's database.
    pub fn of_database(db: &crate::resource::ResourceDatabase) -> Catalog {
        let ids: Vec<crate::resource::Id> = db.ids().map(|ids| ids.filter_map(Result::ok).filter(|i| i.kind == crate::item::TEMPLATE).collect()).unwrap_or_default();
        let items: Vec<(u32, crate::item::Item)> = ids.into_iter().filter_map(|id| db.get(id).ok().flatten().and_then(|d| crate::item::Item::parse(&d)).map(|i| (id.instance, i))).filter(|(_, i)| i.description.contains("NanoCluster:")).collect();
        Catalog::build(items.iter().map(|(id, i)| (*id, i.name.as_str(), i.description.as_str(), i.stat(PLACE).unwrap_or(0), i.stat(QUALITY).unwrap_or(0))))
    }

    pub fn place(&self, bit: u32) -> Option<&Place> {
        self.places.iter().find(|p| p.bit == bit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(shining: &str, bright: &str, faded: &str) -> String {
        format!("This implant contains some augmentation(s).\r\nFaded NanoCluster: {faded}\r\nBright NanoCluster: {bright}\r\nShining NanoCluster: {shining}\r\nUse Surgery Clinic to Install!")
    }

    #[test]
    fn a_description_names_its_clusters() {
        assert_eq!(clusters(&text("Rifle", "Empty", "Pistol")), Some([Some("Rifle"), None, Some("Pistol")]));
        assert_eq!(clusters(&text("Empty", "Empty", "Empty")), Some([None, None, None]));
        // (a text that does not name all three is no implant's)
        assert_eq!(clusters("Faded NanoCluster: Pistol\r\nBright NanoCluster: Empty"), None);
        assert_eq!(clusters("A book about the Shining NanoCluster and others."), None);
        // (the cluster without a name: not an empty slot)
        assert_eq!(clusters(&text("", "Empty", "Pistol")), Some([Some(""), None, Some("Pistol")]));
        assert_eq!((place_name("Right-Arm Implant: Rifle, Shiny"), place_name("Eye Implant: Rifle, Refined Shiny"), place_name("Implant Disassembly Clinic"), place_name("A Pistol")), (Some("Right-Arm"), Some("Eye"), None, None));
    }

    #[test]
    fn a_catalog_from_items() {
        let (a, b, c, d) = (text("Rifle", "Empty", "Empty"), text("Rifle", "Empty", "Pistol"), text("Empty", "Chemistry", "Empty"), text("Aimed Shot", "Empty", "Empty"));
        let stray = text("Stray", "Empty", "Empty");
        let mut items: Vec<(u32, &str, &str, u32, u32)> = Vec::new();
        for (n, quality) in QUALITIES.iter().enumerate() {
            items.push((100 + n as u32, "Eye Implant: Rifle, Shiny", &a, 2, *quality));
            items.push((200 + n as u32, "Eye Implant: Rifle, Shiny", &b, 2, *quality));
            items.push((300 + n as u32, "Eye Implant: Chemistry, Bright", &c, 2, *quality));
            items.push((400 + n as u32, "Head Implant: Aimed Shot, Shiny", &d, 4, *quality));
        }
        // (the cluster the texts do not name is called as the implant with it alone is)
        let (alone, with) = (text("Empty", "Empty", ""), text("Aimed Shot", "Empty", ""));
        for (n, quality) in QUALITIES.iter().enumerate() {
            items.push((500 + n as u32, "Head Implant: Nano Delta, Faded Jobe", &alone, 4, *quality));
            items.push((600 + n as u32, "Head Implant: Aimed Shot, Shiny", &with, 4, *quality));
        }
        // (an item of one quality alone, an item that is no implant, one with no place)
        items.push((900, "Eye Implant: Stray", &stray, 2, 3));
        items.push((901, "Eye Implant: Stray", &stray, 2, 1));
        items.push((902, "A Pistol", "It shoots.", 0, 1));
        items.push((903, "Eye Implant: Rifle, Shiny", &a, 0, 1));
        let catalog = Catalog::build(items.into_iter());
        assert_eq!(catalog.places.iter().map(|p| (p.bit, p.name.as_str(), p.count())).collect::<Vec<_>>(), [(2, "Eye", 3), (4, "Head", 3)]);
        let head = catalog.place(4).unwrap();
        assert_eq!(head.clusters[2], ["Nano Delta".to_string()]);
        assert_eq!((head.templates([None, None, Some(0)]), head.templates([Some(0), None, Some(0)])), (Some([500, 501, 502, 503]), Some([600, 601, 602, 603])));
        let eye = catalog.place(2).unwrap();
        assert_eq!(eye.clusters, [vec!["Rifle".to_string()], vec!["Chemistry".to_string()], vec!["Pistol".to_string()]]);
        assert_eq!(eye.templates([Some(0), None, None]), Some([100, 101, 102, 103]));
        assert_eq!(eye.templates([Some(0), None, Some(0)]), Some([200, 201, 202, 203]));
        assert_eq!(eye.templates([None, Some(0), None]), Some([300, 301, 302, 303]));
        // (a filling the items do not have, and the empty one)
        assert_eq!((eye.templates([Some(0), Some(0), None]), eye.templates([None, None, None]), eye.templates([Some(5), None, None])), (None, None, None));
        assert_eq!(catalog.place(8), None);
    }

    #[test]
    fn the_pair_a_quality_is_worked_out_from() {
        let t = [10, 20, 30, 40];
        assert_eq!((pair(t, 1), pair(t, 150), pair(t, 200)), ((10, 20, 1), (10, 20, 150), (10, 20, 200)));
        assert_eq!((pair(t, 201), pair(t, 300)), ((30, 40, 201), (30, 40, 300)));
        assert_eq!((pair(t, 0), pair(t, 999)), ((10, 20, 1), (30, 40, 300)));
    }

    /// `MAO_GAME`: the game's own implants. Thirteen places, each cluster's kinds counted, the fillings whole.
    #[test]
    fn the_games_implants() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = crate::resource::ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap();
        let catalog = Catalog::of_database(&db);
        assert_eq!(catalog.places.iter().map(|p| p.bit).collect::<Vec<_>>(), (1..=13).map(|n| 1u32 << n).collect::<Vec<_>>());
        let counts: Vec<(usize, usize, usize, usize)> = catalog.places.iter().map(|p| (p.clusters[0].len(), p.clusters[1].len(), p.clusters[2].len(), p.count())).collect();
        eprintln!("{:?}", catalog.places.iter().map(|p| p.name.as_str()).zip(&counts).collect::<Vec<_>>());
        // (every filling of every place is there: (s + 1)(b + 1)(f + 1) less the empty one)
        for (p, (s, b, f, have)) in catalog.places.iter().zip(&counts) {
            let all = (s + 1) * (b + 1) * (f + 1) - 1;
            assert_eq!(*have, all, "{}", p.name);
            // (each cluster alone is an implant)
            for (kind, list) in p.clusters.iter().enumerate() {
                for c in 0..list.len() {
                    let mut filling = [None; 3];
                    filling[kind] = Some(c);
                    assert!(p.templates(filling).is_some(), "{} {} alone", p.name, list[c]);
                }
            }
        }
        assert_eq!(catalog.places.iter().map(Place::count).sum::<usize>(), 11_007);
    }
}
