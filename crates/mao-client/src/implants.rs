//! The implant designer and its twinking guide: this client's own tool (`/implants`), which the original has not.
//!
//! **The designer.** For each of the thirteen places an implant goes, a Shining, a Bright and a Faded nano cluster
//! are picked from those that fit there, and a quality from 1 to 300. Everything it then says is read off the
//! game's own items (`mao_formats::implants`: the database has every implant as an item): what the implant adds,
//! what it asks of its wearer (Treatment and one ability; a refined one a title level too), the totals of the
//! whole set, and each requirement held against the character's stats as they are now.
//!
//! **The twinking guide** ([`ladder`]). Implants are put in by a ladder: an implant that adds Treatment or an
//! ability lets the next one be of a higher quality, which in its turn lets the first be replaced by a better one.
//! The guide works that out for the set designed: starting from the character without its implants (and with what
//! the player says buffs add), round after round every place is given the best quality of its implant that the
//! others then allow, until nothing rises any more. An ability raised also raises the skills it trickles down to
//! (`derived::trickle`), Treatment among them, and that is counted. Where a place stops short of the quality
//! wanted, the guide says what the next quality would need. A second list has the nano programs of the game's
//! files that raise Treatment and the abilities, the largest first: not all of them can be had by a player.
//!
//! What it does not know: whether a cluster can be bought or made by the character (the skills for putting a
//! cluster in are not in the game's files), temporary implants put in only to climb, the ability caps of breed and
//! level, and buffs it is not told of.

use std::collections::BTreeMap;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};

use mao_formats::implants::{Catalog, KINDS, QUALITIES};
use mao_formats::resource::ResourceDatabase;

use crate::theme::Palette;

/// Treatment, and the abilities in the order of the trickle-down table's columns.
pub const TREATMENT: u32 = 124;
pub const ABILITIES: [u32; 6] = [0x10, 0x11, 0x12, 0x13, 0x14, 0x15];

/// What an implant of one filling adds and asks at the four qualities its templates have; any quality's between.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scale {
    pub templates: [u32; 4],
    /// (stat, amount) at each of [`QUALITIES`].
    pub adds: [Vec<(u32, i64)>; 4],
    /// (stat, the least value that will do) at each of [`QUALITIES`].
    pub needs: [Vec<(u32, i64)>; 4],
}

/// What a wear action asks, as the least value of each stat: its comparisons "greater than" (operator 2), which
/// are all an implant's wear action has but for the "and"s between them.
pub fn least(action: &mao_formats::item::Action) -> Vec<(u32, i64)> {
    action.criteria.iter().filter(|c| c.2 == 2 && c.0 != 0).map(|c| (c.0, c.1 as i64 + 1)).collect()
}

impl Scale {
    /// Read off the four templates.
    pub fn read(db: &ResourceDatabase, templates: [u32; 4]) -> Scale {
        let mut scale = Scale { templates, ..Default::default() };
        for (at, (&id, &quality)) in templates.iter().zip(&QUALITIES).enumerate() {
            let entry = mao_net::inventory::Entry { slot: 0, flags: 0, count: 1, container: (0, 0), low_id: id, high_id: id, quality, extra: 0 };
            scale.adds[at] = crate::derived::effects(db, &entry, 220);
            scale.needs[at] = crate::derived::actions(db, &entry).iter().find(|a| a.kind == 6).map(least).unwrap_or_default();
        }
        scale
    }

    fn between(lists: &[Vec<(u32, i64)>; 4], quality: u32) -> Vec<(u32, i64)> {
        let quality = quality.clamp(QUALITIES[0], QUALITIES[3]);
        let (low, high) = if quality <= QUALITIES[1] { (0, 1) } else { (2, 3) };
        let (fraction, span) = ((quality - QUALITIES[low]) as i64, (QUALITIES[high] - QUALITIES[low]) as i64);
        lists[low].iter().enumerate().map(|(i, &(stat, a))| (stat, lists[high].get(i).filter(|h| h.0 == stat).map_or(a, |h| crate::derived::between(a, h.1, fraction, span)))).collect()
    }

    /// What the implant adds at a quality (as the game works an item out between its two templates).
    pub fn adds_at(&self, quality: u32) -> Vec<(u32, i64)> {
        Scale::between(&self.adds, quality)
    }

    /// What it asks at a quality.
    pub fn needs_at(&self, quality: u32) -> Vec<(u32, i64)> {
        Scale::between(&self.needs, quality)
    }
}

/// The stats of a character with some implants in: its stats without any (`base`), what the implants add, and for
/// a skill what the abilities they raised trickle down to it.
pub fn with_implants(base: &BTreeMap<u32, i64>, adds: &[&[(u32, i64)]]) -> BTreeMap<u32, i64> {
    let mut out = base.clone();
    for &(stat, amount) in adds.iter().flat_map(|a| a.iter()) {
        *out.entry(stat).or_insert(0) += amount;
    }
    let (before, after) = (ABILITIES.map(|a| base.get(&a).copied().unwrap_or(0)), ABILITIES.map(|a| out.get(&a).copied().unwrap_or(0)));
    if before != after {
        for (stat, weights) in crate::trickle_data::WEIGHTS {
            let more = crate::derived::trickle(weights, &after) - crate::derived::trickle(weights, &before);
            if more != 0 {
                *out.entry(*stat).or_insert(0) += more;
            }
        }
    }
    out
}

