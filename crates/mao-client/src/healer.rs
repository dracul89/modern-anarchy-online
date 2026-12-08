//! The healer window (this client's own, `/healer`): every member of the team, and of each team of the raid, as a
//! health bar, the most hurt easy to see. A click on a member makes it the target and casts the heal chosen for that
//! button at it, the same cast the nano programs window makes (with its refusals: range, sight, nano); the team heal
//! has a button of its own. Which nanos the buttons cast is the character's (`healer.ini` in its folder).
//!
//! A heal is read from the nano's own spells as the game data has them: one whose cast (event 0) adds health to its
//! target (spell 53002 on stat 27, the target 3, a positive amount) heals one; one that casts a hidden nano at the
//! team (53066, its stat 88) whose spell is such a heal heals the team.

use std::sync::Mutex;

use crate::theme::Palette;

/// The database type of nano programs.
const NANO: u32 = 0xfde85;
/// The spell that changes a stat by an amount (`Hit`).
const HIT: u32 = 53002;
/// The spell that casts another nano at the caster's team.
const TEAM_CAST: u32 = 53066;
/// Complete Healing's nano strain (stat 75): its amount is not the health it gives.
const COMPLETE_HEALING: u32 = 282;

/// What a nano program does for the healer window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heal {
    /// Heals its target: the health of its strongest hit, and how many hits (more than one: over time).
    One { amount: i64, hits: i64, complete: bool },
    /// Heals the caster's team.
    Team { amount: i64 },
}

impl Heal {
    /// The health it gives in all, to compare heals of one kind.
    pub fn strength(self) -> i64 {
        match self {
            Heal::One { complete: true, .. } => i64::MAX / 2,
            Heal::One { amount, hits, .. } => amount * hits.max(1),
            Heal::Team { amount } => amount,
        }
    }
}

/// The health one spell list adds to the target (the strongest `Hit` on stat 27 at target 3), with its hits.
fn hit(data: &[u8]) -> Option<(i64, i64)> {
    mao_formats::spell::lists(data)
        .into_iter()
        .filter(|l| l.0 == 0)
        .flat_map(|l| l.1)
        .filter(|s| s.kind == HIT && s.stat(0) == 27 && s.stat(32) == 3 && s.stat(2) > 0)
        .map(|s| (s.stat(2) as i64, s.stat(3).max(1) as i64))
        .max_by_key(|&(amount, hits)| amount * hits)
}

/// What a nano program's template says of it as a heal; `nano` gives the template of another program (a team heal's
/// hidden one).
pub fn heal_of(data: &[u8], nano: &dyn Fn(u32) -> Option<Vec<u8>>) -> Option<Heal> {
    if let Some((amount, hits)) = hit(data) {
        let strain = mao_formats::item::Item::parse(data).and_then(|t| t.stat(75)).unwrap_or(0);
        return Some(Heal::One { amount, hits, complete: strain == COMPLETE_HEALING });
    }
    mao_formats::spell::lists(data)
        .into_iter()
        .filter(|l| l.0 == 0)
        .flat_map(|l| l.1)
        .filter(|s| s.kind == TEAM_CAST && s.stat(88) > 0)
        .filter_map(|s| nano(s.stat(88) as u32).as_deref().and_then(hit))
        .map(|(amount, hits)| Heal::Team { amount: amount * hits })
        .max_by_key(|h| h.strength())
}

/// A program's heal from the database ([`heal_of`]).
pub fn heal_in(db: &mao_formats::resource::ResourceDatabase, data: &[u8]) -> Option<Heal> {
    heal_of(data, &|id| db.get(mao_formats::resource::Id { kind: NANO, instance: id }).ok().flatten())
}

/// The window's choices, kept for the character: the nano each click casts (none: the strongest the character has)
/// and how the members are ordered.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choices {
    pub left: Option<u32>,
    pub right: Option<u32>,
    pub team: Option<u32>,
    /// The most hurt first, in each team.
    pub hurt_first: bool,
}

impl Choices {
    fn from_text(text: &str) -> Choices {
        let mut c = Choices::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else { continue };
            let id = value.trim().parse::<u32>().ok().filter(|&v| v != 0);
            match key.trim() {
                "left" => c.left = id,
                "right" => c.right = id,
                "team" => c.team = id,
                "hurt_first" => c.hurt_first = value.trim() == "1",
                _ => {}
            }
        }
        c
    }

    fn to_text(&self) -> String {
        let id = |v: Option<u32>| v.unwrap_or(0);
        format!("left={}\nright={}\nteam={}\nhurt_first={}\n", id(self.left), id(self.right), id(self.team), u8::from(self.hurt_first))
    }
}

