//! The raid window, GUI.dll's `RaidViewModule_c` (`raid_window`, the control center's Team menu "#Raid"): the skin's
//! `Views/Raid.xml`, six teams of six lines (a number, the profession's picture `t<n>p<m>_Prof`, the level `t<n>p<m>_Level`
//! and the name `t<n>p<m>_Name`), with "Convert To Raid" and "Raid Locks" above them.
//!
//! As the original's (`RaidWindow_c`, FUN_10103127; its refill FUN_10102bbe):
//!
//! * **The teams are filled only in a raid** (`N3Msg_IsInRaidTeam`): each team's members in their order
//!   (`N3Msg_GetTeamMemberList(place)`: name, the profession's picture, the level), the one leader's name (of one's
//!   own team, as the server named it) in 0x11eeaa. Outside a raid, in a team or not, all 36 lines are empty. (Until
//!   2026-11-18 the own team stood as Team 1 in a plain team too.) Nothing marks one's own character, a dead member
//!   or an absent one.
//! * **Convert To Raid** is enabled in a team that is no raid yet; a click asks `N3Msg_CreateRaid`, which sends the
//!   raid command 1 only for the team's leader and says nothing otherwise. **Raid Locks** always asks for the lock
//!   list (command 6); the server's answer is said in the chat (`net.rs`).
//!
//! * **A left press on a line** (FUN_10102740) marks it, an empty one too: one line at a time has 0x88aadd behind
//!   it. It selects nobody and a double click does nothing more.
//! * **A right press on a member's line** opens a menu only for one who leads their own team: the text 10000
//!   "MakeXLeader" with the name, on the lines of the raid's first team only, which is
//!   `N3Msg_TransferTeamLeadership` (`CharacterAction` 0x19); and "Kick_" with the name on every member's line,
//!   `N3Msg_KickTeamMember` (0x16). Gamecode sends neither for oneself. There is no "Info on" as in the team window.
//! * **A member is moved to another team** by dragging: the press arms it, five pixels of movement start it
//!   (FUN_101024b0; anybody may, the server decides), and the name is carried at the pointer. It is dropped by a
//!   later *press* on a team's box (FUN_10102e77: the original's drags end on a press over a window, so letting go
//!   over the window keeps carrying): the same team does nothing; a team of six gives the error box with the text
//!   110 "Feedback_TargetTeamFull" and nothing is sent; else `N3Msg_MoveRaidMember`, the raid command 4 with the
//!   member's number and the team's place from 0 (Gamecode 0x10018454 puts them in the one identity's two halves).
//! * **Letting the carried member go over the world** makes that member's raid bar there ([`crate::raidbars`],
//!   FUN_10102335).
//!
//! No capture has a raid: the teams' data (`team.rs`) and the commands are read from the code and were never
//! seen on the wire. This client's own: Escape, a press outside the window and closing it end a carry (what the
//! original does with a press on another window was not read).

use crate::theme::Palette;

/// A member as the window last showed it: id, name, level, profession, leader.
type Shown = Vec<(u32, String, i64, i64, bool)>;

/// What the six teams show: in a raid each team's members (`Team::raid_team`), outside one nothing.
pub fn teams(team: &crate::team::Team) -> [Shown; 6] {
    std::array::from_fn(|place| {
        if !team.in_raid() {
            return Vec::new();
        }
        team.raid_team(place).iter().map(|m| (m.id, m.name.clone(), m.level, m.profession, team.leader == Some(m.id))).collect()
    })
}

/// What a click on one of the two buttons sends: the raid command's number. "Convert To Raid" (`CreateRaid`) only
/// for the leader of a team (`N3Msg_CreateRaid`), "Raid Locks" (`ListLocks`) always (`N3Msg_RequestRaidLocks`).
pub fn button(name: &str, team: &crate::team::Team) -> Option<u32> {
    match name {
        "CreateRaid" if team.leads() => Some(1),
        "ListLocks" => Some(6),
        _ => None,
    }
}

/// The marked line's colour (`ViewSurface_c::SetColor(0x88aadd)`).
const MARKED: egui::Color32 = egui::Color32::from_rgb(0x88, 0xaa, 0xdd);
/// The movement that starts a drag (the float at 0x101a8ba0).
const DRAG_STARTS: f32 = 5.0;
/// The carried name's picture (`TextView "MemberDrag"`, `Rect(0, 0, 100, 20)`, held by its middle).
const CARRIED: egui::Vec2 = egui::vec2(100.0, 20.0);

