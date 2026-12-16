//! The raid bars, GUI.dll's `RaidBarWindow_c` (FUN_1010141f) with its view `RaidBarView_c` (FUN_10101077, the skin's
//! `Views/RaidBar.xml`: the profession's picture `profession_icon`, a health bar `health_bar` and a thinner nano
//! bar `nano_bar`): a small window for one place of one of the raid's teams, kept by the module `RaidViewModule_c`
//! whether the raid window is open or not.
//!
//! As the original's:
//!
//! * **A bar is for a place, not a character**: the window's name is `RaidBarWindowt<team>p<slot>` (both from 0),
//!   and it shows whoever stands at that place of that team's list now.
//! * **Made by hand** by letting a member dragged out of the raid window go over the world (`raid.rs`,
//!   FUN_10102335), at that point; one already there is only brought inside the screen.
//! * **Made again** from what was kept (`RaidBarConfig`'s `t<team>p<slot>Enabled`, written as the window goes:
//!   true unless it was closed by its menu) when the raid is made, for the first team's members
//!   (`SlotRaidCreated` 0x10101afe), and as a member joins in a raid (`SlotTeamMemberJoined` 0x10101b3c), at the
//!   place it was last left (`CreateRaidBarIfNeeded` 0x1010199f).
//! * **Once a second** (the timer of FUN_10100cab): outside a raid, or with nobody at its place, the bar goes
//!   (and stays kept, so it comes back); a member the client has in its world is shown solid, with the health bar
//!   at health over its maximum, labelled with the name and with the health less its maximum (0 when whole, below
//!   0 when hurt), and the nano bar likewise; one it does not have is shown at three tenths, both bars empty,
//!   labelled with the name and "0".
//! * **A left press** makes the member the target, and holds the bar to be moved with the mouse unless the option
//!   `LockRaidBars` is set (FUN_101016aa, FUN_10100976); **a right press** offers the text 10000 "Close", after
//!   which the bar is kept as not wanted.
//!
//! Not as the original: the health and nano are what the server tells of the member (`team.rs`, as the team and
//! healer windows show them), where the original asks the character in its world (`N3Msg_GetSkill`); and a bar kept
//! as wanted comes back whenever its place is filled anew, logging into a raid included (the original's module
//! has no slot for the lists that come with the world).

use std::collections::BTreeMap;

use crate::gui::view::{Id, Tree};
use crate::theme::Palette;

/// The window's name (`"RaidBarWindowt%dp%d"`).
pub fn name(team: usize, slot: usize) -> String {
    format!("RaidBarWindowt{team}p{slot}")
}

/// Where a bar's being wanted is kept (`RaidBarConfig`'s bool `"t%dp%dEnabled"`).
fn kept_key(team: usize, slot: usize) -> String {
    format!("RaidBarConfig.t{team}p{slot}Enabled")
}

fn wanted(team: usize, slot: usize) -> bool {
    crate::layout::tab(&kept_key(team, slot)) == Some(1)
}

/// How a member is shown (FUN_10100cab): the health bar's right label, the two bars' values and how solid the
/// window is. `here`: the client has the character in its world.
pub fn shown(m: &crate::team::Mate, here: bool) -> (String, f32, f32, f32) {
    if !here {
        return ("0".to_string(), 0.0, 0.0, 0.3);
    }
    let share = |(now, max): (i64, i64)| if max != 0 { now as f32 / max as f32 } else { 0.0 };
    ((m.health.0 - m.health.1).to_string(), share(m.health), share(m.nano), 1.0)
}

/// The places filled anew since `before` (each team's members' numbers by place): a member not in the raid's
/// lists before, or every member of the first team when there was no raid before (`SlotRaidCreated`,
/// `SlotTeamMemberJoined`).
pub fn filled(before: Option<&[Vec<u32>; 6]>, now: &[Vec<u32>; 6]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for (t, list) in now.iter().enumerate() {
        for (k, id) in list.iter().enumerate() {
            let new = match before {
                None => t == 0,
                Some(before) => !before.iter().flatten().any(|b| b == id),
            };
            if new {
                out.push((t, k));
            }
        }
    }
    out
}

struct Bar {
    tree: Tree,
    root: Id,
    at: egui::Pos2,
    /// Held by the mouse since a left press: the pointer's place less the bar's.
    held: Option<egui::Vec2>,
    updated: Option<std::time::Instant>,
    level: f32,
    profession: i64,
}