/// What of `needs` the stats do not meet: (stat, the value there is, the value asked).
pub fn missing(stats: &BTreeMap<u32, i64>, needs: &[(u32, i64)]) -> Vec<(u32, i64, i64)> {
    needs.iter().filter_map(|&(stat, need)| Some((stat, stats.get(&stat).copied().unwrap_or(0), need)).filter(|m| m.1 < m.2)).collect()
}

/// A step of the ladder: a place's implant put in at a quality (in place of the one it had).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub round: usize,
    pub place: u32,
    pub quality: u32,
    pub before: Option<u32>,
}

/// A place that stops short: the quality reached (none: not even the lowest), the next one, and what it would need.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Short {
    pub place: u32,
    pub reached: Option<u32>,
    pub next: u32,
    pub missing: Vec<(u32, i64, i64)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ladder {
    pub steps: Vec<Step>,
    pub reached: BTreeMap<u32, u32>,
    pub short: Vec<Short>,
    /// The stats with everything reached in.
    pub stats: BTreeMap<u32, i64>,
}

/// The most rounds a ladder is given (each puts in at least one better implant; a set of thirteen is done in a few).
const ROUNDS: usize = 60;

/// The ladder for a set of implants (each place's scale and the quality wanted) from `base`, the character's stats
/// with no implant in. A place's implant is judged with the others in and its own out, as it has to be taken out
/// to be replaced.
pub fn ladder(set: &BTreeMap<u32, (Scale, u32)>, base: &BTreeMap<u32, i64>) -> Ladder {
    let mut reached: BTreeMap<u32, u32> = BTreeMap::new();
    let mut steps = Vec::new();
    let stats_without = |reached: &BTreeMap<u32, u32>, but: Option<u32>| -> BTreeMap<u32, i64> {
        let adds: Vec<Vec<(u32, i64)>> = reached.iter().filter(|(p, _)| Some(**p) != but).map(|(p, q)| set[p].0.adds_at(*q)).collect();
        with_implants(base, &adds.iter().map(Vec::as_slice).collect::<Vec<_>>())
    };
    // (the best quality up to the one wanted whose needs the stats meet: the needs grow with the quality, but for
    // the step from 200 to the refined 201, which is looked at as any other)
    let best = |scale: &Scale, wanted: u32, stats: &BTreeMap<u32, i64>| -> Option<u32> { (1..=wanted.clamp(QUALITIES[0], QUALITIES[3])).rev().find(|q| missing(stats, &scale.needs_at(*q)).is_empty()) };
    for round in 1..=ROUNDS {
        let mut rose = false;
        for (place, (scale, wanted)) in set {
            let now = reached.get(place).copied();
            if now == Some(*wanted) {
                continue;
            }
            let stats = stats_without(&reached, Some(*place));
            if let Some(quality) = best(scale, *wanted, &stats).filter(|q| now.is_none_or(|n| *q > n)) {
                steps.push(Step { round, place: *place, quality, before: now });
                reached.insert(*place, quality);
                rose = true;
            }
        }
        if !rose {
            break;
        }
    }
    let short = set
        .iter()
        .filter(|(place, (_, wanted))| reached.get(place) != Some(wanted))
        .map(|(place, (scale, _))| {
            let now = reached.get(place).copied();
            let next = now.map_or(QUALITIES[0], |q| q + 1);
            Short { place: *place, reached: now, next, missing: missing(&stats_without(&reached, Some(*place)), &scale.needs_at(next)) }
        })
        .collect();
    let stats = stats_without(&reached, None);
    Ladder { steps, reached, short, stats }
}

/// One place of a design: the clusters by name (Shining, Bright, Faded; none for an empty slot) and the quality.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Choice {
    pub clusters: [Option<String>; 3],
    pub quality: u32,
}

/// A set of implants as designed: the places by their bit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Design {
    pub places: BTreeMap<u32, Choice>,
}

impl Design {
    pub fn to_text(&self) -> String {
        let clean = |c: &Option<String>| c.as_deref().unwrap_or("").replace(['\t', '\n', '\r'], " ");
        let mut out = String::from("mao-implants\t1\n");
        for (bit, c) in &self.places {
            out += &format!("place\t{bit}\t{}\t{}\t{}\t{}\n", c.quality, clean(&c.clusters[0]), clean(&c.clusters[1]), clean(&c.clusters[2]));
        }
        out
    }

    pub fn from_text(text: &str) -> Option<Design> {
        let mut lines = text.lines();
        if !lines.next()?.starts_with("mao-implants\t") {
            return None;
        }
        let mut design = Design::default();
        for line in lines {
            if let ["place", bit, quality, shining, bright, faded] = line.split('\t').collect::<Vec<_>>()[..] {
                let name = |s: &str| (!s.is_empty()).then(|| s.to_string());
                design.places.insert(bit.parse().ok()?, Choice { clusters: [name(shining), name(bright), name(faded)], quality: quality.parse::<u32>().ok()?.clamp(QUALITIES[0], QUALITIES[3]) });
            }
        }
        Some(design)
    }

