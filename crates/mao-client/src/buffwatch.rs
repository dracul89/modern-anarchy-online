//! The buff watch (this client's own, `/buffs`): the nano programs the player chose to keep an eye on, each with the
//! time it has left on the character, one that is not running in red; a line on the screen and in the chat when one
//! is about to end and when it has ended; and, in a team, which members in sight lack a watched program the character
//! can cast on others. A click casts, on the road the healer window and the nano programs window use, so every
//! refusal of a cast still applies. Nothing is ever cast unasked.
//!
//! What is watched is the player's pick, made in the window ("Watch what is running now", or one from the list); it is
//! kept for the character (`buffwatch.ini` in its folder). A right click in the NCU window is not used for it: there
//! it takes the program off, as in the original.
//!
//! Whether a program "runs" follows the cast's own stacking rule (`combat::NanoLine`): a watched program is covered
//! by one of its line that stacks at least as high, whoever cast it; one of its line that stacks lower is told as
//! weaker. A team program runs on the members as its hidden program (spell 53066's stat 88), so that one's id and line
//! count as the watched one's too.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use crate::combat::{NanoLine, one_line};
use crate::theme::Palette;

/// The database type of nano programs.
const NANO: u32 = 0xfde85;
/// The spell that casts another nano at the caster's team.
const TEAM_CAST: u32 = 53066;
const FILE: &str = "buffwatch.ini";
/// "Watch what is running now" takes the programs that last this long or longer, whole (five minutes): the short ones
/// are procs and heals over time, which come and go.
const LONG_MS: u32 = 300_000;
/// The list to add from offers the character's own programs that last a minute or longer.
const BUFF_MS: u32 = 60_000;
/// A program seen with this little left, or less, when it went is told as run out; one that went with more left
/// (taken off, replaced, lost) is told as no longer running, once it has stayed away for [`GONE`].
const END_MS: u32 = 10_000;
const GONE: Duration = Duration::from_secs(3);

/// What the watch reads of a nano program's template.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Known {
    pub name: String,
    pub line: NanoLine,
    /// A team program's hidden program, the one that runs on the members, and its line.
    pub lands: Option<(u32, NanoLine)>,
    /// Cast on the caster only, whatever is selected (`ncu::self_only`).
    pub self_only: bool,
    /// Its flags have 0x8000: a hostile program.
    pub hostile: bool,
    /// The program's whole time, in milliseconds (stat 8 is in hundredths of a second).
    pub total_ms: u32,
}

impl Known {
    /// What runs on the target after a cast of the program `id`: the program itself, or a team program's hidden one.
    pub fn landing(&self, id: u32) -> (u32, NanoLine) {
        self.lands.unwrap_or((id, self.line))
    }

    /// A program whose template is not at hand: a line of its own.
    fn unknown(id: u32, name: &str) -> Known {
        Known { name: name.to_string(), line: NanoLine { strain: i64::from(id), ..NanoLine::default() }, ..Known::default() }
    }
}

/// A program's [`Known`] from its template; `nano` gives the template of another program (a team program's hidden one).
pub fn known_of(id: u32, data: &[u8], nano: &dyn Fn(u32) -> Option<Vec<u8>>) -> Option<Known> {
    let template = mao_formats::item::Item::parse(data)?;
    let lists = mao_formats::spell::lists(data);
    let lands = lists.iter().filter(|l| l.0 == 0).flat_map(|l| l.1.iter()).filter(|s| s.kind == TEAM_CAST && s.stat(88) > 0).find_map(|s| {
        let hidden = s.stat(88) as u32;
        let data = nano(hidden)?;
        let template = mao_formats::item::Item::parse(&data)?;
        Some((hidden, NanoLine::of(hidden, |n| template.stat(n).map(i64::from))))
    });
    Some(Known {
        name: template.name.clone(),
        line: NanoLine::of(id, |n| template.stat(n).map(i64::from)),
        lands,
        self_only: crate::ncu::self_only(&lists, template.stat(30).unwrap_or(0)),
        hostile: template.stat(0).unwrap_or(0) & 0x8000 != 0,
        total_ms: template.stat(8).unwrap_or(0).saturating_mul(10),
    })
}