/// What an entry of a line's menu does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {
    Lead(u32),
    Kick(u32),
}

/// The menu of the line `slot` of the team at `place` (both from 0), FUN_10102740's right press: none unless
/// one's own character leads its team and the line has a member; "MakeXLeader" only on the first team's lines,
/// "Kick_" on every one.
pub fn line_menu(team: &crate::team::Team, place: usize, slot: usize) -> Vec<(String, Deed)> {
    if !team.leads() || !team.in_raid() {
        return Vec::new();
    }
    let Some(m) = team.raid_team(place).get(slot) else { return Vec::new() };
    let text = |key: &str, own_words: &str| crate::gui::xml::ldb_named(10000, key, own_words);
    let mut entries = Vec::new();
    if place == 0 {
        entries.push((mao_formats::ldb::format(&text("MakeXLeader", "Make %s the leader"), &[mao_formats::ldb::Arg::Text(&m.name)]), Deed::Lead(m.id)));
    }
    entries.push((format!("{}{}", text("Kick_", "Put out "), m.name), Deed::Kick(m.id)));
    entries
}

/// A member carried by the mouse: who, and the team's place it was taken from.
#[derive(Clone, Debug, PartialEq)]
pub struct Carried {
    pub id: u32,
    pub name: String,
    pub from: usize,
}

/// What a press on the box of the team at `target` does with the carried member (FUN_10102e77).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Drop {
    /// The member's own team, or no team to ask about: nothing, and the member stays carried.
    Nothing,
    /// The team has its six: the error box, nothing sent, still carried.
    Full,
    /// The raid command 4's identity: the member's number, the team's place.
    Move(u32, u32),
}

pub fn drop_on(team: &crate::team::Team, carried: &Carried, target: usize) -> Drop {
    if target == carried.from || team.members.is_empty() || target >= 6 {
        Drop::Nothing
    } else if team.in_raid() && team.raid_team(target).len() >= 6 {
        Drop::Full
    } else {
        Drop::Move(carried.id, target as u32)
    }
}

/// What is under the pointer in the window: the line (team, slot) and the team's box, both from 0.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Under {
    line: Option<(usize, usize)>,
    team: Option<usize>,
    /// Over the window's views at all.
    window: bool,
}

#[derive(Default)]
pub struct RaidWindow {
    pub open: bool,
    window: Option<crate::gui::window::XmlWindow>,
    shown: Option<[Shown; 6]>,
    /// The line last pressed (team, slot).
    marked: Option<(usize, usize)>,
    /// A press that may become a drag: where, and on which line.
    armed: Option<(egui::Pos2, (usize, usize))>,
    carried: Option<Carried>,
    popup: Option<crate::gui::popup::PopupMenu>,
    popup_for: Vec<Deed>,
    /// A carried member let go over the world: where, the team's place and the member (a raid bar is wanted).
    bar: Option<(egui::Pos2, usize, u32)>,
    /// The raid bars, which are there whether this window is open or not (`RaidViewModule_c`).
    pub bars: crate::raidbars::RaidBars,
    /// The option `LockRaidBars`.
    pub lock_bars: bool,
    sample: bool,
}

/// The skin's picture of a profession (`GFX_GUI_ICON_PROFESSION_<n>`, the profession's number).
pub fn profession_picture(profession: i64) -> String {
    if (1..=15).contains(&profession) {
        format!("GFX_GUI_ICON_PROFESSION_{profession}")
    } else {
        String::new()
    }
}

/// Fills team `t`'s six lines (`t<t>p<p>_*`) with `members` (none past them).
fn fill_team(tree: &mut crate::gui::view::Tree, root: crate::gui::view::Id, t: usize, members: &[(u32, String, i64, i64, bool)]) {
    for p in 1..=6 {
        let m = members.get(p - 1);
        if let Some(id) = tree.find(root, &format!("t{t}p{p}_Level"))
            && let Some(v) = tree.control_mut::<crate::gui::controls::TextView>(id)
        {
            v.set_text(&m.map(|m| m.2.to_string()).unwrap_or_default());
        }
        if let Some(id) = tree.find(root, &format!("t{t}p{p}_Name"))
            && let Some(v) = tree.control_mut::<crate::gui::controls::TextView>(id)
        {
            let name = m.map(|m| if m.4 { format!("<font color=#11eeaa>{}</font>", m.1) } else { m.1.clone() }).unwrap_or_default();
            v.set_text(&name);
        }
        if let Some(id) = tree.find(root, &format!("t{t}p{p}_Prof"))
            && let Some(v) = tree.control_mut::<crate::gui::controls::BitmapView>(id)
        {
            v.bitmap = m.map(|m| profession_picture(m.3)).unwrap_or_default();
        }
    }
}