    /// The implant of a place as the catalog has it: its templates, when the place has a cluster and the game has
    /// that filling.
    pub fn templates(&self, catalog: &Catalog, bit: u32) -> Option<[u32; 4]> {
        let (place, choice) = (catalog.place(bit)?, self.places.get(&bit)?);
        let mut filling = [None; 3];
        for (kind, name) in choice.clusters.iter().enumerate() {
            if let Some(name) = name {
                filling[kind] = Some(place.clusters[kind].iter().position(|c| c == name)?);
            }
        }
        place.templates(filling)
    }
}

/// What the tool reads of the game: the catalog, the database for the implants' numbers, and the nano programs
/// that raise Treatment and the abilities (by stat: the amount, the program's name and its id; the largest first).
pub struct Data {
    pub catalog: Catalog,
    db: Arc<ResourceDatabase>,
    pub raises: BTreeMap<u32, Vec<(i64, String, u32)>>,
    scales: Mutex<BTreeMap<[u32; 4], Arc<Scale>>>,
}

/// How many nano programs the guide lists for a stat.
const RAISES: usize = 12;

impl Data {
    pub fn read(db: Arc<ResourceDatabase>) -> Data {
        let catalog = Catalog::of_database(&db);
        let mut raises: BTreeMap<u32, Vec<(i64, String, u32)>> = BTreeMap::new();
        let nanos: Vec<mao_formats::resource::Id> = db.ids().map(|ids| ids.filter_map(Result::ok).filter(|i| i.kind == mao_formats::item::NANO_TEMPLATE).collect()).unwrap_or_default();
        for id in nanos {
            let Some(data) = db.get(id).ok().flatten() else { continue };
            let wanted: Vec<(u32, i32)> = mao_formats::item::nano_modifiers_at(&data, 220).into_iter().filter(|(stat, amount)| *amount > 0 && (*stat == TREATMENT || ABILITIES.contains(stat))).collect();
            if wanted.is_empty() {
                continue;
            }
            let Some(name) = mao_formats::item::Item::parse(&data).map(|i| i.name) else { continue };
            for (stat, amount) in wanted {
                raises.entry(stat).or_default().push((amount as i64, name.clone(), id.instance));
            }
        }
        for list in raises.values_mut() {
            // (the largest first; a name once, with its largest amount)
            list.sort_by(|a, b| (std::cmp::Reverse(a.0), &a.1).cmp(&(std::cmp::Reverse(b.0), &b.1)));
            let mut seen = std::collections::BTreeSet::new();
            list.retain(|(_, name, _)| seen.insert(name.clone()));
            list.truncate(RAISES);
        }
        Data { catalog, db, raises, scales: Mutex::new(BTreeMap::new()) }
    }

    /// An implant's scale, read once.
    pub fn scale(&self, templates: [u32; 4]) -> Arc<Scale> {
        let mut scales = self.scales.lock().unwrap_or_else(|e| e.into_inner());
        scales.entry(templates).or_insert_with(|| Arc::new(Scale::read(&self.db, templates))).clone()
    }
}

/// The data, read once: not asked for yet, being read, or there.
enum Reading {
    No,
    Now(Receiver<Option<Arc<Data>>>),
    Done(Option<Arc<Data>>),
}

static DATA: Mutex<Reading> = Mutex::new(Reading::No);

/// The data when it has been read (`Some(None)`: the game's files could not be); the first call starts the reading.
pub fn data() -> Option<Option<Arc<Data>>> {
    let mut state = DATA.lock().unwrap_or_else(|e| e.into_inner());
    if let Reading::Now(rx) = &*state {
        if let Ok(data) = rx.try_recv() {
            *state = Reading::Done(data);
        }
    }
    match &*state {
        Reading::Done(data) => Some(data.clone()),
        Reading::Now(_) => None,
        Reading::No => {
            let (tx, rx) = channel();
            let (shared, game) = (crate::net::item_db(), crate::theme::game_dir());
            std::thread::spawn(move || {
                let started = std::time::Instant::now();
                let db = shared.or_else(|| game.and_then(|g| ResourceDatabase::open_game(g).ok()).map(Arc::new));
                let data = db.map(|db| Arc::new(Data::read(db)));
                if let Some(d) = &data {
                    eprintln!("implant designer: {} places, {} implants, read in {:.1} s", d.catalog.places.len(), d.catalog.places.iter().map(|p| p.count()).sum::<usize>(), started.elapsed().as_secs_f32());
                }
                let _ = tx.send(data);
            });
            *state = Reading::Now(rx);
            None
        }
    }
}

/// Where a character's design is kept: `implants.txt` in its folder.
fn design_file() -> std::path::PathBuf {
    crate::charprefs::file("implants.txt")
}