/// The templates read so far (none: the game's data has no such program).
static KNOWN: LazyLock<Mutex<HashMap<u32, Option<Arc<Known>>>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// A program's [`Known`] from the game's data, read once.
pub fn known(id: u32) -> Option<Arc<Known>> {
    let mut cache = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(k) = cache.get(&id) {
        return k.clone();
    }
    let db = crate::net::item_db()?;
    let get = |n: u32| db.get(mao_formats::resource::Id { kind: NANO, instance: n }).ok().flatten();
    let k = get(id).and_then(|data| known_of(id, &data, &get)).map(Arc::new);
    cache.insert(id, k.clone());
    k
}

/// A program running on a character.
#[derive(Clone, Debug, PartialEq)]
pub struct On {
    pub id: u32,
    pub name: String,
    pub left_ms: u32,
    pub line: NanoLine,
}

/// How a watched program stands on a character.
#[derive(Clone, Debug, PartialEq)]
pub enum State {
    /// It runs (itself, or a team program's hidden one).
    Running { left_ms: u32, total_ms: u32 },
    /// Another of its line runs that stacks at least as high: a cast of the watched one would be refused.
    Covered { by: String, left_ms: u32 },
    /// Only a weaker one of its line runs.
    Weaker { by: String },
    Missing,
}

impl State {
    /// The time left of what stands for the watched program, when something does.
    pub fn left(&self) -> Option<u32> {
        match self {
            State::Running { left_ms, .. } | State::Covered { left_ms, .. } => Some(*left_ms),
            _ => None,
        }
    }
}

/// The state of the watched program `id` among what runs on a character.
pub fn state(id: u32, k: &Known, running: &[On]) -> State {
    let landing = k.landing(id);
    if let Some(r) = running.iter().find(|r| r.id == id || r.id == landing.0) {
        return State::Running { left_ms: r.left_ms, total_ms: k.total_ms };
    }
    let wanted = [k.line, landing.1];
    if let Some(r) = running.iter().filter(|r| wanted.iter().any(|w| one_line(w, &r.line) && r.line.order >= w.order)).max_by_key(|r| r.left_ms) {
        return State::Covered { by: r.name.clone(), left_ms: r.left_ms };
    }
    match running.iter().find(|r| wanted.iter().any(|w| one_line(w, &r.line))) {
        Some(r) => State::Weaker { by: r.name.clone() },
        None => State::Missing,
    }
}

/// The character's own program to cast for the watched program `id`: the program itself (or the team program whose
/// hidden one it is); else the highest of its line among the friendly ones.
pub fn caster(id: u32, k: &Known, own: &[(u32, Arc<Known>)]) -> Option<u32> {
    let landing = k.landing(id);
    if let Some(p) = own.iter().find(|p| p.0 == id || p.1.landing(p.0).0 == id) {
        return Some(p.0);
    }
    own.iter().filter(|p| !p.1.hostile && one_line(&landing.1, &p.1.landing(p.0).1)).max_by_key(|p| p.1.landing(p.0).1.order).map(|p| p.0)
}

/// Whether a character running `running` lacks what a cast of `program` would put on it: nothing of it runs there,
/// nor one of its line that stacks at least as high.
pub fn lacks(running: &[(u32, NanoLine)], program: u32, landing: (u32, NanoLine)) -> bool {
    !running.iter().any(|r| r.0 == program || r.0 == landing.0 || one_line(&landing.1, &r.1) && r.1.order >= landing.1.order)
}

/// What the warnings remember of a watched program that was seen running.
struct Seen {
    /// Seen with more left than the warning's time: only then is the warning due when it comes under it.
    above: bool,
    warned: bool,
    left_ms: u32,
    /// When it was first found not running (none: it runs).
    gone: Option<Instant>,
}

/// The warnings: a line when a watched program comes under the warning's time, and one when it has gone.
#[derive(Default)]
pub struct Tracker {
    seen: HashMap<u32, Seen>,
}

impl Tracker {
    /// One look at the watched programs `(id, name, state)`: the lines to tell. A program that was never seen
    /// running says nothing (the one that is missing at login shows red in the window only), and neither does one
    /// that was already under the warning's time when first seen.
    pub fn tick(&mut self, now: Instant, rows: &[(u32, &str, &State)], warn_ms: u32) -> Vec<String> {
        let mut lines = Vec::new();
        for &(id, name, state) in rows {
            match state.left() {
                Some(left) => {
                    let seen = self.seen.entry(id).or_insert(Seen { above: false, warned: false, left_ms: left, gone: None });
                    seen.left_ms = left;
                    seen.gone = None;
                    if left > warn_ms {
                        seen.above = true;
                        seen.warned = false;
                    } else if seen.above && !seen.warned {
                        seen.warned = true;
                        lines.push(format!("Buff watch: {name} runs out in {}.", span(left)));
                    }
                }
                None => {
                    let Some(seen) = self.seen.get_mut(&id) else { continue };
                    let since = *seen.gone.get_or_insert(now);
                    if seen.left_ms <= END_MS {
                        lines.push(format!("Buff watch: {name} has run out."));
                        self.seen.remove(&id);
                    } else if now.saturating_duration_since(since) >= GONE {
                        lines.push(format!("Buff watch: {name} is no longer running."));
                        self.seen.remove(&id);
                    }
                }
            }
        }
        self.seen.retain(|id, _| rows.iter().any(|r| r.0 == *id));
        lines
    }
}