#[derive(Default)]
pub struct RaidBars {
    bars: BTreeMap<(usize, usize), Bar>,
    before: Option<[Vec<u32>; 6]>,
    popup: Option<crate::gui::popup::PopupMenu>,
    popup_for: Option<(usize, usize)>,
}

impl RaidBars {
    fn make(&mut self, ctx: &egui::Context, team: usize, slot: usize, at: Option<egui::Pos2>) {
        if self.bars.contains_key(&(team, slot)) {
            return;
        }
        let dirs: Vec<std::path::PathBuf> = crate::skin::skin(ctx).map(|s| s.dirs().into_iter().map(|d| d.to_path_buf()).collect()).unwrap_or_default();
        let Some((mut tree, root)) = crate::gui::load_view(&dirs, "RaidBar.xml", "") else { return };
        tree.measure = crate::gui::font::Measure { ctx: Some(ctx.clone()) };
        // (a bar made again stands where it was left; one never placed, in the middle: `MoveToCenter`)
        let at = at.or_else(|| crate::layout::spot(&name(team, slot))).unwrap_or_else(|| ctx.content_rect().center() - egui::vec2(60.0, 12.0));
        self.bars.insert((team, slot), Bar { tree, root, at, held: None, updated: None, level: 1.0, profession: -1 });
        crate::layout::set_tab(&kept_key(team, slot), 1);
    }

    /// The bars this frame. `locked`: the option `LockRaidBars`; `want`: a member let go over the world
    /// (`RaidWindow::bar`: where, the team's place, the member).
    pub fn show(&mut self, ctx: &egui::Context, palette: &Palette, locked: bool, want: Option<(egui::Pos2, usize, u32)>) {
        let team = crate::team::with(|t| t.clone());
        if !team.in_raid() {
            // (FUN_10100cab: outside a raid every bar closes itself, kept as it was)
            self.bars.clear();
            self.before = None;
            return;
        }
        let now: [Vec<u32>; 6] = std::array::from_fn(|t| team.raid_team(t).iter().map(|m| m.id).collect());
        for (t, k) in filled(self.before.as_ref(), &now) {
            if wanted(t, k) {
                self.make(ctx, t, k, None);
            }
        }
        self.before = Some(now.clone());
        if let Some((at, t, id)) = want
            && let Some(k) = now.get(t).and_then(|l| l.iter().position(|m| *m == id))
        {
            self.make(ctx, t, k, Some(at));
        }
        // (nobody at its place any more: gone, and kept)
        self.bars.retain(|(t, k), _| *k < now[*t].len());
        let skin = crate::skin::skin(ctx);
        let screen = ctx.content_rect();
        let (pressed_left, pressed_right, down, pointer) = ctx.input(|i| (i.pointer.button_pressed(egui::PointerButton::Primary), i.pointer.button_pressed(egui::PointerButton::Secondary), i.pointer.primary_down(), i.pointer.interact_pos()));
        let mut select = None;
        for (&(t, k), bar) in self.bars.iter_mut() {
            let m = &team.raid_team(t)[k];
            if bar.updated.is_none_or(|u| u.elapsed() >= std::time::Duration::from_secs(1)) {
                bar.updated = Some(std::time::Instant::now());
                let (label, health, nano, level) = shown(m, m.id == team.own || crate::team::present(m.id));
                bar.level = level;
                if let Some(id) = bar.tree.find(bar.root, "health_bar")
                    && let Some(b) = bar.tree.control_mut::<crate::gui::powerbar::PowerBar>(id)
                {
                    b.set_value(health);
                    b.labels = crate::gui::powerbar::Labels::Ends(m.name.clone(), label);
                }
                if let Some(id) = bar.tree.find(bar.root, "nano_bar") {
                    crate::gui::powerbar::set_value(&mut bar.tree, id, nano);
                }
                if bar.profession != m.profession {
                    bar.profession = m.profession;
                    if let Some(id) = bar.tree.find(bar.root, "profession_icon")
                        && let Some(v) = bar.tree.control_mut::<crate::gui::controls::BitmapView>(id)
                    {
                        v.bitmap = crate::raid::profession_picture(m.profession);
                    }
                    bar.tree.relayout = true;
                }
            }
            // (held by the mouse: `Window::MoveBy`, then `MoveInsideScreen`)
            if !down {
                if bar.held.take().is_some() {
                    crate::layout::place(&name(t, k), bar.at);
                }
            } else if let (Some(grip), Some(p)) = (bar.held, pointer)
                && !locked
            {
                bar.at = p - grip;
            }
            let size = crate::gui::host::preferred_pixels(&bar.tree, bar.root, false);
            bar.at = egui::pos2(bar.at.x.min(screen.max.x - size.x).max(screen.min.x), bar.at.y.min(screen.max.y - size.y).max(screen.min.y));
            let (tree, root, level) = (&mut bar.tree, bar.root, bar.level);
            let area = egui::Area::new(egui::Id::unique(name(t, k))).fixed_pos(bar.at).order(egui::Order::Middle).show(ctx, |ui| {
                ui.set_opacity(level);
                let fill = egui::Color32::from_rgba_unmultiplied(palette.panel[0], palette.panel[1], palette.panel[2], 160);
                egui::Frame::NONE.fill(fill).inner_margin(2.0).show(ui, |ui| {
                    ui.set_min_size(size);
                    ui.set_max_size(size);
                    crate::gui::host::show(ui, tree, root, skin.as_deref(), palette);
                });
            });
            let over = pointer.is_some_and(|p| area.response.rect.contains(p) && ctx.layer_id_at(p) == Some(area.response.layer_id));
            if over && pressed_left {
                select = Some(m.id);
                bar.held = pointer.map(|p| p - bar.at);
            }
            if over && pressed_right && let Some(p) = pointer {
                self.popup = Some(crate::chrome::menu_at(ctx, p, &[(crate::gui::xml::ldb_named(10000, "Close", "Close"), true)]));
                self.popup_for = Some((t, k));
            }
        }
        if let Some(id) = select {
            crate::team::send(crate::team::Command::Select(id));
        }
        if crate::chrome::menu(ctx, palette, "raid-bar-menu", &mut self.popup) == Some(0)
            && let Some((t, k)) = self.popup_for.take()
        {
            // (closed by its menu: kept as not wanted)
            self.bars.remove(&(t, k));
            crate::layout::set_tab(&kept_key(t, k), 0);
        }
    }