/// The window.
#[derive(Default)]
pub struct ImplantWindow {
    pub open: bool,
    design: Design,
    /// The design was read from its file (for the character playing).
    loaded: Option<Option<u32>>,
    tab: usize,
    /// The quality the "all" button sets.
    all: u32,
    /// What the player says buffs add, by stat.
    buffs: BTreeMap<u32, i64>,
    /// The ladder, worked out when asked for, and what it was worked out from.
    ladder: Option<Ladder>,
    /// For a picture: the data in place of the game's, and the stats in place of the character's.
    pub preview: Option<(Arc<Data>, BTreeMap<u32, i64>)>,
}

/// For a picture: a set that climbs, made of what the game has. In every place the clusters for Treatment and the
/// abilities where they fit, at quality 200, and a character's stats to hold it against.
pub fn sample(data: &Data) -> (Design, BTreeMap<u32, i64>) {
    let wanted = ["Treatment", "Intelligence", "Agility", "Sense", "Strength", "Stamina", "Psychic"];
    let mut design = Design::default();
    for place in &data.catalog.places {
        let clusters: [Option<String>; 3] = std::array::from_fn(|kind| place.clusters[kind].iter().find(|c| wanted.contains(&c.as_str())).cloned());
        if clusters.iter().any(Option::is_some) {
            design.places.insert(place.bit, Choice { clusters, quality: 200 });
        }
    }
    let stats = ABILITIES.iter().map(|a| (*a, 320)).chain([(TREATMENT, 520), (37, 3)]).collect();
    (design, stats)
}

impl ImplantWindow {
    /// For a picture: a design, a tab, and the ladder worked out.
    pub fn set_preview(&mut self, data: Arc<Data>, stats: BTreeMap<u32, i64>, design: Design, tab: usize) {
        self.open = true;
        self.design = design;
        self.loaded = Some(None);
        self.tab = tab;
        self.preview = Some((data, stats));
    }

    fn save(&self) {
        if self.preview.is_none() {
            let file = design_file();
            if let Some(dir) = file.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(file, self.design.to_text());
        }
    }

