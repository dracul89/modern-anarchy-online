//! GUI.dll's scripted menus: `ControlMenu_c` (FUN_10071d7d, FUN_10071a6e) holding `CCMenuEntry_c`s (FUN_100669b6), read
//! from the skin's `ActionMenu/*.xml` scripts, with their actions (FUN_100661a4, the factory FUN_1006539e).
//!
//! A script's root `<Menu>` holds `<Menu>` and `<MenuEntry>` elements (an `<ItemTemplate>` styles the special actions'
//! menus; not kept). Each entry is a distributed value named by its `name` (an `inventory_window` entry is that
//! window's open flag), shown with its `label` (markup), `tooltip` and `tooltip_body`, only when its `criteria` holds.
//! Its `button_mode` is `none`, `toggle` (drawn pressed while its value is true) or `button`; without one an entry with
//! actions and no other `invoke` is a toggle. A `<Menu>` entry opens a menu of its own: the entries of its `sub_script`
//! (`ActionMenu/<file>`), else of its own children.
//!
//! An entry's `<Actions event="on_activate, on_invoke ..." criteria="...">` run on those events (`on_activate`,
//! `on_deactivate`, `on_invoke`, `on_begin_drag`), when their criteria hold (`(%s) && (%s)` with the entry's own):
//! `<SetValue name=... value=.../>` sets a distributed value to the expression's value (true without one,
//! FUN_100655bf), `<CloseMenu/>` closes the open menus, `<RunChatScript value="/..."/>` runs a chat command
//! (FUN_10065798's signal). `ActionRunChatScript_c` (made by FUN_100656a4, with its `macro_name`) runs its line when
//! the entry is invoked, and when the entry begins a drag (`on_begin_drag`) makes a macro of it instead
//! ([`drag_macro`]).

use super::xml::Element;

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    SetValue { name: String, value: String },
    CloseMenu,
    /// A perk action used, by its template: an entry of the perk menu (`perk_entries`).
    UsePerk(u32),
    /// The line, and the `macro_name` a drag's macro is called by (empty without one).
    RunChatScript(String, String),
}

/// FUN_10065798 called for a drag (its second argument 1): an `ActionRunChatScript_c` with a line makes a macro of it,
/// called by its `macro_name`, else by the line without its first character (the slash); the signal (`GlobalSignals_c`
/// +0x1a0) is the one `/macro` raises. Nothing without a line.
pub fn drag_macro(value: &str, macro_name: &str) -> Option<(String, String)> {
    if value.is_empty() {
        return None;
    }
    let name = if macro_name.is_empty() { value.get(1..).unwrap_or("").to_string() } else { macro_name.to_string() };
    Some((name, value.to_string()))
}

/// One `<Actions>` block.
#[derive(Clone, Debug)]
pub struct Actions {
    pub events: Vec<String>,
    pub criteria: String,
    pub actions: Vec<Action>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    None,
    Toggle,
    Button,
}

#[derive(Clone, Debug)]
pub enum Sub {
    Script(String),
    Inline(Vec<Element>),
    /// The character's perk actions (`perk_entries`): a `<Menu>` whose `special_action_category` is
    /// `AM_CATEGORY_PERKS`, written empty for the game to fill (the game's own skin's "Perk Actions" in its command
    /// menu, the AOU skins' in their Other menu and their control center's perk button, `Menu_Perk.xml`).
    Perks,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub label: String,
    /// `bgicon`: the picture drawn in its button, under its label, which then shows only under the pointer (an
    /// `id:<GFX name>` expression, whose DynamicID names the skin's picture).
    pub icon: String,
    pub tooltip: String,
    pub tooltip_body: String,
    pub criteria: String,
    pub mode: Mode,
    pub actions: Vec<Actions>,
    /// A `<Menu>` entry's own menu.
    pub sub: Option<Sub>,
}