/// A time for a line: seconds under two minutes, else minutes.
fn span(ms: u32) -> String {
    let seconds = (ms + 500) / 1000;
    if seconds >= 120 { format!("{} minutes", (seconds + 30) / 60) } else { format!("{seconds} seconds") }
}

/// `m:ss` (or `h:mm:ss`) of a time in milliseconds.
fn clock(ms: u32) -> String {
    let seconds = ms / 1000;
    if seconds >= 3600 { format!("{}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60) } else { format!("{}:{:02}", seconds / 60, seconds % 60) }
}

/// One watched program: its id and the name it had when it was picked (shown while the game's data is not at hand).
#[derive(Clone, Debug, PartialEq)]
pub struct Watch {
    pub nano: u32,
    pub name: String,
}

/// The window's choices, kept for the character.
#[derive(Clone, Debug, PartialEq)]
pub struct Choices {
    pub watched: Vec<Watch>,
    /// The warning's time, in seconds.
    pub warn_s: u32,
    /// The team's part is shown.
    pub team: bool,
}

impl Default for Choices {
    fn default() -> Self {
        Choices { watched: Vec::new(), warn_s: 60, team: true }
    }
}

impl Choices {
    fn from_text(text: &str) -> Choices {
        let mut c = Choices::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else { continue };
            let value = value.trim();
            match key.trim() {
                "warn" => c.warn_s = value.parse().ok().filter(|s| (10..=600).contains(s)).unwrap_or(c.warn_s),
                "team" => c.team = value == "1",
                "watch" => {
                    let (id, name) = value.split_once(' ').unwrap_or((value, ""));
                    if let Some(nano) = id.parse::<u32>().ok().filter(|&n| n != 0 && !c.watched.iter().any(|w| w.nano == n)) {
                        c.watched.push(Watch { nano, name: name.trim().to_string() });
                    }
                }
                _ => {}
            }
        }
        c
    }

    fn to_text(&self) -> String {
        let mut text = format!("warn={}\nteam={}\n", self.warn_s, u8::from(self.team));
        for w in &self.watched {
            text.push_str(&format!("watch={} {}\n", w.nano, w.name));
        }
        text
    }
}

/// The choices last read or written, and whose they are.
static CHOICES: Mutex<Option<(Option<u32>, Choices)>> = Mutex::new(None);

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
            eprintln!("buff watch: could not write {}: {e}", path.display());
        }
    }
    *CHOICES.lock().unwrap_or_else(|e| e.into_inner()) = Some((character, c));
}

/// A preview's choices, in place of the character's.
pub fn set_preview(c: Choices) {
    *CHOICES.lock().unwrap_or_else(|e| e.into_inner()) = Some((crate::charprefs::character(), c));
}

/// The programs running on the team's and the raid's members in sight, as the connection last told (a member out
/// of sight is not in it: the client knows the programs of the characters it sees only).
static TEAM: Mutex<Vec<(u32, Vec<u32>)>> = Mutex::new(Vec::new());

pub fn set_team(running: Vec<(u32, Vec<u32>)>) {
    *TEAM.lock().unwrap_or_else(|e| e.into_inner()) = running;
}

fn team_running(id: u32) -> Option<Vec<u32>> {
    TEAM.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|m| m.0 == id).map(|m| m.1.clone())
}

/// What a click in the window asks for: the nano cast, after the character named is made the target (none: cast as
/// things stand, which a program for the caster alone or for the team needs no target for).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Deed {
    pub select: Option<u32>,
    pub nano: u32,
}

/// One watched program as the window draws it.
struct Row {
    nano: u32,
    name: String,
    state: State,
    /// The own program a click casts, and whether it needs no target.
    caster: Option<(u32, bool)>,
    icon: Option<Arc<crate::gear::Icon>>,
}