    /// For the pictures (`MAO_UI_PREVIEW=raid`): a bar for each of the first team's first three places.
    pub fn sample(&mut self, ctx: &egui::Context) {
        for k in 0..3 {
            self.make(ctx, 0, k, Some(egui::pos2(40.0, 120.0 + 40.0 * k as f32)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The label is the health less its maximum; a member not in the client's world has empty bars, "0" and
    /// three tenths.
    #[test]
    fn a_member_is_shown_as_the_timer_does() {
        let m = crate::team::Mate { id: 2, name: "Mate".into(), health: (150, 200), nano: (30, 60), ..Default::default() };
        assert_eq!(shown(&m, true), ("-50".to_string(), 0.75, 0.5, 1.0));
        assert_eq!(shown(&m, false), ("0".to_string(), 0.0, 0.0, 0.3));
        let whole = crate::team::Mate { health: (200, 200), ..m.clone() };
        assert_eq!(shown(&whole, true).0, "0");
        // (nothing told of it yet: no division by nothing)
        assert_eq!(shown(&crate::team::Mate::default(), true), ("0".to_string(), 0.0, 0.0, 1.0));
    }

    /// A raid made: the first team's places. After that only the places of members new to the raid.
    #[test]
    fn places_filled_anew() {
        let now: [Vec<u32>; 6] = [vec![1, 2], vec![7], vec![], vec![], vec![], vec![]];
        assert_eq!(filled(None, &now), [(0, 0), (0, 1)]);
        assert!(filled(Some(&now), &now).is_empty());
        let mut later = now.clone();
        later[1].push(8);
        later[0].remove(0);
        // (2 moved up a place: not new)
        assert_eq!(filled(Some(&now), &later), [(1, 1)]);
        assert_eq!((name(0, 3), kept_key(5, 2)), ("RaidBarWindowt0p3".to_string(), "RaidBarConfig.t5p2Enabled".to_string()));
    }

    /// `MAO_GAME`: the skin's view has the picture and the two bars.
    #[test]
    fn the_skin_has_the_raid_bar() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let dir = std::path::Path::new(&game).join("cd_image/gui/Default");
        let (tree, root) = crate::gui::load_view(&[dir], "RaidBar.xml", "").unwrap();
        for name in ["profession_icon", "health_bar", "nano_bar"] {
            assert!(tree.find(root, name).is_some(), "{name}");
        }
        let id = tree.find(root, "health_bar").unwrap();
        assert!(tree.control::<crate::gui::powerbar::PowerBar>(id).is_some());
    }
}