impl Entry {
    /// FUN_100669b6.
    pub fn from_element(e: &Element) -> Entry {
        let text = |n: &str| e.attribute(n).unwrap_or("").to_string();
        let actions = actions(e);
        let invoke = e.attribute("invoke").filter(|v| !v.eq_ignore_ascii_case("toggle")).unwrap_or("").to_string();
        let mode = match e.attribute("button_mode") {
            Some(m) if m.eq_ignore_ascii_case("none") => Mode::None,
            Some(m) if m.eq_ignore_ascii_case("toggle") => Mode::Toggle,
            Some(m) if m.eq_ignore_ascii_case("button") => Mode::Button,
            Some(_) => Mode::None,
            // (FUN_1006519f: it has actions; then a toggle unless it invokes something else)
            None if !actions.is_empty() && invoke.is_empty() => Mode::Toggle,
            None => Mode::None,
        };
        let sub = e.name.eq_ignore_ascii_case("menu").then(|| match e.attribute("sub_script") {
            Some(s) => Sub::Script(s.to_string()),
            None if is_perk_menu(e) => Sub::Perks,
            None => Sub::Inline(e.children.clone()),
        });
        Entry {
            name: text("name"),
            label: super::xml::ldb_text(&text("label")),
            icon: e.attribute("bgicon").map(|v| v.trim().strip_prefix("id:").unwrap_or(v.trim()).to_string()).unwrap_or_default(),
            tooltip: super::xml::ldb_text(&text("tooltip")),
            tooltip_body: super::xml::ldb_text(&text("tooltip_body")),
            criteria: text("criteria"),
            mode,
            actions,
            sub,
        }
    }

    /// The perk action a perk menu's entry uses (`perk_entries`), by its template.
    pub fn perk(&self) -> Option<u32> {
        self.actions.iter().flat_map(|a| &a.actions).find_map(|a| match a {
            Action::UsePerk(template) => Some(*template),
            _ => None,
        })
    }

    /// The actions for an event (lowercase), with each block's criteria.
    pub fn actions_for<'a>(&'a self, event: &'a str) -> impl Iterator<Item = &'a Actions> + 'a {
        self.actions.iter().filter(move |a| a.events.iter().any(|e| e == event))
    }
}

/// FUN_100661a4: an element's `<Actions>` blocks.
fn actions(e: &Element) -> Vec<Actions> {
    let mut out = Vec::new();
    for a in e.children.iter().filter(|c| c.name.eq_ignore_ascii_case("actions")) {
        let events: Vec<String> = a.attribute("event").unwrap_or("").split(',').map(|s| s.trim().to_ascii_lowercase()).filter(|s| matches!(s.as_str(), "on_activate" | "on_deactivate" | "on_invoke" | "on_begin_drag")).collect();
        if events.is_empty() {
            continue;
        }
        // (the factory FUN_1006539e, by the element's name in any case)
        let list = a
            .children
            .iter()
            .filter_map(|c| match c.name.to_ascii_lowercase().as_str() {
                "setvalue" => c.attribute("name").map(|n| Action::SetValue { name: n.to_string(), value: c.attribute("value").unwrap_or("").to_string() }),
                "closemenu" => Some(Action::CloseMenu),
                "runchatscript" => c.attribute("value").map(|v| Action::RunChatScript(v.to_string(), c.attribute("macro_name").unwrap_or("").to_string())),
                _ => None,
            })
            .collect();
        out.push(Actions { events, criteria: a.attribute("criteria").unwrap_or("").to_string(), actions: list });
    }
    out
}

/// FUN_10071a6e: the entries of a `<Menu>` element's children. This client's own entries follow the written
/// entries they are made from ([`own_entry`]): the mission tracker's a "Mission", the damage meter's a "Stats", the
/// implant designer's a "Skills".
pub fn entries(children: &[Element]) -> Vec<Entry> {
    let mut out = Vec::new();
    for entry in children.iter().filter(|c| c.name.eq_ignore_ascii_case("menu") || c.name.eq_ignore_ascii_case("menuentry")).map(Entry::from_element) {
        let own = own_entries(&entry);
        out.push(entry);
        out.extend(own);
    }
    out
}