/// A watched program the character can cast on others.
struct Cast {
    program: u32,
    name: String,
    landing: (u32, NanoLine),
    /// A team program: one cast is for all.
    team: bool,
    range: f32,
}

#[derive(Default)]
pub struct BuffWindow {
    pub open: bool,
    tracker: Tracker,
    /// Whose programs the tracker has seen: another character starts it afresh, so that what the last one had
    /// running is not told as gone.
    of: Option<u32>,
    textures: HashMap<u32, egui::TextureHandle>,
    /// The warnings told, for the chat.
    pub lines: Vec<String>,
}

impl BuffWindow {
    /// One frame: the warnings (the window open or not), and the window when it is open. `programs` are the
    /// character's nano programs, `nanos` what runs on it. Gives back what a click asked for.
    pub fn frame(&mut self, ctx: &egui::Context, palette: &Palette, programs: &[crate::nanoprograms::Program], nanos: &[crate::ncu::NanoInfo], own_name: &str) -> Vec<Deed> {
        let mut deeds = Vec::new();
        let mut choices = choices();
        if choices.watched.is_empty() && !self.open {
            return deeds;
        }
        let before = choices.clone();
        let now = Instant::now();
        let character = crate::charprefs::character();
        if self.of != character {
            self.of = character;
            self.tracker = Tracker::default();
        }
        let line_of = |id: u32| known(id).map_or(NanoLine { strain: i64::from(id), ..NanoLine::default() }, |k| k.line);
        let running: Vec<On> = nanos.iter().map(|n| On { id: n.id, name: n.name.clone(), left_ms: n.left(now), line: line_of(n.id) }).collect();
        let own: Vec<(u32, Arc<Known>)> = programs.iter().filter_map(|p| known(p.id).map(|k| (p.id, k))).collect();
        let rows: Vec<Row> = choices
            .watched
            .iter()
            .map(|w| {
                let k = known(w.nano).unwrap_or_else(|| Arc::new(Known::unknown(w.nano, &w.name)));
                let caster = caster(w.nano, &k, &own);
                let program = caster.and_then(|id| programs.iter().find(|p| p.id == id));
                Row {
                    nano: w.nano,
                    name: if k.name.is_empty() { format!("Nano #{}", w.nano) } else { k.name.clone() },
                    state: state(w.nano, &k, &running),
                    caster: caster.map(|id| (id, own.iter().find(|p| p.0 == id).is_some_and(|p| p.1.self_only || p.1.lands.is_some()))),
                    icon: program.and_then(|p| p.icon.clone()),
                }
            })
            .collect();
        let told: Vec<(u32, &str, &State)> = rows.iter().map(|r| (r.nano, r.name.as_str(), &r.state)).collect();
        for line in self.tracker.tick(now, &told, choices.warn_s * 1000) {
            crate::notifications::add(&line);
            self.lines.push(line);
        }
        if !self.open {
            return deeds;
        }
        let text = egui::Color32::from_rgb(palette.text[0], palette.text[1], palette.text[2]);
        let accent = egui::Color32::from_rgb(palette.accent[0], palette.accent[1], palette.accent[2]);
        let own_id = crate::team::with(|t| t.own);
        let icons: Vec<Option<egui::TextureId>> = rows
            .iter()
            .map(|r| {
                r.icon.as_ref().map(|icon| {
                    self.textures.entry(icon.id).or_insert_with(|| ctx.load_texture(format!("buff-icon-{}", icon.id), egui::ColorImage::from_rgba_unmultiplied([icon.width, icon.height], &icon.rgba), egui::TextureOptions::LINEAR)).id()
                })
            })
            .collect();
        // (a watched program the character can cast on others: for the team's part)
        let mut casts: Vec<Cast> = Vec::new();
        for (id, _) in rows.iter().filter_map(|r| r.caster) {
            if let Some((_, k)) = own.iter().find(|p| p.0 == id).filter(|p| !p.1.hostile && !p.1.self_only)
                && !casts.iter().any(|c| c.program == id)
            {
                let range = programs.iter().find(|p| p.id == id).map_or(0.0, |p| p.columns.range as f32);
                casts.push(Cast { program: id, name: k.name.clone(), landing: k.landing(id), team: k.lands.is_some(), range });
            }
        }
        let groups = crate::team::with(|t| crate::healer::teams(t, own_name, ((0, 0), (0, 0)), false));
        let in_team = groups.iter().any(|g| g.1.iter().any(|m| m.id != own_id));
        // (a program already seen to by what is watched: the watched one itself, its hidden one, or one of its line)
        let seen_to = |c: &Choices, id: u32, line: &NanoLine| {
            c.watched.iter().any(|w| {
                let k = known(w.nano).unwrap_or_else(|| Arc::new(Known::unknown(w.nano, &w.name)));
                w.nano == id || k.landing(w.nano).0 == id || one_line(&k.line, line) || one_line(&k.landing(w.nano).1, line)
            })
        };
        let mut open = self.open;
        crate::chrome::window(ctx, palette, "BuffWatch", "Buff watch", &mut open, |w| w.resizable(true).default_size(egui::vec2(380.0, 360.0)).min_size(egui::vec2(260.0, 150.0)).default_pos(crate::layout::pos("BuffWatch", egui::pos2(140.0, 260.0))), |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui.button("Watch what is running now").on_hover_text("Adds every friendly program on you that lasts five minutes or longer.").clicked() {
                    for r in &running {
                        if known(r.id).is_some_and(|k| !k.hostile && k.total_ms >= LONG_MS) && !seen_to(&choices, r.id, &r.line) {
                            choices.watched.push(Watch { nano: r.id, name: r.name.clone() });
                        }
                    }
                }
                egui::ComboBox::from_id_salt("buffwatch-add").selected_text("Add a program").width(150.0).show_ui(ui, |ui| {
                    // (what runs now first, then the character's own programs that last a minute or longer)
                    let mut offered: Vec<(u32, String)> = running.iter().filter(|r| known(r.id).is_none_or(|k| !k.hostile)).map(|r| (r.id, format!("{} (running)", r.name))).collect();
                    let mut mine: Vec<(u32, String)> = own.iter().filter(|p| !p.1.hostile && p.1.total_ms >= BUFF_MS && !offered.iter().any(|o| o.0 == p.0)).map(|p| (p.0, p.1.name.clone())).collect();
                    mine.sort_by(|a, b| a.1.cmp(&b.1));
                    offered.extend(mine);
                    offered.retain(|o| !choices.watched.iter().any(|w| w.nano == o.0));
                    if offered.is_empty() {
                        ui.label("Nothing more to add.");
                    }
                    for (id, label) in offered {
                        if ui.selectable_label(false, &label).clicked() {
                            let name = known(id).map_or_else(|| label.trim_end_matches(" (running)").to_string(), |k| k.name.clone());
                            choices.watched.push(Watch { nano: id, name });
                        }
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Warn at").color(text));
                ui.add(egui::DragValue::new(&mut choices.warn_s).range(10..=600).suffix(" s"));
                ui.label(egui::RichText::new("left").color(text));
                ui.add_space(12.0);
                ui.checkbox(&mut choices.team, egui::RichText::new("Team").color(text)).on_hover_text("Shows which members of your team lack a watched program you can cast on them.");
            });
            ui.separator();
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                if rows.is_empty() {
                    ui.label(egui::RichText::new("Nothing is watched yet. Cast your buffs, then press \"Watch what is running now\", or add a program from the list.").color(text));
                }
                let mut dropped = None;
                for (row, icon) in rows.iter().zip(&icons) {
                    match draw_row(ui, row, *icon, choices.warn_s * 1000, text, accent) {
                        Some(Click::Cast) => {
                            if let Some((nano, direct)) = row.caster {
                                deeds.push(Deed { select: (!direct).then_some(own_id), nano });
                            }
                        }
                        Some(Click::Drop) => dropped = Some(row.nano),
                        None => {}
                    }
                }
                if let Some(nano) = dropped {
                    choices.watched.retain(|w| w.nano != nano);
                }
                if choices.team && in_team {
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new("Team").color(accent).strong());
                    if casts.is_empty() {
                        ui.label(egui::RichText::new("None of the watched programs is yours to cast on others.").small().color(text.gamma_multiply(0.7)));
                    }
                    for (label, members) in &groups {
                        if !label.is_empty() {
                            ui.label(egui::RichText::new(label).small().color(accent));
                        }
                        for m in members.iter().filter(|m| m.id != own_id) {
                            ui.horizontal_wrapped(|ui| {
                                let name: String = m.name.chars().take(16).collect();
                                ui.allocate_ui_with_layout(egui::vec2(104.0, 18.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                    ui.set_min_width(104.0);
                                    ui.label(egui::RichText::new(name).color(text));
                                });
                                let Some(on) = team_running(m.id).filter(|_| m.here) else {
                                    ui.label(egui::RichText::new("?").color(text.gamma_multiply(0.6))).on_hover_text("Not in sight: what runs on them is not known.");
                                    return;
                                };
                                let on: Vec<(u32, NanoLine)> = on.iter().map(|&id| (id, line_of(id))).collect();
                                let lacking: Vec<&Cast> = casts.iter().filter(|c| lacks(&on, c.program, c.landing)).collect();
                                if lacking.is_empty() && !casts.is_empty() {
                                    ui.label(egui::RichText::new("has them all").small().color(text.gamma_multiply(0.6)));
                                }
                                for c in lacking {
                                    let far = c.range > 0.0 && m.distance.is_some_and(|d| d > c.range);
                                    let short: String = c.name.chars().take(22).collect();
                                    let label = egui::RichText::new(short).small().color(if far { text.gamma_multiply(0.45) } else { text });
                                    let tip = if far { format!("{} lacks {}. Out of its range.", m.name, c.name) } else { format!("{} lacks {}. Click to cast it.", m.name, c.name) };
                                    if ui.button(label).on_hover_text(tip).clicked() {
                                        deeds.push(Deed { select: (!c.team).then_some(m.id), nano: c.program });
                                    }
                                }
                            });
                        }
                    }
                }
                ui.add_space(4.0);
                ui.label(egui::RichText::new("Click a program to cast it, right click to stop watching it.").small().color(text.gamma_multiply(0.7)));
            });
        });
        self.open = open;
        if choices != before {
            keep(choices);
        }
        deeds
    }
}