/// The choices last read or written, and whose they are.
static CHOICES: Mutex<Option<(Option<u32>, Choices)>> = Mutex::new(None);
const FILE: &str = "healer.ini";

/// The character's choices, read from its folder the first time.
pub fn choices() -> Choices {
    let character = crate::charprefs::character();
    let mut kept = CHOICES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, c)) = kept.as_ref().filter(|(of, _)| *of == character) {
        return c.clone();
    }
    let c = if crate::charprefs::detached() || character.is_none() { Choices::default() } else { std::fs::read_to_string(crate::charprefs::file(FILE)).map(|t| Choices::from_text(&t)).unwrap_or_default() };
    *kept = Some((character, c.clone()));
    c
}

/// Choices changed in the window: kept, and written to the character's folder.
fn keep(c: Choices) {
    let character = crate::charprefs::character();
    if !crate::charprefs::detached() && character.is_some() {
        let path = crate::charprefs::file(FILE);
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = std::fs::write(&path, c.to_text()) {
            eprintln!("healer: could not write {}: {e}", path.display());
        }
    }
    *CHOICES.lock().unwrap_or_else(|e| e.into_inner()) = Some((character, c));
}

/// The heal a button casts: the one chosen if the character still has it, else the strongest of the kind (for the right
/// button, Complete Healing when there is one, else the second strongest). `heals` are the character's (id, heal).
pub fn pick(heals: &[(u32, Heal)], chosen: Option<u32>, button: Button) -> Option<u32> {
    if let Some(id) = chosen.filter(|id| heals.iter().any(|h| h.0 == *id)) {
        return Some(id);
    }
    let mut ones: Vec<(u32, Heal)> = heals.iter().copied().filter(|h| matches!(h.1, Heal::One { .. })).collect();
    ones.sort_by_key(|h| std::cmp::Reverse(h.1.strength()));
    let plain: Vec<u32> = ones.iter().filter(|h| !matches!(h.1, Heal::One { complete: true, .. })).map(|h| h.0).collect();
    match button {
        Button::Left => plain.first().copied().or(ones.first().map(|h| h.0)),
        Button::Right => ones.iter().find(|h| matches!(h.1, Heal::One { complete: true, .. })).map(|h| h.0).or(plain.get(1).copied()).or(plain.first().copied()),
        Button::Team => heals.iter().filter(|h| matches!(h.1, Heal::Team { .. })).max_by_key(|h| h.1.strength()).map(|h| h.0),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Team,
}

/// One member as the window draws it.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub id: u32,
    pub name: String,
    pub health: (i64, i64),
    pub nano: (i64, i64),
    /// In the playfield (its character known to the client).
    pub here: bool,
    /// Metres from the own character, when known.
    pub distance: Option<f32>,
}

impl Shown {
    /// The health left, 0 to 1 (1 when the maximum is not known yet).
    pub fn fraction(&self) -> f32 {
        if self.health.1 <= 0 { 1.0 } else { (self.health.0.max(0) as f32 / self.health.1 as f32).clamp(0.0, 1.0) }
    }
}

/// The teams to draw, the own one first: (its label, its members). Outside a team the own character alone.
pub fn teams(team: &crate::team::Team, own_name: &str, own_bars: ((i64, i64), (i64, i64)), hurt_first: bool) -> Vec<(String, Vec<Shown>)> {
    let shown = |m: &crate::team::Mate| Shown {
        id: m.id,
        name: m.name.clone(),
        health: m.health,
        nano: m.nano,
        here: m.id == team.own || crate::team::present(m.id),
        distance: if m.id == team.own { Some(0.0) } else { distance(m.id) },
    };
    let mut out: Vec<(String, Vec<Shown>)> = Vec::new();
    if team.members.is_empty() {
        out.push((String::new(), vec![Shown { id: team.own, name: own_name.to_string(), health: own_bars.0, nano: own_bars.1, here: true, distance: Some(0.0) }]));
    } else if let Some(place) = team.raid {
        out.push((format!("Team {}", place + 1), team.members.iter().map(shown).collect()));
        for (k, list) in team.others.iter().enumerate() {
            if k != place && !list.is_empty() {
                out.push((format!("Team {}", k + 1), list.iter().map(shown).collect()));
            }
        }
    } else {
        out.push((String::new(), team.members.iter().map(shown).collect()));
    }
    if hurt_first {
        for (_, list) in &mut out {
            // (the dead last: nothing heals them)
            list.sort_by(|a, b| (a.health.0 <= 0 && a.health.1 > 0).cmp(&(b.health.0 <= 0 && b.health.1 > 0)).then(a.fraction().total_cmp(&b.fraction())));
        }
    }
    out
}