/// The value of this client's own mission tracker window (`missionlog.rs`), as the menus' entries name theirs.
pub const TRACKER_WINDOW: &str = "mission_tracker_window";
/// The value of this client's own damage meter window (`damage.rs`).
pub const DAMAGE_WINDOW: &str = "damage_window";
/// The value of this client's own implant designer window (`implants.rs`).
pub const IMPLANT_WINDOW: &str = "implant_designer_window";
/// The value of this client's own healer window (`healer.rs`).
pub const HEALER_WINDOW: &str = "healer_window";
/// The value of this client's own buff watch window (`buffwatch.rs`).
pub const BUFF_WINDOW: &str = "buff_watch_window";

/// This client's own menu entries: the value of the written entry each follows, its own value, the word of that
/// entry's label that its own label stands in place of, its own label (and tip), and its tip's body.
const OWN_ENTRIES: &[(&str, &str, &str, &str, &str)] = &[
    ("mission_window", TRACKER_WINDOW, "Mission", "Mission Tracker", "Pick one of the missions you hold: its place goes to the map, and the window says its steps and what it pays."),
    ("stat_window", DAMAGE_WINDOW, "Stats", "Damage", "The damage meter: who did how much damage in your fights, to whom and with what."),
    ("skill_window", IMPLANT_WINDOW, "Skills", "Implant Designer", "Design a set of implants: the clusters for each place, what the set adds and asks of you, and the order to put it in."),
    ("raid_window", HEALER_WINDOW, "Raid", "Healer", "The health of your team and raid: click a member to heal them, right click for your second heal, and a button for your team heal."),
    ("raid_window", BUFF_WINDOW, "Raid", "Buffs", "The buff watch: the time left of the nano programs you chose to watch, and which members of your team lack one you can cast on them."),
];

/// Whether an entry is one of this client's own ([`own_entry`]).
pub fn is_own(e: &Entry) -> bool {
    OWN_ENTRIES.iter().any(|o| o.1 == e.name)
}

/// This client's own menu entry after a skin's (the user, 2026-11-25: "can we add a button for mission tracker";
/// 2026-11-26: "add a damage button to the UI"; 2026-11-28: "add a button for implant designer"; 2026-12-08: "add a
/// button for healer in teams menu"): where a skin's menu has the mission window, the stats window, the skills window
/// or the raid window as a written entry (the AOU skins' "Mission" and "Raid" in their Team menu, "Stats" in their
/// View menu and "Skills" in their Char menu; the game's own skin's "Stats" in its command menu, "Skills" in its
/// character menu and "Raid" in its team menu), an entry of this client's own follows it, made from that entry: its
/// label's word made the own one ("Mission Tracker", "Damage", "Implant Designer", "Healer") in the same look, its
/// actions turned to the own window's value.
/// An entry that is a picture in a row of pictures (the game's own skin's mission window) gets none. No skin file
/// is changed.
#[cfg(test)]
pub fn own_entry(written: &Entry) -> Option<Entry> {
    own_entries(written).into_iter().next()
}

/// Every entry of this client's own that follows a written one ([`own_entry`]: the Healer and the Buffs both follow
/// a "Raid"), in their order.
pub fn own_entries(written: &Entry) -> Vec<Entry> {
    OWN_ENTRIES.iter().filter(|o| o.0 == written.name).filter_map(|o| own_entry_of(written, o)).collect()
}

fn own_entry_of(written: &Entry, &(theirs, value, word, label, body): &(&str, &str, &str, &str, &str)) -> Option<Entry> {
    if !written.icon.is_empty() || written.sub.is_some() || written.label.is_empty() {
        return None;
    }
    let mut own = written.clone();
    own.name = value.to_string();
    own.label = if written.label.contains(word) { written.label.replacen(word, label, 1) } else { label.to_string() };
    own.tooltip = label.to_string();
    own.tooltip_body = body.to_string();
    for block in &mut own.actions {
        for action in &mut block.actions {
            if let Action::SetValue { name, value: to } = action {
                *name = name.replace(theirs, value);
                *to = to.replace(theirs, value);
            }
        }
    }
    Some(own)
}