impl RaidWindow {
    /// For the pictures (`MAO_UI_PREVIEW=raid`): a made-up raid of three teams (put in [`crate::team`]), the
    /// window open with a line marked, and three raid bars.
    pub fn sample() -> RaidWindow {
        use crate::team::Mate;
        let mate = |id: u32, name: &str, level: i64, profession: i64, health: (i64, i64)| Mate { id, name: name.to_string(), level, profession, health, nano: (health.0 / 2, health.1) };
        crate::team::with(|t| {
            t.own = 1;
            t.members = vec![mate(1, "Maotest", 60, 6, (1480, 1480)), mate(2, "Nerfit", 58, 10, (910, 1630)), mate(3, "Docsalot", 61, 5, (1200, 1200))];
            t.leader = Some(1);
            t.set_place(Some(0));
            t.others[1] = vec![mate(11, "Trooperx", 55, 1, (2100, 2100)), mate(12, "Gridhop", 57, 3, (800, 1400))];
            t.others[3] = (0..6).map(|k| mate(20 + k, &format!("Member{}", k + 1), 50 + i64::from(k), 2 + i64::from(k), (1000, 1000))).collect();
        });
        crate::team::set_present(vec![1, 2, 11]);
        RaidWindow { open: true, marked: Some((1, 0)), sample: true, ..RaidWindow::default() }
    }