enum Click {
    Cast,
    Drop,
}

/// One watched program's row: its picture, its name, and the time it has left as a bar (amber under the warning's
/// time) or what is wrong in words.
fn draw_row(ui: &mut egui::Ui, row: &Row, icon: Option<egui::TextureId>, warn_ms: u32, text: egui::Color32, accent: egui::Color32) -> Option<Click> {
    let size = egui::vec2(ui.available_width().max(200.0), 24.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 3.0, egui::Color32::from_black_alpha(150));
    let picture = egui::Rect::from_min_size(rect.min + egui::vec2(2.0, 2.0), egui::vec2(20.0, 20.0));
    match icon {
        Some(texture) => {
            painter.image(texture, picture, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
        }
        None => {
            painter.rect_filled(picture, 2.0, egui::Color32::from_gray(50));
        }
    }
    let font = egui::FontId::proportional(12.0);
    let red = egui::Color32::from_rgb(230, 70, 60);
    let amber = egui::Color32::from_rgb(235, 170, 40);
    let green = egui::Color32::from_rgb(70, 180, 80);
    let half = rect.left() + 26.0 + (size.x - 26.0) * 0.52;
    let name_clip = egui::Rect::from_min_max(rect.min + egui::vec2(26.0, 0.0), egui::pos2(half - 4.0, rect.bottom()));
    ui.painter_at(name_clip).text(egui::pos2(rect.left() + 28.0, rect.center().y), egui::Align2::LEFT_CENTER, &row.name, font.clone(), if row.state.left().is_some() { text } else { red });
    let bar = egui::Rect::from_min_max(egui::pos2(half, rect.top() + 4.0), egui::pos2(rect.right() - 4.0, rect.bottom() - 4.0));
    let tip = match &row.state {
        State::Running { left_ms, total_ms } => {
            let low = *left_ms <= warn_ms;
            draw_bar(&painter, bar, *left_ms, *total_ms, if low { amber } else { green });
            painter.text(bar.center(), egui::Align2::CENTER_CENTER, clock(*left_ms), font, if low { amber } else { egui::Color32::WHITE });
            format!("{}: {} left.", row.name, clock(*left_ms))
        }
        State::Covered { by, left_ms } => {
            // (another program stands for it: no bar of its own, that one's time in words)
            painter.rect_filled(bar, 2.0, egui::Color32::from_gray(40));
            painter.text(bar.center(), egui::Align2::CENTER_CENTER, format!("covered  {}", clock(*left_ms)), font, if *left_ms <= warn_ms { amber } else { green });
            format!("{}: covered by {by}, which stacks as high or higher, {} left.", row.name, clock(*left_ms))
        }
        State::Weaker { by } => {
            painter.text(bar.left_center(), egui::Align2::LEFT_CENTER, "weaker one running", font, amber);
            format!("{}: not running. Only the weaker {by} of its line is.", row.name)
        }
        State::Missing => {
            painter.text(bar.left_center(), egui::Align2::LEFT_CENTER, "not running", font, red);
            format!("{}: not running.", row.name)
        }
    };
    if response.hovered() {
        painter.rect_stroke(rect, 3.0, egui::Stroke::new(1.0, accent), egui::StrokeKind::Inside);
    }
    let how = if row.caster.is_some() { "Click to cast it, right click to stop watching it." } else { "It is not one of your programs: someone else casts it. Right click to stop watching it." };
    let response = response.on_hover_text(format!("{tip}\n{how}"));
    if response.clicked() {
        return Some(Click::Cast);
    }
    if response.secondary_clicked() {
        return Some(Click::Drop);
    }
    None
}

/// A time bar: the share left of the whole (full when the whole is not known).
fn draw_bar(painter: &egui::Painter, bar: egui::Rect, left_ms: u32, total_ms: u32, colour: egui::Color32) {
    painter.rect_filled(bar, 2.0, egui::Color32::from_gray(40));
    let share = if total_ms == 0 { 1.0 } else { (left_ms as f32 / total_ms as f32).clamp(0.0, 1.0) };
    painter.rect_filled(egui::Rect::from_min_size(bar.min, egui::vec2(bar.width() * share, bar.height())), 2.0, colour);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(order: i64, strain: i64) -> NanoLine {
        NanoLine { order, strain, ..NanoLine::default() }
    }

    fn on(id: u32, left_ms: u32, l: NanoLine) -> On {
        On { id, name: format!("nano {id}"), left_ms, line: l }
    }

    fn buff(order: i64, strain: i64) -> Known {
        Known { name: "buff".into(), line: line(order, strain), total_ms: 3_600_000, ..Known::default() }
    }

    /// A watched program runs as itself; one of its line that stacks as high or higher covers it; a lower one of the
    /// line is told as weaker; another line's program is nothing to it.
    #[test]
    fn a_watched_program_is_running_covered_weaker_or_missing() {
        let k = buff(50, 147);
        assert_eq!(state(10, &k, &[on(10, 90_000, line(50, 147))]), State::Running { left_ms: 90_000, total_ms: 3_600_000 });
        assert_eq!(state(10, &k, &[on(11, 70_000, line(80, 147))]), State::Covered { by: "nano 11".into(), left_ms: 70_000 });
        assert_eq!(state(10, &k, &[on(12, 70_000, line(50, 147))]), State::Covered { by: "nano 12".into(), left_ms: 70_000 });
        assert_eq!(state(10, &k, &[on(13, 70_000, line(20, 147))]), State::Weaker { by: "nano 13".into() });
        assert_eq!(state(10, &k, &[on(14, 70_000, line(90, 148))]), State::Missing);
        assert_eq!(state(10, &k, &[]), State::Missing);
        // (itself wins over a stronger one of the line that also runs)
        assert_eq!(state(10, &k, &[on(11, 70_000, line(80, 147)), on(10, 5_000, line(50, 147))]).left(), Some(5_000));
    }

    /// A team program is watched by its own id and runs on the character as its hidden program.
    #[test]
    fn a_team_program_runs_as_its_hidden_one() {
        let k = Known { lands: Some((77, line(50, 300))), ..buff(0, 10) };
        assert_eq!(state(10, &k, &[on(77, 40_000, line(50, 300))]), State::Running { left_ms: 40_000, total_ms: 3_600_000 });
        assert_eq!(state(10, &k, &[on(78, 40_000, line(60, 300))]), State::Covered { by: "nano 78".into(), left_ms: 40_000 });
        assert_eq!(state(10, &k, &[on(79, 40_000, line(10, 300))]), State::Weaker { by: "nano 79".into() });
    }

    /// The program a click casts: the watched one when it is the character's own, the team program for its hidden
    /// one, else the highest friendly one of the line; none when the character has nothing of the line.
    #[test]
    fn the_caster_of_a_watched_program() {
        let own = vec![
            (10, Arc::new(buff(50, 147))),
            (20, Arc::new(buff(80, 147))),
            (30, Arc::new(Known { lands: Some((77, line(50, 300))), ..buff(0, 30) })),
            (40, Arc::new(Known { hostile: true, ..buff(99, 500) })),
        ];
        assert_eq!(caster(10, &buff(50, 147), &own), Some(10));
        assert_eq!(caster(77, &Known { line: line(50, 300), ..Known::default() }, &own), Some(30));
        // (someone else's stronger one of the line: the character's own highest)
        assert_eq!(caster(99, &buff(95, 147), &own), Some(20));
        assert_eq!(caster(98, &buff(10, 500), &own), None);
        assert_eq!(caster(97, &buff(10, 600), &own), None);
    }

    /// A member lacks a program when nothing of it, nor one of its line stacking as high, runs on them.
    #[test]
    fn what_a_member_lacks() {
        let landing = (10, line(50, 147));
        assert!(lacks(&[], 10, landing));
        assert!(!lacks(&[(10, line(50, 147))], 10, landing));
        assert!(!lacks(&[(11, line(80, 147))], 10, landing));
        assert!(lacks(&[(13, line(20, 147))], 10, landing));
        assert!(lacks(&[(14, line(90, 148))], 10, landing));
        // (a team program's hidden one on the member)
        assert!(!lacks(&[(77, line(50, 300))], 30, (77, line(50, 300))));
    }

    /// The warnings: once when a program seen above the warning's time comes under it, again after a recast; "has
    /// run out" when it goes at its end; "no longer running" when it goes early and stays away; nothing for one never
    /// seen running, nor for one first seen already under the time.
    #[test]
    fn the_warnings() {
        let mut t = Tracker::default();
        let start = Instant::now();
        let at = |s: u64| start + Duration::from_secs(s);
        let running = |left_ms: u32| State::Running { left_ms, total_ms: 3_600_000 };
        let look = |t: &mut Tracker, s: u64, state: &State| t.tick(at(s), &[(10, "Iron Circle", state)], 60_000);
        assert!(look(&mut t, 0, &State::Missing).is_empty());
        assert!(look(&mut t, 1, &running(120_000)).is_empty());
        assert_eq!(look(&mut t, 61, &running(60_000)), ["Buff watch: Iron Circle runs out in 60 seconds."]);
        assert!(look(&mut t, 62, &running(59_000)).is_empty());
        // (cast again: the warning is due once more)
        assert!(look(&mut t, 63, &running(3_600_000)).is_empty());
        assert_eq!(look(&mut t, 64, &running(45_000)), ["Buff watch: Iron Circle runs out in 45 seconds."]);
        assert!(look(&mut t, 100, &running(9_000)).is_empty());
        assert_eq!(look(&mut t, 109, &State::Missing), ["Buff watch: Iron Circle has run out."]);
        assert!(look(&mut t, 110, &State::Missing).is_empty());
        // (taken off with time left: told once it has stayed away)
        assert!(look(&mut t, 200, &running(900_000)).is_empty());
        assert!(look(&mut t, 201, &State::Missing).is_empty());
        assert!(look(&mut t, 202, &State::Weaker { by: "x".into() }).is_empty());
        assert_eq!(look(&mut t, 204, &State::Missing), ["Buff watch: Iron Circle is no longer running."]);
        // (back within the three seconds, a zoning's gap: nothing told)
        assert!(look(&mut t, 300, &running(900_000)).is_empty());
        assert!(look(&mut t, 301, &State::Missing).is_empty());
        assert!(look(&mut t, 302, &running(898_000)).is_empty());
        assert!(look(&mut t, 400, &running(798_000)).is_empty());
        // (first seen under the time: no warning, but its end is told)
        let mut t = Tracker::default();
        assert!(look(&mut t, 0, &running(30_000)).is_empty());
        assert!(look(&mut t, 25, &running(5_000)).is_empty());
        assert_eq!(look(&mut t, 30, &State::Missing), ["Buff watch: Iron Circle has run out."]);
    }

    #[test]
    fn choices_read_back() {
        let c = Choices { watched: vec![Watch { nano: 29248, name: "Essence of Behemoth".into() }, Watch { nano: 77, name: String::new() }], warn_s: 90, team: false };
        assert_eq!(Choices::from_text(&c.to_text()), c);
        assert_eq!(Choices::from_text("warn=5\nwatch=0 x\nwatch=12 A\nwatch=12 B\nother=1\n"), Choices { watched: vec![Watch { nano: 12, name: "A".into() }], ..Choices::default() });
        assert_eq!(Choices::from_text(""), Choices::default());
    }

    #[test]
    fn times_in_words() {
        assert_eq!(span(60_000), "60 seconds");
        assert_eq!(span(44_600), "45 seconds");
        assert_eq!(span(300_000), "5 minutes");
        assert_eq!((clock(754_000), clock(3_725_000)), ("12:34".to_string(), "1:02:05".to_string()));
    }
}