/// A script (`ActionMenu/<file>` of the first skin folder that has it): its root `<Menu>`'s entries. A menu whose
/// `special_action_category` is `AM_CATEGORY_PERKS` (the AOU skins' `Menu_Perk.xml`, opened by their control
/// center's perk button, `CCPerkMenu.xml`) is written empty: the original fills it with the character's perk actions,
/// and so does this client (`perk_entries`). Until 2026-11-30 it opened empty.
pub fn load_script(dirs: &[std::path::PathBuf], file: &str) -> Vec<Entry> {
    let Some(text) = dirs.iter().find_map(|d| mao_formats::files::read(d.join("ActionMenu").join(file)).ok()) else { return Vec::new() };
    let doc = super::xml::parse(&String::from_utf8_lossy(&text));
    let Some(menu) = doc.iter().find(|e| e.name.eq_ignore_ascii_case("menu")) else { return Vec::new() };
    if is_perk_menu(menu) {
        return perk_entries(&crate::actions::perk_menu());
    }
    entries(&menu.children)
}

/// A `<Menu>` the game fills with the character's perk actions: its `special_action_category` is `AM_CATEGORY_PERKS`.
/// (The other categories, `AM_CATEGORY_ATTACK` and `AM_CATEGORY_NORMAL`, are not filled yet: their menus count no
/// items and stay hidden, `active_item_count`.)
fn is_perk_menu(e: &Element) -> bool {
    e.attribute("special_action_category").is_some_and(|c| c.eq_ignore_ascii_case("AM_CATEGORY_PERKS"))
}

/// `active_item_count`, which the skins' action menus are shown by (`criteria="active_item_count>0"`): how many
/// actions the game fills the entry's menu with. A perk menu counts the character's perk actions; any other entry
/// counts none.
pub fn active_item_count(entry: &Entry) -> i32 {
    match entry.sub {
        Some(Sub::Perks) => crate::actions::perk_menu().len() as i32,
        _ => 0,
    }
}

/// A `<Menu>` entry's own entries.
pub fn sub_entries(dirs: &[std::path::PathBuf], sub: &Sub) -> Vec<Entry> {
    match sub {
        Sub::Script(file) => load_script(dirs, file),
        Sub::Inline(children) => entries(children),
        Sub::Perks => perk_entries(&crate::actions::perk_menu()),
    }
}