    pub fn show(&mut self, ctx: &egui::Context, palette: &Palette) {
        if std::mem::take(&mut self.sample) {
            self.bars.sample(ctx);
        }
        let want = self.bar.take();
        self.bars.show(ctx, palette, self.lock_bars, want);
        if !self.open {
            self.window = None;
            return;
        }
        if self.window.is_none() {
            let Some(mut w) = crate::gui::window::XmlWindow::load(ctx, "Raid", "Raid", "Raid.xml") else {
                self.open = false;
                return;
            };
            w.tree.measure = crate::gui::font::Measure { ctx: Some(ctx.clone()) };
            w.default_size = egui::vec2(560.0, 520.0);
            self.window = Some(w);
            self.shown = None;
        }
        let Some(w) = self.window.as_mut() else { return };
        let team = crate::team::with(|t| t.clone());
        let members = teams(&team);
        if self.shown.as_ref() != Some(&members) {
            let root = w.root;
            for (place, shown) in members.iter().enumerate() {
                fill_team(&mut w.tree, root, place + 1, shown);
            }
            w.tree.relayout = true;
            self.shown = Some(members);
        }
        // (the button as the original has it at opening and after each of its signals: in a team, not in a raid)
        let root = w.root;
        if let Some(id) = w.tree.find(root, "CreateRaid") {
            let enabled = !team.members.is_empty() && !team.in_raid();
            if w.tree.get(id).enabled != enabled {
                w.tree.get_mut(id).enabled = enabled;
            }
        }
        let marked = self.marked;
        let mut under = Under::default();
        let signals = w.show_with(ctx, palette, |ui, tree, root, response, behind| {
            let origin = response.rect.min;
            let rect = |name: &str| tree.find(root, name).map(|id| crate::gui::host::screen_rect(tree, id, origin));
            if let Some(r) = marked.and_then(|(t, p)| rect(&format!("t{}p{}_Line", t + 1, p + 1))) {
                ui.painter().set(behind, egui::Shape::rect_filled(r, 0.0, MARKED));
            }
            let Some(at) = ui.input(|i| i.pointer.interact_pos()).filter(|at| response.rect.contains(*at) && ui.ctx().layer_id_at(*at) == Some(ui.layer_id())) else { return };
            under.window = true;
            for t in 0..6 {
                if rect(&format!("team{}", t + 1)).is_some_and(|r| r.contains(at)) {
                    under.team = Some(t);
                    under.line = (0..6).find(|p| rect(&format!("t{}p{}_Line", t + 1, p + 1)).is_some_and(|r| r.contains(at))).map(|p| (t, p));
                }
            }
        });
        for (id, signal) in signals {
            if signal != crate::gui::host::Signal::Clicked {
                continue;
            }
            if let Some(command) = button(w.tree.get(id).name.as_str(), &team) {
                crate::net::raid_command(command, [(0, 0); 3]);
            }
        }
        self.open = w.open;
        self.mouse(ctx, &team, under);
        if let Some(chosen) = crate::chrome::menu(ctx, palette, "raid-member-menu", &mut self.popup) {
            match self.popup_for.get(chosen) {
                Some(Deed::Lead(who)) => crate::team::send(crate::team::Command::Lead(*who)),
                Some(Deed::Kick(who)) => crate::team::send(crate::team::Command::Kick(*who)),
                None => {}
            }
        }
        // (the carried name, held by its middle)
        if let Some(c) = &self.carried
            && let Some(at) = ctx.input(|i| i.pointer.latest_pos())
        {
            let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("raid-member-drag")));
            let r = egui::Rect::from_center_size(at, CARRIED);
            let font = crate::gui::font::Measure { ctx: Some(ctx.clone()) }.egui_font(crate::gui::font::FontId::NORMAL);
            painter.text(r.left_center() + egui::vec2(2.0, 0.0), egui::Align2::LEFT_CENTER, &c.name, font, egui::Color32::from_rgb(palette.text[0], palette.text[1], palette.text[2]));
        }
        if !self.open {
            (self.armed, self.carried) = (None, None);
        }
    }

    /// The mouse over the window this frame: FUN_10102740 (a press on a line), 0x1010222a (the release),
    /// FUN_101024b0 (the movement that starts a drag), FUN_10102e77 (a press on a team's box with a member
    /// carried) and the drag's release over the world, FUN_10102335.
    fn mouse(&mut self, ctx: &egui::Context, team: &crate::team::Team, under: Under) {
        let (left, right, other, up, at, escape) = ctx.input(|i| {
            (
                i.pointer.button_pressed(egui::PointerButton::Primary),
                i.pointer.button_pressed(egui::PointerButton::Secondary),
                i.pointer.button_pressed(egui::PointerButton::Middle),
                i.pointer.button_released(egui::PointerButton::Primary),
                i.pointer.interact_pos(),
                i.key_pressed(egui::Key::Escape),
            )
        });
        let Some(at) = at else { return };
        let pressed = left || right || other;
        // (the drop first: it is the team box's own press, whatever the button)
        if pressed && let Some(c) = self.carried.clone() {
            match under.team.map(|t| drop_on(team, &c, t)) {
                Some(Drop::Move(id, place)) => {
                    crate::net::raid_command(4, [(id, place), (0, 0), (0, 0)]);
                    self.carried = None;
                }
                Some(Drop::Full) => crate::chrome::alert(crate::gui::xml::ldb_named(110, "Feedback_TargetTeamFull", "That team is full.")),
                Some(Drop::Nothing) => {}
                None if !under.window => self.carried = None,
                None => {}
            }
        }
        if escape {
            self.carried = None;
        }
        if let Some(line) = under.line {
            if left {
                self.marked = Some(line);
                self.armed = Some((at, line));
            }
            if right {
                let entries = line_menu(team, line.0, line.1);
                if !entries.is_empty() {
                    self.popup_for = entries.iter().map(|e| e.1).collect();
                    let entries: Vec<(String, bool)> = entries.into_iter().map(|e| (e.0, true)).collect();
                    self.popup = Some(crate::chrome::menu_at(ctx, at, &entries));
                }
            }
        }
        if up {
            self.armed = None;
            // (let go over the world: the member's raid bar there; over a window the member stays carried)
            if let Some(c) = self.carried.take_if(|_| !ctx.is_pointer_over_egui()) {
                self.bar = Some((at, c.from, c.id));
            }
        }
        if let Some((from, line)) = self.armed
            && self.carried.is_none()
            && from.distance(at) >= DRAG_STARTS
        {
            if let Some(m) = team.in_raid().then(|| team.raid_team(line.0).get(line.1)).flatten() {
                self.carried = Some(Carried { id: m.id, name: m.name.clone(), from: line.0 });
            }
            self.armed = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `MAO_GAME`: the game's `Raid.xml` has the six teams' lines and the two buttons, and the lines fill.
    #[test]
    fn the_skin_has_the_raid_view() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let dir = std::path::Path::new(&game).join("cd_image/gui/Default");
        let (mut tree, root) = crate::gui::load_view(&[dir], "Raid.xml", "").unwrap();
        for name in ["CreateRaid", "ListLocks", "t1p1_Prof", "t1p1_Level", "t1p1_Name", "t6p6_Name"] {
            assert!(tree.find(root, name).is_some(), "{name}");
        }
        fill_team(&mut tree, root, 1, &[(7, "Nerfit".to_string(), 42, 6, true)]);
        let id = tree.find(root, "t1p1_Name").unwrap();
        assert!(tree.control::<crate::gui::controls::TextView>(id).unwrap().text.contains("Nerfit"));
        let id = tree.find(root, "t1p1_Prof").unwrap();
        assert_eq!(tree.control::<crate::gui::controls::BitmapView>(id).unwrap().bitmap, "GFX_GUI_ICON_PROFESSION_6");
    }

    /// Outside a raid no team is shown, in a team or not; in a raid the own team stands at its place and the
    /// others at theirs, the one leader marked. The buttons: the raid is asked for only by a team's leader, the
    /// locks by anyone.
    #[test]
    fn the_teams_show_only_in_a_raid() {
        use crate::team::{Mate, Team};
        let mate = |id: u32, name: &str| Mate { id, name: name.to_string(), level: 10, profession: 4, ..Mate::default() };
        let mut team = Team { own: 1, ..Team::default() };
        assert!(teams(&team).iter().all(Vec::is_empty));
        assert_eq!((button("CreateRaid", &team), button("ListLocks", &team), button("t1p1_Line", &team)), (None, Some(6), None));
        team.members = vec![mate(1, "Own"), mate(2, "Mate")];
        assert!(teams(&team).iter().all(Vec::is_empty));
        // (a member who was never named the leader asks for nothing; the leader does)
        assert_eq!(button("CreateRaid", &team), None);
        team.leader = Some(2);
        assert_eq!(button("CreateRaid", &team), None);
        team.leader = Some(1);
        assert_eq!(button("CreateRaid", &team), Some(1));
        team.raid = Some(2);
        team.others[0] = vec![mate(7, "Other")];
        let shown = teams(&team);
        assert_eq!(shown[2].iter().map(|m| (m.0, m.4)).collect::<Vec<_>>(), [(1, true), (2, false)]);
        assert_eq!(shown[0].iter().map(|m| (m.1.as_str(), m.4)).collect::<Vec<_>>(), [("Other", false)]);
        assert!(shown[1].is_empty() && shown[5].is_empty());
    }

    /// The line's menu is the leader's alone; the first team's lines have both entries, the others' only the
    /// second. The drop: the own team nothing, a full team the box, else the member's number and the place.
    #[test]
    fn the_menu_and_the_drop_are_the_originals() {
        use crate::team::{Mate, Team};
        let mate = |id: u32, name: &str| Mate { id, name: name.to_string(), level: 10, profession: 4, ..Mate::default() };
        let mut team = Team { own: 1, members: vec![mate(1, "Own"), mate(2, "Mate")], leader: Some(2), ..Team::default() };
        team.set_place(Some(0));
        team.others[3] = (10..16).map(|id| mate(id, "Far")).collect();
        team.others[1] = vec![mate(7, "Other")];
        assert!(line_menu(&team, 0, 1).is_empty());
        team.leader = Some(1);
        assert_eq!(line_menu(&team, 0, 1).iter().map(|e| e.1).collect::<Vec<_>>(), [Deed::Lead(2), Deed::Kick(2)]);
        assert_eq!(line_menu(&team, 1, 0).iter().map(|e| e.1).collect::<Vec<_>>(), [Deed::Kick(7)]);
        assert!(line_menu(&team, 1, 1).is_empty() && line_menu(&team, 2, 0).is_empty());
        assert!(line_menu(&team, 0, 1)[1].0.ends_with("Mate"));
        let carried = Carried { id: 2, name: "Mate".to_string(), from: 0 };
        assert_eq!((drop_on(&team, &carried, 0), drop_on(&team, &carried, 3), drop_on(&team, &carried, 1), drop_on(&team, &carried, 5)), (Drop::Nothing, Drop::Full, Drop::Move(2, 1), Drop::Move(2, 5)));
        assert_eq!(drop_on(&Team::default(), &carried, 2), Drop::Nothing);
    }

    #[test]
    fn professions_have_pictures() {
        assert_eq!(profession_picture(6), "GFX_GUI_ICON_PROFESSION_6");
        assert_eq!(profession_picture(0), "");
        assert_eq!(profession_picture(16), "");
    }
}