    /// Draws the window: `stats` the character's as they are shown, `worn` what it wears (place, what the item
    /// adds), `level` its level.
    pub fn show(&mut self, ctx: &egui::Context, palette: &Palette, stats: &BTreeMap<u32, i64>, worn: &[(u32, Vec<(u32, i64)>)]) {
        if !self.open {
            return;
        }
        let (accent, text) = (crate::chrome::rgb(palette.accent), crate::chrome::rgb(palette.text));
        let (bad, good, dim) = (egui::Color32::from_rgb(230, 110, 90), egui::Color32::from_rgb(120, 210, 130), text.gamma_multiply(0.65));
        let data = match &self.preview {
            Some((data, _)) => Some(Some(data.clone())),
            None => data(),
        };
        let stats = self.preview.as_ref().map_or(stats, |(_, s)| s);
        // (the design is the character's: read when the window first shows for it)
        let character = crate::charprefs::character();
        if self.loaded != Some(character) {
            self.loaded = Some(character);
            self.design = std::fs::read_to_string(design_file()).ok().and_then(|t| Design::from_text(&t)).unwrap_or_default();
            self.ladder = None;
        }
        if self.all == 0 {
            self.all = 100;
        }
        let mut open = self.open;
        let mut changed = false;
        crate::chrome::window(ctx, palette, "Implant designer", "Implant designer", &mut open, |w| w.resizable(true).default_size(egui::vec2(760.0, 560.0)).min_size(egui::vec2(560.0, 360.0)).default_pos(crate::layout::pos("Implant designer", egui::pos2(140.0, 90.0))), |ui| {
            let data = match data {
                None => {
                    ui.label(egui::RichText::new("Reading the implants of the game's files...").color(text));
                    ui.ctx().request_repaint();
                    return;
                }
                Some(None) => {
                    ui.label(egui::RichText::new("The game's files could not be read: the designer needs them for the implants.").color(text));
                    return;
                }
                Some(Some(data)) => data,
            };
            // (the character without its implants: what the worn ones add taken off, and their trickle with it)
            let worn_implants: Vec<&[(u32, i64)]> = worn.iter().filter(|(place, _)| (0x21..=0x2d).contains(place)).map(|(_, adds)| adds.as_slice()).collect();
            let mut bare = {
                let off: Vec<Vec<(u32, i64)>> = worn_implants.iter().map(|adds| adds.iter().map(|&(s, a)| (s, -a)).collect()).collect();
                with_implants(stats, &off.iter().map(Vec::as_slice).collect::<Vec<_>>())
            };
            let buffs: Vec<(u32, i64)> = self.buffs.iter().filter(|(_, a)| **a != 0).map(|(s, a)| (*s, *a)).collect();
            bare = with_implants(&bare, &[buffs.as_slice()]);
            // (the set designed: each place's scale, and the stats with all of it in)
            let set: BTreeMap<u32, (Arc<Scale>, u32)> = data.catalog.places.iter().filter_map(|p| Some((p.bit, (data.scale(self.design.templates(&data.catalog, p.bit)?), self.design.places.get(&p.bit)?.quality)))).collect();
            let all_adds: Vec<Vec<(u32, i64)>> = set.values().map(|(scale, q)| scale.adds_at(*q)).collect();
            let designed = with_implants(&bare, &all_adds.iter().map(Vec::as_slice).collect::<Vec<_>>());
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Every quality to").color(text));
                ui.add(egui::DragValue::new(&mut self.all).range(QUALITIES[0]..=QUALITIES[3]).speed(1.0));
                if crate::chrome::button(ui, palette, "Set", true).clicked() {
                    for choice in self.design.places.values_mut() {
                        choice.quality = self.all;
                    }
                    changed = true;
                }
                if crate::chrome::button(ui, palette, "Empty the design", !self.design.places.is_empty()).clicked() {
                    self.design.places.clear();
                    changed = true;
                }
                ui.label(egui::RichText::new("Kept for this character. Above 200 an implant is a refined one.").small().color(dim));
            });
            ui.separator();
            let mut tab = self.tab;
            crate::chrome::tab_view(ui, palette, &["Design", "Totals", "Twinking guide"], &mut tab, |ui, tab| {
                let height = ui.available_height().max(160.0);
                crate::chrome::scroll(ui, palette, egui::ScrollArea::vertical().id_salt(("implants", tab)).max_height(height).auto_shrink([false, false]), |ui| match tab {
                    0 => {
                        egui::Grid::new("implant-design").num_columns(6).spacing(egui::vec2(8.0, 6.0)).striped(true).show(ui, |ui| {
                            for head in ["Place", "Shining", "Bright", "Faded", "Quality", "With the whole set in"] {
                                ui.label(egui::RichText::new(head).small().color(dim));
                            }
                            ui.end_row();
                            for place in &data.catalog.places {
                                ui.label(egui::RichText::new(&place.name).color(accent));
                                let mut choice = self.design.places.get(&place.bit).cloned().unwrap_or(Choice { clusters: Default::default(), quality: self.all });
                                let before = choice.clone();
                                for (kind, _) in KINDS.iter().enumerate() {
                                    let shown = choice.clusters[kind].clone().unwrap_or_else(|| "-".to_string());
                                    egui::ComboBox::from_id_salt(("implant", place.bit, kind)).selected_text(shown).width(150.0).show_ui(ui, |ui| {
                                        ui.selectable_value(&mut choice.clusters[kind], None, "-");
                                        for name in &place.clusters[kind] {
                                            ui.selectable_value(&mut choice.clusters[kind], Some(name.clone()), name);
                                        }
                                    });
                                }
                                ui.add(egui::DragValue::new(&mut choice.quality).range(QUALITIES[0]..=QUALITIES[3]).speed(1.0));
                                if choice != before {
                                    if choice.clusters.iter().all(Option::is_none) {
                                        self.design.places.remove(&place.bit);
                                    } else {
                                        self.design.places.insert(place.bit, choice.clone());
                                    }
                                    changed = true;
                                }
                                // (what it asks, held against the character with the rest of the set in and this place out)
                                match set.get(&place.bit) {
                                    Some((scale, quality)) => {
                                        let others: Vec<Vec<(u32, i64)>> = set.iter().filter(|(bit, _)| **bit != place.bit).map(|(_, (s, q))| s.adds_at(*q)).collect();
                                        let have = with_implants(&bare, &others.iter().map(Vec::as_slice).collect::<Vec<_>>());
                                        let needs = scale.needs_at(*quality);
                                        let lacking = missing(&have, &needs);
                                        ui.horizontal_wrapped(|ui| {
                                            for (stat, need) in &needs {
                                                let lack = lacking.iter().find(|m| m.0 == *stat);
                                                let words = match lack {
                                                    Some((_, have, _)) => format!("{} {need} (you: {have})", crate::skills::stat_name(*stat)),
                                                    None => format!("{} {need}", crate::skills::stat_name(*stat)),
                                                };
                                                ui.label(egui::RichText::new(words).small().color(if lack.is_some() { bad } else { good }));
                                            }
                                        });
                                    }
                                    None if self.design.places.contains_key(&place.bit) => {
                                        ui.label(egui::RichText::new("The game has no such implant.").small().color(bad));
                                    }
                                    None => {
                                        ui.label("");
                                    }
                                }
                                ui.end_row();
                            }
                        });
                    }
                    1 => {
                        if set.is_empty() {
                            ui.label(egui::RichText::new("Pick clusters on the Design tab: this shows what the set adds.").color(text));
                            return;
                        }
                        // (every stat the set moves, by what it adds outright and what trickles down with it)
                        let mut direct: BTreeMap<u32, i64> = BTreeMap::new();
                        for &(stat, amount) in all_adds.iter().flatten() {
                            *direct.entry(stat).or_insert(0) += amount;
                        }
                        let mut rows: Vec<(String, u32, i64, i64, i64)> = designed.iter().filter_map(|(stat, with)| { let without = bare.get(stat).copied().unwrap_or(0); (with != &without).then(|| (crate::skills::stat_name(*stat), *stat, direct.get(stat).copied().unwrap_or(0), without, *with)) }).collect();
                        rows.sort_by(|a, b| (direct.contains_key(&b.1), &a.0).cmp(&(direct.contains_key(&a.1), &b.0)));
                        ui.label(egui::RichText::new("Without your implants, then with the whole set in. The second list is what rises only because an ability does.").small().color(dim));
                        egui::Grid::new("implant-totals").num_columns(4).spacing(egui::vec2(16.0, 3.0)).striped(true).show(ui, |ui| {
                            for head in ["", "The implants add", "Without", "With the set"] {
                                ui.label(egui::RichText::new(head).small().color(dim));
                            }
                            ui.end_row();
                            for (name, stat, adds, without, with) in &rows {
                                ui.label(egui::RichText::new(name).color(if direct.contains_key(stat) { accent } else { text }));
                                ui.label(egui::RichText::new(if *adds != 0 { format!("{adds:+}") } else { String::new() }).color(text));
                                ui.label(egui::RichText::new(without.to_string()).color(dim));
                                ui.label(egui::RichText::new(format!("{with} ({:+})", with - without)).color(text));
                                ui.end_row();
                            }
                        });
                    }
                    _ => {
                        ui.label(egui::RichText::new("The order to put the set in, starting with no implant in: each round every place gets the best quality the others then allow. What buffs add while you do it:").small().color(dim));
                        ui.horizontal_wrapped(|ui| {
                            for stat in [TREATMENT].into_iter().chain(ABILITIES) {
                                let amount = self.buffs.entry(stat).or_insert(0);
                                ui.label(egui::RichText::new(crate::skills::stat_name(stat)).small().color(text));
                                if ui.add(egui::DragValue::new(amount).range(0..=2000).speed(1.0)).changed() {
                                    self.ladder = None;
                                }
                            }
                        });
                        if set.is_empty() {
                            ui.label(egui::RichText::new("Pick clusters on the Design tab first.").color(text));
                            return;
                        }
                        let plain: BTreeMap<u32, (Scale, u32)> = set.iter().map(|(bit, (scale, q))| (*bit, ((**scale).clone(), *q))).collect();
                        let worked = self.ladder.get_or_insert_with(|| ladder(&plain, &bare));
                        let place_name = |bit: u32| data.catalog.place(bit).map_or(String::new(), |p| p.name.clone());
                        ui.separator();
                        let mut round = 0;
                        for step in &worked.steps {
                            if step.round != round {
                                round = step.round;
                                ui.label(egui::RichText::new(format!("Round {round}")).color(accent));
                            }
                            let needs: Vec<String> = plain[&step.place].0.needs_at(step.quality).iter().map(|(stat, need)| format!("{} {need}", crate::skills::stat_name(*stat))).collect();
                            let words = match step.before {
                                Some(before) => format!("    {}: quality {} in place of {before}   ({})", place_name(step.place), step.quality, needs.join(", ")),
                                None => format!("    {}: quality {}   ({})", place_name(step.place), step.quality, needs.join(", ")),
                            };
                            ui.label(egui::RichText::new(words).color(text));
                        }
                        ui.separator();
                        if worked.short.is_empty() {
                            ui.label(egui::RichText::new("The whole set goes in at the qualities wanted.").color(good));
                        } else {
                            ui.label(egui::RichText::new("Stops short of the quality wanted:").color(bad));
                            for short in &worked.short {
                                let lacking: Vec<String> = short.missing.iter().map(|(stat, have, need)| format!("{} {need} (you would have {have})", crate::skills::stat_name(*stat))).collect();
                                let reached = short.reached.map_or("not in at all".to_string(), |q| format!("quality {q}"));
                                ui.label(egui::RichText::new(format!("    {}: {reached}; quality {} needs {}", place_name(short.place), short.next, lacking.join(", "))).color(text));
                            }
                        }
                        ui.separator();
                        ui.label(egui::RichText::new("Nano programs of the game's files that raise these, the largest first (not all can be had by a player):").small().color(dim));
                        for stat in [TREATMENT].into_iter().chain(ABILITIES) {
                            let Some(list) = data.raises.get(&stat).filter(|l| !l.is_empty()) else { continue };
                            egui::CollapsingHeader::new(egui::RichText::new(crate::skills::stat_name(stat)).color(accent)).id_salt(("implant-raises", stat)).default_open(stat == TREATMENT).show(ui, |ui| {
                                for (amount, name, _) in list {
                                    ui.label(egui::RichText::new(format!("{amount:+}  {name}")).small().color(text));
                                }
                            });
                        }
                    }
                });
            });
            self.tab = tab;
        });
        if changed {
            self.ladder = None;
            self.save();
        }
        self.open = open;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scale(adds: (u32, i64, i64), treatment: (i64, i64), ability: (u32, i64, i64)) -> Scale {
        // (the same lines for the refined pair, a little steeper, as the game's are)
        Scale {
            templates: [1, 2, 3, 4],
            adds: [vec![(adds.0, adds.1)], vec![(adds.0, adds.2)], vec![(adds.0, adds.2 + 1)], vec![(adds.0, adds.2 * 2)]],
            needs: [vec![(TREATMENT, treatment.0), (ability.0, ability.1)], vec![(TREATMENT, treatment.1), (ability.0, ability.2)], vec![(TREATMENT, treatment.1 + 50), (ability.0, ability.2 + 22), (37, 5)], vec![(TREATMENT, treatment.1 * 2), (ability.0, ability.2 * 2), (37, 6)]],
        }
    }

    #[test]
    fn a_wear_action_s_least_values() {
        let action = mao_formats::item::Action { kind: 6, criteria: vec![(124, 950, 2), (17, 403, 2), (0, 0, 4), (37, 4, 2), (0, 0, 4)] };
        assert_eq!(least(&action), [(124, 951), (17, 404), (37, 5)]);
    }

    #[test]
    fn a_scale_between_its_templates() {
        let s = scale((0x13, 5, 55), (11, 951), (0x11, 6, 404));
        assert_eq!((s.adds_at(1), s.adds_at(200), s.adds_at(201), s.adds_at(300)), (vec![(0x13, 5)], vec![(0x13, 55)], vec![(0x13, 56)], vec![(0x13, 110)]));
        // (between: to the nearest whole, as the game works an item out)
        assert_eq!(s.adds_at(100), [(0x13, crate::derived::between(5, 55, 99, 199))]);
        assert_eq!(s.needs_at(100), [(TREATMENT, crate::derived::between(11, 951, 99, 199)), (0x11, crate::derived::between(6, 404, 99, 199))]);
        // (a refined one asks a title level too; out of range the quality is held to it)
        assert_eq!(s.needs_at(250).len(), 3);
        assert_eq!((s.needs_at(0), s.needs_at(999)), (s.needs_at(1), s.needs_at(300)));
    }

    #[test]
    fn abilities_trickle_down_to_the_skills() {
        let base: BTreeMap<u32, i64> = [(0x10, 100), (0x11, 100), (0x12, 100), (0x13, 100), (0x14, 100), (0x15, 100), (TREATMENT, 200)].into();
        // (Treatment is fed by agility 30, intelligence 50, sense 20 of a hundred, a quarter of it: 40 intelligence more are 5)
        let with = with_implants(&base, &[&[(0x13, 40)]]);
        assert_eq!((with[&0x13], with[&TREATMENT]), (140, 205));
        // (what an implant adds to the skill itself comes on top; nothing moves without an ability's change)
        let with = with_implants(&base, &[&[(0x13, 40)], &[(TREATMENT, 30)]]);
        assert_eq!(with[&TREATMENT], 235);
        assert_eq!(with_implants(&base, &[&[(TREATMENT, 30)]]), { let mut b = base.clone(); b.insert(TREATMENT, 230); b });
        // (taken off again, as the window takes the worn implants off, the stats are the base's)
        let mut back = with_implants(&with, &[&[(0x13, -40)], &[(TREATMENT, -30)]]);
        back.retain(|stat, value| base.contains_key(stat) || *value != 0);
        assert_eq!(back, base);
        assert_eq!(missing(&base, &[(TREATMENT, 200), (0x11, 101), (0x15, 150)]), [(0x11, 100, 101), (0x15, 100, 150)]);
    }

    #[test]
    fn a_ladder_climbs_by_what_the_implants_add() {
        // (a head implant that adds intelligence, an eye implant that adds Treatment: each lets the other be better)
        let set: BTreeMap<u32, (Scale, u32)> = [(4, (scale((0x13, 5, 55), (11, 951), (0x13, 6, 404)), 200)), (2, (scale((TREATMENT, 6, 105), (11, 951), (0x11, 6, 404)), 200))].into();
        let base: BTreeMap<u32, i64> = [(0x10, 300), (0x11, 300), (0x12, 300), (0x13, 300), (0x14, 300), (0x15, 300), (TREATMENT, 500)].into();
        let l = ladder(&set, &base);
        // (alone, either goes in at the quality Treatment 500 allows; with the other in, higher, round after round)
        let alone = (1..=200).rev().find(|q| missing(&base, &set[&2].0.needs_at(*q)).is_empty()).unwrap();
        assert_eq!(l.steps[0], Step { round: 1, place: 2, quality: alone, before: None });
        assert!(l.steps.iter().any(|s| s.before.is_some()), "{:?}", l.steps);
        assert!(l.reached[&2] > alone && l.reached[&4] > alone, "{:?}", l.reached);
        // (every step's needs were met by the stats without that place's own implant, and each step is higher)
        let mut in_now: BTreeMap<u32, u32> = BTreeMap::new();
        for step in &l.steps {
            let others: Vec<Vec<(u32, i64)>> = in_now.iter().filter(|(p, _)| **p != step.place).map(|(p, q)| set[p].0.adds_at(*q)).collect();
            let stats = with_implants(&base, &others.iter().map(Vec::as_slice).collect::<Vec<_>>());
            assert!(missing(&stats, &set[&step.place].0.needs_at(step.quality)).is_empty(), "{step:?}");
            assert!(step.before.is_none_or(|b| b < step.quality) && step.before == in_now.get(&step.place).copied());
            in_now.insert(step.place, step.quality);
        }
        assert_eq!(in_now, l.reached);
        // (it stops short of 200, and says what the next quality needs)
        assert_eq!(l.short.len(), 2);
        for short in &l.short {
            assert_eq!(short.next, l.reached[&short.place] + 1);
            assert!(!short.missing.is_empty() && short.missing.iter().all(|m| m.1 < m.2));
        }
        // (with Treatment enough, the whole set goes in at once)
        let rich: BTreeMap<u32, i64> = base.iter().map(|(s, v)| (*s, v + 1000)).collect();
        let l = ladder(&set, &rich);
        assert_eq!((l.steps.len(), l.short.len(), l.reached.values().copied().collect::<Vec<_>>()), (2, 0, vec![200, 200]));
        // (with nothing, not even the lowest goes in)
        let poor: BTreeMap<u32, i64> = BTreeMap::new();
        let l = ladder(&set, &poor);
        assert!(l.steps.is_empty() && l.short.iter().all(|s| s.reached.is_none() && s.next == 1));
    }

    #[test]
    fn a_design_is_kept_as_text() {
        let mut design = Design::default();
        design.places.insert(2, Choice { clusters: [Some("Rifle".into()), None, Some("Pistol".into())], quality: 120 });
        design.places.insert(4, Choice { clusters: [None, Some("Nano Delta".into()), None], quality: 300 });
        let text = design.to_text();
        assert_eq!(Design::from_text(&text), Some(design.clone()));
        assert_eq!(Design::from_text("something else"), None);
        // (a quality out of range is held to it)
        assert_eq!(Design::from_text("mao-implants\t1\nplace\t2\t900\tRifle\t\t\n").unwrap().places[&2].quality, 300);
        let (a, b) = ("Faded NanoCluster: Pistol\r\nBright NanoCluster: Empty\r\nShining NanoCluster: Rifle", "Faded NanoCluster: Empty\r\nBright NanoCluster: Empty\r\nShining NanoCluster: Rifle");
        let mut items = Vec::new();
        for (n, quality) in QUALITIES.iter().enumerate() {
            items.push((100 + n as u32, "Eye Implant: Rifle, Shiny", a, 2, *quality));
            items.push((200 + n as u32, "Eye Implant: Rifle, Shiny", b, 2, *quality));
        }
        let catalog = Catalog::build(items.into_iter());
        assert_eq!(design.templates(&catalog, 2), Some([100, 101, 102, 103]));
        // (a place the catalog has not, a place not designed, a cluster the place has not)
        assert_eq!((design.templates(&catalog, 4), design.templates(&catalog, 8)), (None, None));
        design.places.get_mut(&2).unwrap().clusters[1] = Some("Chemistry".into());
        assert_eq!(design.templates(&catalog, 2), None);
    }

    /// `MAO_GAME`: a real implant's numbers, the scale against the game's own working out at qualities between, and
    /// the nano programs that raise Treatment.
    #[test]
    fn the_games_implants_scale_as_the_items_do() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = Arc::new(ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap());
        let data = Data::read(db.clone());
        let eye = data.catalog.place(2).unwrap();
        let shining = eye.clusters[0].iter().position(|c| c.starts_with("Rifle")).unwrap();
        let templates = eye.templates([Some(shining), None, None]).unwrap();
        let scale = data.scale(templates);
        // (quality 1 asks Treatment 11 and an ability at 6; 200 asks 951 and 404; the refined ones a title level)
        assert_eq!((scale.needs_at(1), scale.needs_at(200)), (vec![(TREATMENT, 11), (0x11, 6)], vec![(TREATMENT, 951), (0x11, 404)]));
        assert_eq!((scale.needs_at(201), scale.needs_at(300)), (vec![(TREATMENT, 1001), (0x11, 426), (37, 5)], vec![(TREATMENT, 2051), (0x11, 1095), (37, 6)]));
        assert_eq!(scale.adds_at(1).len(), 1);
        for quality in [1, 2, 57, 100, 199, 200, 201, 250, 300] {
            let (low, high, q) = mao_formats::implants::pair(templates, quality);
            let entry = mao_net::inventory::Entry { slot: 0, flags: 0, count: 1, container: (0, 0), low_id: low, high_id: high, quality: q, extra: 0 };
            assert_eq!(scale.adds_at(quality), crate::derived::effects(&db, &entry, 220), "adds at {quality}");
            let needs = crate::derived::actions(&db, &entry).iter().find(|a| a.kind == 6).map(least).unwrap();
            assert_eq!(scale.needs_at(quality), needs, "needs at {quality}");
        }
        let treatment = &data.raises[&TREATMENT];
        assert!(treatment.len() > 3 && treatment.windows(2).all(|w| w[0].0 >= w[1].0), "{treatment:?}");
        eprintln!("raises Treatment: {:?}", treatment.iter().map(|t| (t.0, t.1.as_str())).collect::<Vec<_>>());
        eprintln!("rifle shining eye: adds {:?} at 200", scale.adds_at(200));
    }
}