/// How far the team's members are, as the connection last told (members in the playfield only).
static DISTANCES: Mutex<Vec<(u32, f32)>> = Mutex::new(Vec::new());

pub fn set_distances(d: Vec<(u32, f32)>) {
    *DISTANCES.lock().unwrap_or_else(|e| e.into_inner()) = d;
}

fn distance(id: u32) -> Option<f32> {
    DISTANCES.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|d| d.0 == id).map(|d| d.1)
}

/// What a click in the window asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deed {
    /// Make the member the target.
    Select(u32),
    /// Make the member the target and cast the nano at it.
    Cast { target: u32, nano: u32 },
}

/// A bar's colour by the health left: green, through yellow, to red.
fn health_colour(f: f32) -> egui::Color32 {
    let (r, g) = if f > 0.5 { ((2.0 - 2.0 * f) * 220.0, 200.0) } else { (220.0, f * 2.0 * 200.0) };
    egui::Color32::from_rgb(r as u8, g as u8, 40)
}

#[derive(Default)]
pub struct HealerWindow {
    pub open: bool,
}

impl HealerWindow {
    /// Draws the window; `programs` are the character's nano programs, `selected` its target, `bars` its own health
    /// and nano. Gives back what a click asked for.
    pub fn show(&mut self, ctx: &egui::Context, palette: &Palette, programs: &[crate::nanoprograms::Program], selected: Option<u32>, own_name: &str, bars: ((i64, i64), (i64, i64))) -> Vec<Deed> {
        let mut deeds = Vec::new();
        if !self.open {
            return deeds;
        }
        let mut choices = choices();
        let before = choices.clone();
        let heals: Vec<(u32, Heal)> = programs.iter().filter_map(|p| p.heal.map(|h| (p.id, h))).collect();
        let name_of = |id: Option<u32>| id.and_then(|id| programs.iter().find(|p| p.id == id)).map_or_else(|| "none".to_string(), |p| p.name.clone());
        let range_of = |id: Option<u32>| id.and_then(|id| programs.iter().find(|p| p.id == id)).map(|p| p.columns.range as f32).filter(|r| *r > 0.0);
        let left = pick(&heals, choices.left, Button::Left);
        let right = pick(&heals, choices.right, Button::Right);
        let team_heal = pick(&heals, choices.team, Button::Team);
        let text = egui::Color32::from_rgb(palette.text[0], palette.text[1], palette.text[2]);
        let accent = egui::Color32::from_rgb(palette.accent[0], palette.accent[1], palette.accent[2]);
        let groups = crate::team::with(|t| teams(t, own_name, bars, choices.hurt_first));
        let mut open = self.open;
        crate::chrome::window(ctx, palette, "Healer", "Healer", &mut open, |w| w.resizable(true).default_size(egui::vec2(430.0, 340.0)).min_size(egui::vec2(240.0, 160.0)).default_pos(crate::layout::pos("Healer", egui::pos2(120.0, 240.0))), |ui| {
            let combo = |ui: &mut egui::Ui, salt: &str, label: &str, chosen: &mut Option<u32>, now: Option<u32>, team: bool| {
                ui.label(egui::RichText::new(label).color(text));
                egui::ComboBox::from_id_salt(salt).selected_text(name_of(now)).width(150.0).show_ui(ui, |ui| {
                    ui.selectable_value(chosen, None, "The strongest");
                    let mut kinds: Vec<&(u32, Heal)> = heals.iter().filter(|h| matches!(h.1, Heal::Team { .. }) == team).collect();
                    kinds.sort_by_key(|h| std::cmp::Reverse(h.1.strength()));
                    for (id, _) in kinds {
                        let cost = programs.iter().find(|p| p.id == *id).map_or(0, |p| p.columns.nano_cost);
                        ui.selectable_value(chosen, Some(*id), format!("{} ({cost} nano)", name_of(Some(*id))));
                    }
                });
            };
            if heals.is_empty() {
                ui.label(egui::RichText::new("This character has no healing nano programs.").color(text));
            }
            egui::Grid::new("healer-choices").num_columns(3).spacing(egui::vec2(8.0, 4.0)).show(ui, |ui| {
                combo(ui, "healer-left", "Click", &mut choices.left, left, false);
                ui.checkbox(&mut choices.hurt_first, egui::RichText::new("Most hurt first").color(text));
                ui.end_row();
                combo(ui, "healer-right", "Right click", &mut choices.right, right, false);
                ui.end_row();
                combo(ui, "healer-team", "Team heal", &mut choices.team, team_heal, true);
                if let Some(nano) = team_heal {
                    let own = crate::team::with(|t| t.own);
                    if ui.button("Heal the team").on_hover_text(format!("Casts {}", name_of(Some(nano)))).clicked() {
                        deeds.push(Deed::Cast { target: own, nano });
                    }
                }
                ui.end_row();
            });
            ui.separator();
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                for (label, members) in &groups {
                    if !label.is_empty() {
                        ui.label(egui::RichText::new(label).color(accent).strong());
                    }
                    ui.horizontal_wrapped(|ui| {
                        for m in members {
                            if let Some(d) = self.frame(ui, m, selected == Some(m.id), (left, right), &range_of, text, accent) {
                                deeds.push(d);
                            }
                        }
                    });
                }
                ui.add_space(4.0);
                ui.label(egui::RichText::new("Click heals, right click casts the second heal, middle click only targets. Grey: not here or out of range.").small().color(text.gamma_multiply(0.7)));
            });
        });
        self.open = open;
        if choices != before {
            keep(choices);
        }
        deeds
    }

    /// One member's frame: its name, its health (the bar and what it lacks) and its nano; the click's deed.
    #[allow(clippy::too_many_arguments)]
    fn frame(&self, ui: &mut egui::Ui, m: &Shown, selected: bool, (left, right): (Option<u32>, Option<u32>), range_of: &dyn Fn(Option<u32>) -> Option<f32>, text: egui::Color32, accent: egui::Color32) -> Option<Deed> {
        let size = egui::vec2(128.0, 40.0);
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
        let dead = m.health.1 > 0 && m.health.0 <= 0;
        // (out of the left heal's range, or not in the playfield: drawn dim)
        let far = !m.here || range_of(left).zip(m.distance).is_some_and(|(r, d)| d > r);
        let dim = |c: egui::Color32| if far { c.gamma_multiply(0.4) } else { c };
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 3.0, egui::Color32::from_black_alpha(170));
        let bar = egui::Rect::from_min_size(rect.min + egui::vec2(3.0, 17.0), egui::vec2(size.x - 6.0, 14.0));
        painter.rect_filled(bar, 2.0, egui::Color32::from_gray(40));
        let f = m.fraction();
        if !dead {
            painter.rect_filled(egui::Rect::from_min_size(bar.min, egui::vec2(bar.width() * f, bar.height())), 2.0, dim(health_colour(f)));
        }
        let nano = egui::Rect::from_min_size(rect.min + egui::vec2(3.0, 33.0), egui::vec2(size.x - 6.0, 4.0));
        painter.rect_filled(nano, 1.0, egui::Color32::from_gray(40));
        if m.nano.1 > 0 {
            let nf = (m.nano.0.max(0) as f32 / m.nano.1 as f32).clamp(0.0, 1.0);
            painter.rect_filled(egui::Rect::from_min_size(nano.min, egui::vec2(nano.width() * nf, nano.height())), 1.0, dim(egui::Color32::from_rgb(70, 120, 230)));
        }
        let font = egui::FontId::proportional(12.0);
        let name: String = m.name.chars().take(16).collect();
        painter.text(rect.min + egui::vec2(4.0, 2.0), egui::Align2::LEFT_TOP, name, font.clone(), dim(text));
        let lacks = if dead {
            "dead".to_string()
        } else if m.health.1 <= 0 {
            "?".to_string()
        } else if m.health.0 >= m.health.1 {
            String::new()
        } else {
            format!("-{}", m.health.1 - m.health.0)
        };
        painter.text(bar.center(), egui::Align2::CENTER_CENTER, lacks, font, egui::Color32::WHITE);
        if selected || response.hovered() {
            painter.rect_stroke(rect, 3.0, egui::Stroke::new(if selected { 2.0 } else { 1.0 }, accent), egui::StrokeKind::Inside);
        }
        let tip = match m.distance {
            Some(d) if m.here => format!("{}: {} / {} health, {} / {} nano, {d:.0} m", m.name, m.health.0, m.health.1, m.nano.0, m.nano.1),
            _ => format!("{}: {} / {} health, not here", m.name, m.health.0, m.health.1),
        };
        let response = response.on_hover_text(tip);
        if response.clicked() {
            return Some(left.map_or(Deed::Select(m.id), |nano| Deed::Cast { target: m.id, nano }));
        }
        if response.secondary_clicked() {
            return Some(right.map_or(Deed::Select(m.id), |nano| Deed::Cast { target: m.id, nano }));
        }
        if response.middle_clicked() {
            return Some(Deed::Select(m.id));
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The buttons' heals: a choice the character still has stays; else the left is the strongest plain heal, the
    /// right Complete Healing (or the second strongest), the team the strongest team heal.
    #[test]
    fn the_buttons_take_the_strongest() {
        let heals = [
            (1, Heal::One { amount: 100, hits: 1, complete: false }),
            (2, Heal::One { amount: 500, hits: 1, complete: false }),
            (3, Heal::One { amount: 100, hits: 1, complete: true }),
            (4, Heal::Team { amount: 200 }),
            (5, Heal::Team { amount: 400 }),
            (6, Heal::One { amount: 30, hits: 10, complete: false }),
        ];
        assert_eq!(pick(&heals, None, Button::Left), Some(2));
        assert_eq!(pick(&heals, None, Button::Right), Some(3));
        assert_eq!(pick(&heals, None, Button::Team), Some(5));
        assert_eq!(pick(&heals, Some(1), Button::Left), Some(1));
        assert_eq!(pick(&heals, Some(99), Button::Left), Some(2), "a nano no longer had falls back");
        let no_ch = &heals[..2];
        assert_eq!(pick(no_ch, None, Button::Right), Some(1));
        assert_eq!(pick(&heals[..1], None, Button::Right), Some(1));
        assert_eq!(pick(&[], None, Button::Left), None);
        assert_eq!(pick(no_ch, None, Button::Team), None);
    }

    /// The game's nanos (MAO_GAME; skipped without): Superior Healing heals one, Complete Healing is known for itself, a
    /// heal over time counts its hits, Team Healing heals the team by its hidden nano's hit, and a nano that heals the
    /// caster alone is no heal.
    #[test]
    fn the_game_heals_are_read() {
        let Ok(game) = std::env::var("MAO_GAME") else { return };
        let db = mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap();
        let heal = |id: u32| heal_in(&db, &db.get(mao_formats::resource::Id { kind: NANO, instance: id }).unwrap().unwrap());
        assert_eq!(heal(28676), Some(Heal::One { amount: 161, hits: 1, complete: false }), "Superior Healing");
        assert_eq!(heal(28650), Some(Heal::One { amount: 100, hits: 1, complete: true }), "Complete Healing");
        assert_eq!(heal(42401), Some(Heal::One { amount: 10, hits: 28, complete: false }), "Lasting Heal");
        assert_eq!(heal(42405), Some(Heal::Team { amount: 100 }), "Team Healing");
        assert_eq!(heal(76481), None, "Health Plunder heals the caster, not the target");
    }

    #[test]
    fn choices_read_back() {
        let c = Choices { left: Some(28676), right: None, team: Some(42405), hurt_first: true };
        assert_eq!(Choices::from_text(&c.to_text()), c);
        assert_eq!(Choices::from_text("junk\nleft=x\n"), Choices::default());
    }

    /// The teams: alone, the own character; in a team its members; in a raid the own team first, then the others by
    /// place; the most hurt first when asked, the dead last.
    #[test]
    fn the_teams_are_laid_out() {
        let mut t = crate::team::Team { own: 1, ..crate::team::Team::default() };
        let alone = teams(&t, "Me", ((50, 100), (10, 20)), false);
        assert_eq!((alone.len(), alone[0].1[0].name.as_str(), alone[0].1[0].health), (1, "Me", (50, 100)));
        t.joined(1, -1, "Me", 10, 10);
        t.joined(2, -1, "Hurt", 10, 1);
        t.joined(3, -1, "Dead", 10, 1);
        t.known(1).unwrap().health = (90, 100);
        t.known(2).unwrap().health = (20, 100);
        t.known(3).unwrap().health = (0, 100);
        let names = |l: &Vec<(String, Vec<Shown>)>| l.iter().map(|g| g.1.iter().map(|m| m.name.as_str()).collect::<Vec<_>>().join(",")).collect::<Vec<_>>();
        assert_eq!(names(&teams(&t, "Me", Default::default(), false)), vec!["Me,Hurt,Dead"]);
        assert_eq!(names(&teams(&t, "Me", Default::default(), true)), vec!["Hurt,Me,Dead"]);
        t.set_place(Some(2));
        t.joined(7, 0, "Far", 10, 1);
        let raid = teams(&t, "Me", Default::default(), false);
        assert_eq!(raid.iter().map(|g| g.0.as_str()).collect::<Vec<_>>(), vec!["Team 3", "Team 1"]);
        assert_eq!(names(&raid), vec!["Me,Hurt,Dead", "Far"]);
    }
}