/// The perk menu's entries: a perk action each (its template and its name, with the time left while its lock runs),
/// which a click uses and closes the menu; one line saying so when the character has none.
pub fn perk_entries(perks: &[(u32, String)]) -> Vec<Entry> {
    let entry = |label: &str, actions: Vec<Actions>| Entry {
        name: String::new(),
        label: label.to_string(),
        icon: String::new(),
        tooltip: String::new(),
        tooltip_body: String::new(),
        criteria: String::new(),
        mode: Mode::None,
        actions,
        sub: None,
    };
    if perks.is_empty() {
        return vec![entry("No perk actions", Vec::new())];
    }
    perks
        .iter()
        .map(|(template, name)| entry(name, vec![Actions { events: vec!["on_invoke".to_string()], criteria: String::new(), actions: vec![Action::CloseMenu, Action::UsePerk(*template)] }]))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A menu written for the game to fill with the perk actions (the game's own skin's "Perk Actions" in its command
    /// menu) lists them, each used by a click that also closes the menu, and says so when there are none; it counts
    /// them for its `active_item_count`, and a menu of another category counts none.
    #[test]
    fn the_perk_actions_menu_lists_the_perk_actions() {
        let doc = crate::gui::xml::parse(
            r#"<Menu>
	<Menu criteria="active_item_count&gt;0" label="Attack Actions" special_action_category="AM_CATEGORY_ATTACK" tooltip=""></Menu>
	<Menu criteria="active_item_count&gt;0" label="Perk Actions" special_action_category="AM_CATEGORY_PERKS" tooltip="Perk Attacks"></Menu>
</Menu>"#,
        );
        let list = entries(&doc[0].children);
        assert!(matches!(list[1].sub, Some(Sub::Perks)) && !matches!(list[0].sub, Some(Sub::Perks)));
        assert_eq!(active_item_count(&list[0]), 0);
        let perks = perk_entries(&[(0x374d7, "Quick Bash (12 s)".to_string()), (0x374d8, "Bring the Pain".to_string())]);
        assert_eq!(perks.iter().map(|e| e.label.as_str()).collect::<Vec<_>>(), ["Quick Bash (12 s)", "Bring the Pain"]);
        assert!(matches!(&perks[1].actions[0].actions[..], [Action::CloseMenu, Action::UsePerk(0x374d8)]));
        assert_eq!((perks[0].perk(), list[1].perk()), (Some(0x374d7), None));
        let none = perk_entries(&[]);
        assert!(none.len() == 1 && none[0].actions.is_empty());
    }

    /// The AOU skins' perk menu (`Menu_Perk.xml`, written empty with `special_action_category="AM_CATEGORY_PERKS"`) is
    /// filled with the perk actions.
    #[test]
    fn the_aou_perk_menu_lists_the_perk_actions() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/gui/AOU_Slim_CNI");
        let shown = load_script(&[dir], "Menu_Perk.xml");
        assert!(!shown.is_empty() && shown.iter().all(|e| e.sub.is_none()));
    }

    /// A written "Mission" entry is followed by this client's own for the mission tracker, which turns the tracker's
    /// value as the skin's entry turns the mission window's; a picture of an entry and any other entry get none.
    #[test]
    fn the_tracker_follows_a_written_mission_entry() {
        let doc = crate::gui::xml::parse(
            r#"<Menu>
	<MenuEntry label="&lt;font color=#FFBE96&gt;Mission&lt;/font&gt;" name="mission_window" tooltip="Missions">
		<Actions event="on_invoke"><CloseMenu/><SetValue name="mission_window" value="dvalue:mission_window==false"/></Actions>
	</MenuEntry>
	<MenuEntry label="Friends" name="friends_window"><Actions event="on_invoke"><SetValue name="friends_window" value="true"/></Actions></MenuEntry>
	<MenuEntry bgicon="id:GFX_GUI_CC_ICONS_MISSIONS" label="Mission" name="mission_window"><Actions event="on_invoke"><SetValue name="mission_window" value="true"/></Actions></MenuEntry>
</Menu>"#,
        );
        let list = entries(&doc[0].children);
        assert_eq!(list.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["mission_window", TRACKER_WINDOW, "friends_window", "mission_window"]);
        let own = &list[1];
        assert_eq!((own.label.as_str(), own.mode), ("<font color=#FFBE96>Mission Tracker</font>", Mode::Toggle));
        assert!(matches!(&own.actions[0].actions[..], [Action::CloseMenu, Action::SetValue { name, value }] if name == TRACKER_WINDOW && value == "dvalue:mission_tracker_window==false"));
        // (the skin's own entry is as it was)
        assert!(matches!(&list[0].actions[0].actions[1], Action::SetValue { name, value } if name == "mission_window" && value == "dvalue:mission_window==false"));
    }

    /// A written "Stats" entry is followed by this client's own for the damage meter: the AOU skins' in their View
    /// menu, and the game's own skin's in its command menu (a button, its label a text of the game's).
    #[test]
    fn the_damage_meter_follows_a_written_stats_entry() {
        let doc = crate::gui::xml::parse(
            r#"<Menu>
	<MenuEntry label="&lt;font color=#FFBE96&gt;Stats&lt;/font&gt;" name="stat_window" tooltip="Stats">
		<Actions event="on_invoke"><CloseMenu /><SetValue name="stat_window" value="dvalue:stat_window==false" /></Actions>
	</MenuEntry>
	<MenuEntry button_mode="button" label="Statistik" name="stat_window"><Actions event="on_invoke"><CloseMenu/><SetValue name="stat_window" value="dvalue:stat_window==false"/></Actions></MenuEntry>
	<MenuEntry bgicon="id:GFX_GUI_CC_ICONS_STATS" label="Stats" name="stat_window"/>
</Menu>"#,
        );
        let list = entries(&doc[0].children);
        assert_eq!(list.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["stat_window", DAMAGE_WINDOW, "stat_window", DAMAGE_WINDOW, "stat_window"]);
        let own = &list[1];
        assert_eq!((own.label.as_str(), own.tooltip.as_str(), own.mode), ("<font color=#FFBE96>Damage</font>", "Damage", Mode::Toggle));
        assert!(matches!(&own.actions[0].actions[..], [Action::CloseMenu, Action::SetValue { name, value }] if name == DAMAGE_WINDOW && value == "dvalue:damage_window==false"));
        // (a label without the word: the plain one; the button stays a button)
        assert_eq!((list[3].label.as_str(), list[3].mode), ("Damage", Mode::Button));
        // (the window the value means is the damage meter's)
        assert!(crate::gui::controlcenter::WINDOWS.contains(&(DAMAGE_WINDOW, "damage")));
        assert!(crate::extras::Extras::default().window("damage").is_some());
    }

    /// A written "Skills" entry is followed by this client's own for the implant designer: the AOU skins' in their
    /// Char menu, and the game's own skin's in its character menu, whose entry also shuts other windows as it
    /// opens (those actions stay as they are: they name other windows).
    #[test]
    fn the_implant_designer_follows_a_written_skills_entry() {
        let doc = crate::gui::xml::parse(
            r#"<Menu>
	<MenuEntry label="&lt;font color=#FFBE96&gt;Skills&lt;/font&gt;" name="skill_window" criteria="stat:side!=3" tooltip="Skills">
		<Actions event="on_invoke"><CloseMenu /><SetValue name="skill_window" value="dvalue:skill_window==false" /></Actions>
	</MenuEntry>
	<MenuEntry criteria="stat:side!=3" label="Skills" name="skill_window" tooltip="Skill Window">
		<Actions criteria="dvalue:AutoCloseWindows" event="on_activate"><SetValue name="perk_window" value="false"/><SetValue name="wear_window" value="false"/></Actions>
		<Actions event="on_invoke"><SetValue name="skill_window" value="dvalue:skill_window==false"/></Actions>
	</MenuEntry>
	<MenuEntry label="Perks" name="perk_window"/>
</Menu>"#,
        );
        let list = entries(&doc[0].children);
        assert_eq!(list.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["skill_window", IMPLANT_WINDOW, "skill_window", IMPLANT_WINDOW, "perk_window"]);
        let own = &list[1];
        assert_eq!((own.label.as_str(), own.tooltip.as_str(), own.mode), ("<font color=#FFBE96>Implant Designer</font>", "Implant Designer", Mode::Toggle));
        assert!(matches!(&own.actions[0].actions[..], [Action::CloseMenu, Action::SetValue { name, value }] if name == IMPLANT_WINDOW && value == "dvalue:implant_designer_window==false"));
        // (the skin's own entry is as it was, and the own one is shown to whom the skin's is)
        assert!(matches!(&list[0].actions[0].actions[1], Action::SetValue { name, value } if name == "skill_window" && value == "dvalue:skill_window==false"));
        assert_eq!(own.criteria, list[0].criteria);
        // (the game's own skin: the windows it shuts are still the others, its own value is the designer's)
        let own = &list[3];
        assert_eq!(own.label, "Implant Designer");
        assert!(matches!(&own.actions[0].actions[..], [Action::SetValue { name: a, .. }, Action::SetValue { name: b, .. }] if a == "perk_window" && b == "wear_window"));
        assert!(matches!(&own.actions[1].actions[..], [Action::SetValue { name, value }] if name == IMPLANT_WINDOW && value == "dvalue:implant_designer_window==false"));
        // (the window the value means is the designer's)
        assert!(crate::gui::controlcenter::WINDOWS.contains(&(IMPLANT_WINDOW, "implants")));
        assert!(crate::extras::Extras::default().window("implants").is_some());
    }

    /// The healer window's entry follows "Raid" in a Team menu: the AOU skins' with their actions turned to it, the
    /// game's own skin's (an entry without actions, toggled by its value) as it is.
    #[test]
    fn a_healer_entry_follows_raid() {
        let doc = crate::gui::xml::parse(
            r##"<Menu>
	<MenuEntry label="&lt;font color=#FFBE96&gt;Raid&lt;/font&gt;" name="raid_window" tooltip="#RaidWindow">
		<Actions event="on_invoke"><SetValue name="raid_window" value="dvalue:raid_window==false"/></Actions>
	</MenuEntry>
	<MenuEntry label="Raid" name="raid_window" tooltip="Raid"/>
	<MenuEntry label="Find Team" name="lft_window"/>
</Menu>"##,
        );
        let list = entries(&doc[0].children);
        // (and the buff watch's after it, 2026-12-25)
        assert_eq!(list.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["raid_window", HEALER_WINDOW, BUFF_WINDOW, "raid_window", HEALER_WINDOW, BUFF_WINDOW, "lft_window"]);
        assert_eq!((list[1].label.as_str(), list[1].tooltip.as_str()), ("<font color=#FFBE96>Healer</font>", "Healer"));
        assert!(matches!(&list[1].actions[0].actions[..], [Action::SetValue { name, value }] if name == HEALER_WINDOW && value == "dvalue:healer_window==false"));
        assert_eq!((list[2].label.as_str(), list[2].tooltip.as_str()), ("<font color=#FFBE96>Buffs</font>", "Buffs"));
        assert!(matches!(&list[2].actions[0].actions[..], [Action::SetValue { name, value }] if name == BUFF_WINDOW && value == "dvalue:buff_watch_window==false"));
        assert_eq!((list[4].label.as_str(), list[5].label.as_str()), ("Healer", "Buffs"));
        assert!(crate::gui::controlcenter::WINDOWS.contains(&(HEALER_WINDOW, "healer")));
        assert!(crate::gui::controlcenter::WINDOWS.contains(&(BUFF_WINDOW, "buffs")));
        assert!(crate::extras::Extras::default().window("healer").is_some());
        assert!(crate::extras::Extras::default().window("buffs").is_some());
    }

    #[test]
    fn reads_a_menu_script() {
        let doc = crate::gui::xml::parse(
            r#"<?xml version="1.0" ?><Menu>
	<Menu label="&lt;font color=#FFBE96&gt;View&lt;/font&gt;" name="char_menu" sub_script="Menu_Char.xml" tooltip="Char Menu">
		<Actions criteria="dvalue:AutoCloseWindows" event="on_activate">
			<SetValue name="aou_menu" value="false"/>
		</Actions>
	</Menu>
	<MenuEntry label="Inventory" name="inventory_window" criteria="stat:side!=3">
		<Actions event="on_invoke"><CloseMenu /><SetValue name="inventory_window" value="dvalue:inventory_window==false" /></Actions>
	</MenuEntry>
	<MenuEntry label="Daily Rewards" name="dailylogin_window"/>
	<MenuEntry label="Script"><Actions event="on_invoke"><RunChatScript value="/script aou_gui_slim"/></Actions></MenuEntry>
</Menu>"#,
        );
        let e = entries(&doc[0].children);
        assert_eq!(e.len(), 4);
        assert_eq!(e[0].label, "<font color=#FFBE96>View</font>");
        assert!(matches!(&e[0].sub, Some(Sub::Script(s)) if s == "Menu_Char.xml"));
        assert_eq!(e[0].actions_for("on_activate").count(), 1);
        assert_eq!(e[1].mode, Mode::Toggle);
        assert_eq!(e[1].actions_for("on_invoke").next().unwrap().actions[0], Action::CloseMenu);
        assert_eq!(e[2].mode, Mode::None);
        assert_eq!(e[3].actions[0].actions, vec![Action::RunChatScript("/script aou_gui_slim".into(), String::new())]);
    }

    /// FUN_10065798's drag: the macro is called by `macro_name`, else by the line without its slash; no line, no macro.
    #[test]
    fn a_dragged_chat_script_makes_a_macro() {
        assert_eq!(drag_macro("/bow", ""), Some(("bow".into(), "/bow".into())));
        assert_eq!(drag_macro("/script x", "Mine"), Some(("Mine".into(), "/script x".into())));
        assert_eq!(drag_macro("", "Mine"), None);
        let doc = crate::gui::xml::parse(r#"<Menu><MenuEntry label="Bow"><Actions event="on_invoke,on_begin_drag"><RunChatScript value="/bow" macro_name="Bow"/></Actions></MenuEntry></Menu>"#);
        let e = entries(&doc[0].children);
        assert_eq!(e[0].actions_for("on_begin_drag").next().unwrap().actions, vec![Action::RunChatScript("/bow".into(), "Bow".into())]);
    }
}
