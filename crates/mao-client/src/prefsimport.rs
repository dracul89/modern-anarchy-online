//! Bringing a player's preferences over from the original client (`mao-client prefs-import [folder]`, and Import on
//! the launcher's settings page). The original keeps them in its `Prefs` folders, `%LOCALAPPDATA%/Funcom/Anarchy
//! Online/<install hash>/<install>/Prefs` (`aoprefs.rs`, `charprefs.rs`): the install's `Prefs.xml`, an account's
//! `<account>/Prefs.xml`, and a character's `<account>/Char<id>/` (its `Prefs.xml`, its docks, rollup area, chat
//! windows and shortcut bars). The `scripts` folder is beside `Prefs`.
//!
//! An import, from that folder or one the player names (a copy from another computer, a backup, an install's or a
//! `Prefs` folder itself):
//!
//! - copies each `Prefs` folder found (its preference files, not the web browser's cache) and the `scripts` beside it
//!   into `original/<install hash>/<install>/` beside `mao.ini`, where the client looks first for the original's files
//!   (`aoprefs::prefs_roots`): the window places, docks, rollup area, chat windows, keys and scripts are read from there
//!   whether or not the original is still installed on this computer;
//! - takes the option values (`<Value>`s): the account's into the shared `prefs.xml`, each character's into its own
//!   `chars/<id>/prefs.xml`, over what this client had for the same names (where a character or an account turns up in
//!   more than one folder, the file written last);
//! - for each character found, drops this client's own window places, sizes, docks, rollup area and chat windows
//!   ([`TAKEN_OVER`]), so that the original's are used again, and marks the character's folder ([`MARK`]) so that
//!   those files are not copied in from the shared ones on its next start (`charprefs::seed_in`).
//!
//! - takes the settings of the `.cfg` files too ([`cfg_values`]): the account's `Login.cfg` (the camera, the effects,
//!   the world's details, names over heads ...) into the shared `prefs.xml`, each character's `Char.cfg` into its own;
//!   the fixed keys (`Login.cfg`'s `KEY_` lines) are read at the game's start, as the other keys (`keybindings.rs`);
//! - takes the install's chat font, chat filter and sound switch (its own `Prefs.xml`), the macros of every character
//!   (merged into this client's `TextMacro.bin`, one list for all), and for each character its shortcut bars' contents
//!   (`Containers/ShortcutBar_<n>.xml`, into `shortcutbars.ini`), its ignore list (`IgnoreList.bin`, into this
//!   client's one list for all the characters, `ignorelist.rs`), the tips it
//!   switched off (`DisabledTipsMap.xml`), the planet map's zoom and where the items stand in its inventory
//!   (`Inventory.xml`'s cells, into `places.ini`). Not taken: the cells of the bank and the backpacks (the original
//!   numbers their items otherwise, and how is not known here), shortcuts to an item carried or worn (the original
//!   keeps them by the slot, not the item), the chat windows' typed lines.
//!
//! Every file of this client's that the import changes or drops is copied first into `backup-<date and time>/`
//! beside `mao.ini`, at the same place under it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The files of a character's own here that the original's take over: dropped by an import.
pub const TAKEN_OVER: &[&str] = &["layout.ini", "sizes.ini", "docks.ini", "rollup.ini", "chatwindows.ini"];

/// The file that marks a character's folder as imported from the original: [`TAKEN_OVER`] is not seeded into it.
pub const MARK: &str = "from-original.txt";

/// The folder beside `mao.ini` the original's `Prefs` folders are copied into.
pub const FOLDER: &str = "original";

/// What an import did.
#[derive(Debug, Default, PartialEq)]
pub struct Report {
    /// The `Prefs` folders found and copied, and where to.
    pub copied: Vec<(PathBuf, PathBuf)>,
    /// The account whose values were taken (the `Prefs.xml` written last), and how many.
    pub account: Option<(String, usize)>,
    /// The characters found, and how many of their values were taken.
    pub characters: Vec<(u32, usize)>,
    /// The folder this client's files were copied into before they were changed, if any were.
    pub backup: Option<PathBuf>,
    /// What else was taken (macros, shortcut bars, ignore lists ...), a line each.
    pub notes: Vec<String>,
}

impl Report {
    /// The report in a few lines, for the command line and the launcher.
    pub fn text(&self) -> String {
        let mut lines = Vec::new();
        for (from, to) in &self.copied {
            lines.push(format!("Copied {} to {}", from.display(), to.display()));
        }
        match &self.account {
            Some((name, n)) => lines.push(format!("Account settings: {n} from {name}")),
            None => lines.push("Account settings: none found".to_string()),
        }
        if self.characters.is_empty() {
            lines.push("Characters: none found".to_string());
        } else {
            let shown = 8;
            let mut list: Vec<String> = self.characters.iter().take(shown).map(|(id, _)| id.to_string()).collect();
            if self.characters.len() > shown {
                list.push(format!("and {} more", self.characters.len() - shown));
            }
            let values: usize = self.characters.iter().map(|c| c.1).sum();
            lines.push(format!(
                "Characters: {} ({}), {values} settings; their window places, docks and chat windows are the original's again",
                self.characters.len(),
                list.join(", ")
            ));
        }
        lines.extend(self.notes.iter().cloned());
        if let Some(dir) = &self.backup {
            lines.push(format!("This client's earlier files were kept in {}", dir.display()));
        }
        lines.join("\n")
    }
}

/// The original's own folder of `Prefs` folders on this computer, `%LOCALAPPDATA%/Funcom/Anarchy Online`.
pub fn default_source() -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")?;
    Some(Path::new(&local).join("Funcom").join("Anarchy Online")).filter(|p| p.is_dir())
}

fn named(path: &Path, name: &str) -> bool {
    path.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(name))
}

fn subfolders(dir: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir).map(|entries| entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect()).unwrap_or_default();
    found.sort();
    found
}

/// The character folders of a `Prefs` folder: `<account>/Char<id>` (and `derived/Char<id>`).
fn character_folders(prefs: &Path) -> Vec<(u32, PathBuf)> {
    let mut found = Vec::new();
    for user in subfolders(prefs) {
        for dir in subfolders(&user) {
            let name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if let Some(id) = name.strip_prefix("Char").and_then(|n| n.parse::<u32>().ok()) {
                found.push((id, dir));
            }
        }
    }
    found
}

/// Whether a folder is an original's `Prefs` folder: its `Prefs.xml`, or an account's or a character's folder in it.
fn is_prefs(dir: &Path) -> bool {
    dir.join("Prefs.xml").is_file() || !character_folders(dir).is_empty()
}

/// A `Prefs` folder under another name, a copy the player kept (a backup unpacked from a `.zip`): known by its
/// account folders' `Char<id>` folders (`Prefs.xml` alone is in every account's folder too).
fn is_renamed_prefs(dir: &Path) -> bool {
    !named(dir, "Prefs") && !character_folders(dir).is_empty()
}

/// The `Prefs` folders in `source` (itself one, or an install's, an install hash's or the Funcom folder: down to three
/// levels), each with the two folder names above it that name it under [`FOLDER`]. A copy under another name
/// ([`is_renamed_prefs`]) is named by its own folder's name.
pub fn find(source: &Path) -> Vec<(PathBuf, [String; 2])> {
    let label = |prefs: &Path| -> [String; 2] {
        if is_renamed_prefs(prefs) {
            let own = prefs.file_name().map(|n| clean(&n.to_string_lossy())).filter(|s| !s.is_empty());
            return ["imported".to_string(), own.unwrap_or_else(|| "Anarchy Online".to_string())];
        }
        let above: Vec<String> = prefs.ancestors().skip(1).take(2).map(|p| p.file_name().map(|n| clean(&n.to_string_lossy())).unwrap_or_default()).collect();
        let pick = |k: usize, or: &str| above.get(k).filter(|s| !s.is_empty()).cloned().unwrap_or_else(|| or.to_string());
        [pick(1, "imported"), pick(0, "Anarchy Online")]
    };
    if (named(source, "Prefs") && is_prefs(source)) || is_renamed_prefs(source) {
        return vec![(source.to_path_buf(), label(source))];
    }
    let mut found = Vec::new();
    let mut level = vec![source.to_path_buf()];
    for _ in 0..3 {
        let mut next = Vec::new();
        for dir in level {
            for sub in subfolders(&dir) {
                if (named(&sub, "Prefs") && is_prefs(&sub)) || is_renamed_prefs(&sub) {
                    found.push((sub.clone(), label(&sub)));
                } else if !named(&sub, "Prefs") {
                    next.push(sub);
                }
            }
        }
        level = next;
    }
    found
}

/// A folder name as it can be written anywhere.
fn clean(name: &str) -> String {
    name.chars().map(|c| if c.is_alphanumeric() || " -_.".contains(c) { c } else { '_' }).collect::<String>().trim_matches(['.', ' ']).to_string()
}

/// The files of a `Prefs` folder that are preferences: not the chat windows' logs (`Log.txt`, megabytes), nor the web
/// browser's folder (its cache).
fn wanted(path: &Path) -> bool {
    let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    matches!(ext.as_str(), "xml" | "cfg" | "bin" | "ini")
}

/// Copies `from` into `to`, the files `keep` allows (and, when `deep`, the folders but `Browser`), keeping their
/// times. Returns the number of files copied.
fn copy_tree(from: &Path, to: &Path, keep: &dyn Fn(&Path) -> bool, deep: bool) -> std::io::Result<usize> {
    std::fs::create_dir_all(to)?;
    let mut n = 0;
    for e in std::fs::read_dir(from)?.flatten() {
        let path = e.path();
        let target = to.join(e.file_name());
        if path.is_dir() {
            if deep && !named(&path, "Browser") {
                n += copy_tree(&path, &target, keep, deep)?;
            }
        } else if keep(&path) && std::fs::metadata(&path).is_ok_and(|m| m.len() <= 4 << 20) {
            std::fs::copy(&path, &target)?;
            n += 1;
        }
    }
    Ok(n)
}

/// The script files: those at the top of `scripts` (the original reads no deeper; a script's limit is 4096 bytes, and a
/// bigger one is copied so that it is refused as the original refuses it, up to 64 KB).
fn script(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.len() <= 64 << 10)
}

/// The `<Value name=.. value=..>`s of a preferences file's root, in order (the `<Archive>`s are left out).
pub fn values(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for root in crate::gui::xml::parse(text) {
        for e in root.children.iter().filter(|e| e.name == "Value") {
            if let (Some(name), Some(value)) = (e.attribute("name"), e.attribute("value")) {
                out.push((name.to_string(), value.to_string()));
            }
        }
    }
    out
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('\'', "&apos;")
}

/// `values` over the file's own (same names replaced, the others kept), written as this client writes `prefs.xml`.
pub fn merged(own: &str, values: &[(String, String)]) -> String {
    let mut all: Vec<(String, String)> = self::values(own);
    for (name, value) in values {
        match all.iter_mut().find(|(n, _)| n == name) {
            Some(slot) => slot.1 = value.clone(),
            None => all.push((name.clone(), value.clone())),
        }
    }
    let lines: String = all.iter().map(|(name, value)| format!("    <Value name=\"{}\" value='{}' />\n", escape(name).replace('"', "&quot;"), escape(value))).collect();
    format!("<Root>\n{lines}</Root>\n")
}

fn written(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).ok()?.modified().ok()
}

/// The newest of each: the account `Prefs.xml` written last, and each character's best by `aoprefs::rank` (the copy
/// its windows were laid out in, then the newest), the copy the client reads its layout from too.
fn newest(roots: &[PathBuf]) -> (Option<(String, PathBuf)>, BTreeMap<u32, PathBuf>) {
    let mut account: Option<(SystemTime, String, PathBuf)> = None;
    let mut characters: BTreeMap<u32, ((bool, Option<SystemTime>), PathBuf)> = BTreeMap::new();
    for root in roots {
        for user in subfolders(root) {
            let file = user.join("Prefs.xml");
            let name = user.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if name != "derived"
                && let Some(t) = written(&file)
                && account.as_ref().is_none_or(|(at, _, _)| t > *at)
            {
                account = Some((t, name, file));
            }
        }
        // (a character is a folder with its `Prefs.xml`: some accounts hold `Char0`/`Char1` with only macros in them)
        for (id, dir) in character_folders(root) {
            let file = dir.join("Prefs.xml");
            let rank = crate::aoprefs::rank(&dir);
            if file.is_file() && characters.get(&id).is_none_or(|(at, _)| rank > *at) {
                characters.insert(id, (rank, file));
            }
        }
    }
    (account.map(|(_, name, file)| (name, file)), characters.into_iter().map(|(id, (_, file))| (id, file)).collect())
}

/// Copies a file of this client's into the backup folder (made on first use) before it is changed or dropped.
struct Backup {
    base: PathBuf,
    dir: PathBuf,
    used: bool,
}

impl Backup {
    fn keep(&mut self, file: &Path) -> std::io::Result<()> {
        if !file.is_file() {
            return Ok(());
        }
        let rel = file.strip_prefix(&self.base).unwrap_or(file);
        let target = self.dir.join(rel);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(file, target)?;
        self.used = true;
        Ok(())
    }
}

fn stamp() -> String {
    let now = time::OffsetDateTime::now_local().unwrap_or_else(|_| time::OffsetDateTime::now_utc());
    format!("{:04}-{:02}-{:02}_{:02}{:02}{:02}", now.year(), u8::from(now.month()), now.day(), now.hour(), now.minute(), now.second())
}

/// The values of the install's own `Prefs.xml` (its `MainPrefs.xml` ones) that are taken: the chat's font and filter
/// switch, the sound's switch. (Its display's are this computer's, and the rest the launcher's.)
pub const INSTALL_VALUES: &[&str] = &["ChatFontName", "ChatFontSize", "ChatFontStyle", "ChatFilterEnabled", "SoundOnOff"];

/// The settings of an original's `.cfg` file (`Login.cfg`, the account's; `Char.cfg`, a character's: `name value` a
/// line, GUI.dll's `IndependentPrefs_t`) that this client knows ([`crate::gui::dvalue::INDEPENDENT_PREFS`]); not the
/// fixed keys (`KEY_...`: `keybindings.rs`), nor the original's own bookkeeping (its first start, the character
/// creation's last picks, the build menu's place).
pub fn cfg_values(text: &str) -> Vec<(String, String)> {
    let taken = |name: &str| crate::gui::dvalue::INDEPENDENT_PREFS.iter().any(|p| p.0 == name) && !matches!(name, "IsFirstTime" | "WasCharacterCreated") && !name.starts_with("CCSelected") && !name.starts_with("BuildMenu");
    text.lines()
        .filter_map(|line| {
            let (name, value) = line.trim().split_once(char::is_whitespace)?;
            taken(name).then(|| (name.to_string(), value.trim().to_string()))
        })
        .collect()
}

/// The two numbers of a value such as `Identity(57008,49573)` or `IPoint(3,0)`.
fn pair(value: &str) -> Option<(i64, i64)> {
    let inner = value.split_once('(')?.1.strip_suffix(')')?;
    let (a, b) = inner.split_once(',')?;
    Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
}

fn root(text: &str) -> Option<crate::gui::xml::Element> {
    crate::gui::xml::parse(text).into_iter().next()
}

/// The child of an archive by its kind and name.
fn child<'a>(e: &'a crate::gui::xml::Element, kind: &str, name: &str) -> Option<&'a crate::gui::xml::Element> {
    e.children.iter().find(|c| c.name == kind && c.attribute("name") == Some(name))
}

/// An archive's `position_map` (a shortcut bar's) or `item_position_map` (a container's): each identity, and the cell
/// it stands in (`IPoint(column, row)`).
fn position_map(archive: &crate::gui::xml::Element, name: &str) -> Vec<((u32, u32), (usize, usize))> {
    let Some(map) = child(archive, "Archive", name) else { return Vec::new() };
    let values = |array: &str| -> Vec<Option<(i64, i64)>> { child(map, "Array", array).map(|a| a.children.iter().map(|c| c.attribute("value").and_then(pair)).collect()).unwrap_or_default() };
    values("item_id")
        .into_iter()
        .zip(values("item_pos"))
        .filter_map(|(id, pos)| {
            let ((kind, instance), (x, y)) = (id?, pos?);
            Some(((u32::try_from(kind).ok()?, u32::try_from(instance).ok()?), (usize::try_from(x).ok()?, usize::try_from(y).ok()?)))
        })
        .collect()
}

/// The names of an original's `IgnoreList.bin` (`IgnoreSystem_t`): 0xbeef, a version and a count, then for each a
/// character's number and its name ended by a zero byte; the numbers big-endian.
pub fn ignore_list(bytes: &[u8]) -> Vec<String> {
    if bytes.get(0..4) != Some(&[0, 0, 0xbe, 0xef]) {
        return Vec::new();
    }
    let Some(count) = bytes.get(8..12).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]])) else { return Vec::new() };
    let (mut out, mut at) = (Vec::new(), 12);
    for _ in 0..count.min(10_000) {
        at += 4;
        let Some(end) = bytes.get(at..).and_then(|rest| rest.iter().position(|b| *b == 0)) else { break };
        let name = String::from_utf8_lossy(&bytes[at..at + end]).trim().to_string();
        if !name.is_empty() {
            out.push(name);
        }
        at += end + 1;
    }
    out
}

/// The tips an original's `DisabledTipsMap.xml` switched off (their ids: an event and a file, as `tips.rs` keys them).
pub fn disabled_tips(text: &str) -> Vec<String> {
    root(text).map(|r| r.children.iter().filter(|c| c.name == "DisabledTip").filter_map(|c| c.attribute("tip_id").map(str::to_string)).collect()).unwrap_or_default()
}

/// The planet map's zoom level a character's `Prefs.xml` keeps (`PlanetMapViewConfig`'s `ZoomLev`).
pub fn planet_zoom(text: &str) -> Option<usize> {
    let r = root(text)?;
    child(child(&r, "Archive", "PlanetMapViewConfig")?, "Int32", "ZoomLev")?.attribute("value")?.parse().ok()
}

/// The chat filter's rules in the install's `Prefs.xml` (the `ChatFilterRules` archive: a text under each number).
pub fn filter_rules(text: &str) -> Vec<String> {
    let Some(r) = root(text) else { return Vec::new() };
    let Some(rules) = child(&r, "Archive", "ChatFilterRules") else { return Vec::new() };
    rules.children.iter().filter_map(|c| c.attribute("value")).map(|v| v.trim().trim_matches('"').to_string()).filter(|v| !v.is_empty()).collect()
}

/// The cells of the items in a character's inventory (`Containers/Inventory.xml`'s `item_position_map`: the items
/// by their places, `Identity(104, place)`, as the server and this client number them).
pub fn inventory_cells(text: &str) -> crate::places::Cells {
    root(text).map(|r| position_map(&r, "item_position_map").into_iter().filter(|((kind, _), _)| *kind == 104).map(|((_, place), cell)| (place, cell)).collect()).unwrap_or_default()
}

/// A character's shortcut bars from its `Containers/ShortcutBar_<n>.xml` (n from 0): each bar's page shown, upright or
/// not, whether it is the primary, and its shortcuts by their cells (`IPoint(slot, page)`): the special actions and
/// perks (`Identity(0xdeb0, template)`), the nano programs (0xcf1b) and the macros (0xc789, by their numbers here:
/// `macro_of`). The places stay the original's frames (`aoprefs.rs`). None without a bar's file; with the bars, how many
/// shortcuts were taken and how many left out (an item carried or worn: the original keeps it by its slot).
pub fn shortcut_bars(dir: &Path, macro_of: &dyn Fn(i32) -> Option<(i32, String)>, name_of: &dyn Fn(u32, u32) -> String) -> Option<(crate::shortcutbar::ShortcutBars, usize, usize)> {
    use crate::hotbar::Action;
    use crate::shortcutbar::{BARS, PAGES, SLOTS};
    let mut bars = crate::shortcutbar::ShortcutBars::default();
    let (mut found, mut taken, mut left) = (false, 0, 0);
    for n in 0..BARS {
        let Ok(bytes) = std::fs::read(dir.join("Containers").join(format!("ShortcutBar_{n}.xml"))) else { continue };
        let Some(r) = root(&String::from_utf8_lossy(&bytes)) else { continue };
        found = true;
        let int = |name: &str| child(&r, "Int32", name).and_then(|e| e.attribute("value")).and_then(|v| v.parse::<i64>().ok());
        let bar = &mut bars.bars[n];
        bar.page = int("selected_bar").and_then(|p| usize::try_from(p).ok()).filter(|p| *p < PAGES).unwrap_or(0);
        bar.vertical = int("bar_orientation").is_some_and(|o| o != 0);
        if child(&r, "Bool", "IsPrimary").and_then(|e| e.attribute("value")) == Some("true") {
            bars.primary = n;
        }
        for ((kind, id), (slot, page)) in position_map(&r, "position_map") {
            if slot >= SLOTS || page >= PAGES {
                continue;
            }
            let action = match kind {
                0xdeb0 => Some(Action::Special { id, name: name_of(mao_formats::item::TEMPLATE, id), icon: None }),
                crate::gui::iteminfo::NANO_IDENTITY => Some(Action::Nano { id, name: name_of(0xfde85, id), icon: None }),
                crate::macros::TYPE => i32::try_from(id).ok().and_then(macro_of).map(|(id, name)| Action::Macro { id, name }),
                _ => None,
            };
            match action {
                Some(action) => {
                    bar.cells[slot + SLOTS * page] = Some(action);
                    taken += 1;
                }
                None => left += 1,
            }
        }
    }
    found.then_some((bars, taken, left))
}

/// Imports the original's preferences from `source` into the settings beside `settings` (`mao.ini`'s path).
pub fn import(source: &Path, settings: &Path) -> Result<Report, String> {
    // (the settings as they were, in the automatic backups too: `settingsfolder.rs`)
    if let Err(e) = crate::settingsfolder::auto_backup("before-import", false) {
        return Err(format!("No backup of the settings could be made first: {e}"));
    }
    // (the game's database names the shortcuts taken over)
    let game = crate::settings::Settings::load().game_dir;
    import_at(source, settings, &stamp(), (!game.is_empty()).then(|| Path::new(&game)))
}

/// [`import`], the backup folder named by `stamp`; `game` the game's folder, whose database names the shortcuts.
pub fn import_at(source: &Path, settings: &Path, stamp: &str, game: Option<&Path>) -> Result<Report, String> {
    if !source.is_dir() {
        return Err(format!("{} is not a folder", source.display()));
    }
    let found = find(source);
    if found.is_empty() {
        return Err(format!("No preferences of the original client in {} (a Prefs folder with Prefs.xml, or account and Char folders)", source.display()));
    }
    let base = settings.parent().map(Path::to_path_buf).unwrap_or_default();
    let mut backup = Backup { base: base.clone(), dir: base.join(format!("backup-{stamp}")), used: false };
    let mut report = Report::default();
    // (the copies, each in place of an earlier import of the same install: a stale file of that one is not read)
    let mut copies = Vec::new();
    for (prefs, [install_hash, install]) in &found {
        let to = base.join(FOLDER).join(install_hash).join(install);
        let staging = base.join(FOLDER).join(format!(".{install_hash}-{install}.new"));
        let _ = std::fs::remove_dir_all(&staging);
        copy_tree(prefs, &staging.join("Prefs"), &wanted, true).map_err(|e| format!("copying {}: {e}", prefs.display()))?;
        if let Some(scripts) = prefs.parent().map(|p| p.join("scripts")).filter(|p| p.is_dir()) {
            copy_tree(&scripts, &staging.join("scripts"), &script, false).map_err(|e| format!("copying {}: {e}", scripts.display()))?;
        }
        if to.exists() {
            std::fs::remove_dir_all(&to).map_err(|e| format!("replacing {}: {e}", to.display()))?;
        }
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::rename(&staging, &to).map_err(|e| format!("{}: {e}", to.display()))?;
        report.copied.push((prefs.clone(), to.clone()));
        copies.push(to.join("Prefs"));
    }
    let (account, characters) = newest(&copies);
    let read = |file: &Path| std::fs::read(file).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    // (the account's values: its `Prefs.xml`'s and its `Login.cfg`'s; and the install's chat font, filter and sound)
    let mut shared_values = Vec::new();
    if let Some((name, file)) = &account {
        shared_values = values(&read(file));
        shared_values.extend(cfg_values(&read(&file.with_file_name("Login.cfg"))));
        report.account = Some((name.clone(), shared_values.len()));
    }
    let install = copies.iter().map(|c| c.join("Prefs.xml")).filter(|f| f.is_file()).max_by_key(|f| written(f));
    if let Some(install) = install {
        let text = read(&install);
        shared_values.extend(values(&text).into_iter().filter(|(n, _)| INSTALL_VALUES.contains(&n.as_str())));
        let rules = filter_rules(&text);
        if !rules.is_empty() {
            let path = settings.with_file_name("chatfilter.ini");
            let mut filter = std::fs::read_to_string(&path).map(|t| crate::chatfilter::Filter::from_text(&t)).unwrap_or_default();
            let new: Vec<String> = rules.into_iter().filter(|r| !filter.rules.iter().any(|(_, own)| own == r)).collect();
            if !new.is_empty() {
                backup.keep(&path).map_err(|e| e.to_string())?;
                for rule in &new {
                    filter.add(rule);
                }
                filter.enabled = values(&text).iter().any(|(n, v)| n == "ChatFilterEnabled" && v.trim_matches('"') == "true");
                std::fs::write(&path, filter.to_text()).map_err(|e| format!("{}: {e}", path.display()))?;
                report.notes.push(format!("Chat filter: {} rules", new.len()));
            }
        }
    }
    if !shared_values.is_empty() {
        let shared = settings.with_file_name("prefs.xml");
        backup.keep(&shared).map_err(|e| e.to_string())?;
        std::fs::write(&shared, merged(&read(&shared), &shared_values)).map_err(|e| format!("{}: {e}", shared.display()))?;
    }
    // (the macros: every character's into this client's one list, the same ones once; each character's numbers to
    // the list's, for its shortcut bars)
    let macro_file = settings.with_file_name("TextMacro.bin");
    let mut macros = std::fs::read(&macro_file).map(|b| crate::macros::Macros::from_bytes(&b)).unwrap_or_default();
    let macros_before = macros.clone();
    let mut numbers: BTreeMap<u32, BTreeMap<i32, i32>> = BTreeMap::new();
    for (id, file) in &characters {
        let Some(dir) = file.parent() else { continue };
        let Ok(bytes) = std::fs::read(dir.join("TextMacro.bin")) else { continue };
        let theirs = crate::macros::Macros::from_bytes(&bytes);
        let map = numbers.entry(*id).or_default();
        for (n, m) in theirs.iter() {
            let same = macros.iter().find(|(_, own)| own.name == m.name && own.command == m.command).map(|(k, _)| k);
            let k = match same {
                Some(k) => k,
                None => macros.create(&m.name, &m.command, if macros.get(n).is_none() { n } else { 0 }),
            };
            map.insert(n, k);
        }
    }
    if macros != macros_before {
        backup.keep(&macro_file).map_err(|e| e.to_string())?;
        std::fs::write(&macro_file, macros.to_bytes()).map_err(|e| format!("{}: {e}", macro_file.display()))?;
        report.notes.push(format!("Macros: {} added, {} in all", macros.len() - macros_before.len(), macros.len()));
    }
    // (the names of the shortcuts' actions and nano programs, from the game's database when it is there)
    let db = game.and_then(|g| mao_formats::resource::ResourceDatabase::open_game(g).ok());
    let name_of = |kind: u32, id: u32| -> String { db.as_ref().and_then(|db| db.get(mao_formats::resource::Id { kind, instance: id }).ok().flatten()).as_deref().and_then(mao_formats::item::Item::parse).map(|i| i.name).unwrap_or_default() };
    let places_file = settings.with_file_name("places.ini");
    let mut places = std::fs::read_to_string(&places_file).map(|t| crate::places::parse(&t)).unwrap_or_default();
    let places_before = places.clone();
    let (mut barred, mut shortcuts, mut left_out, mut ignored, mut tips, mut zooms) = (0, 0, 0, 0, 0, 0);
    for (id, file) in characters {
        let own = crate::charprefs::dir_in(settings, id);
        std::fs::create_dir_all(&own).map_err(|e| format!("{}: {e}", own.display()))?;
        let dir = file.parent().map(Path::to_path_buf).unwrap_or_default();
        let prefs_text = read(&file);
        let mut taken = values(&prefs_text);
        taken.extend(cfg_values(&read(&dir.join("Char.cfg"))));
        let prefs = own.join("prefs.xml");
        if !taken.is_empty() {
            backup.keep(&prefs).map_err(|e| e.to_string())?;
            std::fs::write(&prefs, merged(&read(&prefs), &taken)).map_err(|e| format!("{}: {e}", prefs.display()))?;
        }
        // (its shortcut bars, in place of this client's)
        let map = numbers.get(&id);
        let macro_of = |n: i32| -> Option<(i32, String)> {
            let k = map.and_then(|m| m.get(&n)).copied()?;
            Some((k, macros.get(k)?.name.clone()))
        };
        if let Some((bars, n, left)) = shortcut_bars(&dir, &macro_of, &name_of) {
            let path = own.join("shortcutbars.ini");
            backup.keep(&path).map_err(|e| e.to_string())?;
            std::fs::write(&path, crate::shortcutbar::to_text(&bars)).map_err(|e| format!("{}: {e}", path.display()))?;
            (barred, shortcuts, left_out) = (barred + 1, shortcuts + n, left_out + left);
        }
        // (its ignore list and the tips it switched off, added to this client's)
        let names = std::fs::read(dir.join("IgnoreList.bin")).map(|b| ignore_list(&b)).unwrap_or_default();
        if !names.is_empty() {
            // (this client's list is one for all the characters, `ignorelist.rs`: every character's names go into it)
            let path = crate::ignorelist::file_in(settings);
            let mut list = crate::ignorelist::names(&read(&path));
            let before = list.len();
            list.extend(names.iter().map(|n| n.to_lowercase()));
            if list.len() > before {
                backup.keep(&path).map_err(|e| e.to_string())?;
                std::fs::write(&path, crate::ignorelist::text(&list)).map_err(|e| format!("{}: {e}", path.display()))?;
                ignored += list.len() - before;
            }
        }
        let off = disabled_tips(&read(&dir.join("DisabledTipsMap.xml")));
        if !off.is_empty() {
            let path = own.join("tips.ini");
            let text = read(&path);
            let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
            let mut added = 0;
            for tip in off {
                let line = format!("disabled={tip}");
                if !lines.contains(&line) {
                    lines.push(line);
                    added += 1;
                }
            }
            if added > 0 {
                backup.keep(&path).map_err(|e| e.to_string())?;
                std::fs::write(&path, lines.iter().map(|l| format!("{l}\n")).collect::<String>()).map_err(|e| format!("{}: {e}", path.display()))?;
                tips += added;
            }
        }
        // (the planet map's zoom, kept with the windows' tabs; the inventory's cells)
        if let Some(level) = planet_zoom(&prefs_text) {
            let path = own.join("tabs.ini");
            let mut tabs = crate::layout::parse_tabs(&read(&path));
            if tabs.get("PlanetMapZoomLev") != Some(&level) {
                backup.keep(&path).map_err(|e| e.to_string())?;
                tabs.insert("PlanetMapZoomLev".to_string(), level);
                std::fs::write(&path, crate::layout::render_tabs(&tabs)).map_err(|e| format!("{}: {e}", path.display()))?;
                zooms += 1;
            }
        }
        let cells = inventory_cells(&read(&dir.join("Containers").join("Inventory.xml")));
        if !cells.is_empty() {
            places.insert((id, crate::places::INVENTORY), cells);
        }
        for name in TAKEN_OVER {
            let path = own.join(name);
            if path.exists() {
                backup.keep(&path).map_err(|e| e.to_string())?;
                std::fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            }
        }
        std::fs::write(own.join(MARK), format!("Imported from the original client's preferences ({}) on {stamp}.\n", file.display())).map_err(|e| e.to_string())?;
        report.characters.push((id, taken.len()));
    }
    if places != places_before {
        backup.keep(&places_file).map_err(|e| e.to_string())?;
        std::fs::write(&places_file, crate::places::render(&places)).map_err(|e| format!("{}: {e}", places_file.display()))?;
        let characters = places.keys().filter(|(_, key)| *key == crate::places::INVENTORY).filter(|k| places_before.get(*k) != places.get(*k)).count();
        report.notes.push(format!("Inventory item places: {characters} characters"));
    }
    if barred > 0 {
        report.notes.push(format!(
            "Shortcut bars: {barred} characters, {shortcuts} shortcuts{}",
            if left_out > 0 { format!(" ({left_out} items carried or worn left out: the original keeps them by their slot)") } else { String::new() }
        ));
    }
    if ignored > 0 {
        report.notes.push(format!("Ignore lists: {ignored} names"));
    }
    if tips > 0 {
        report.notes.push(format!("Tips switched off: {tips}"));
    }
    if zooms > 0 {
        report.notes.push(format!("Planet map zoom: {zooms} characters"));
    }
    report.backup = backup.used.then_some(backup.dir);
    Ok(report)
}

/// The `Prefs` folders of earlier imports beside `settings`: `original/<install hash>/<install>/Prefs`.
pub fn imported_roots(settings: &Path) -> Vec<PathBuf> {
    let base = settings.with_file_name(FOLDER);
    subfolders(&base).iter().filter(|p| !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'))).flat_map(|h| subfolders(h)).map(|install| install.join("Prefs")).filter(|p| p.is_dir()).collect()
}

/// `mao-client prefs-import [folder]`: the original's folder on this computer when none is named.
pub fn run(args: &[String]) -> Result<(), String> {
    let source = match args.first() {
        Some(folder) => PathBuf::from(folder),
        None => default_source().ok_or("The original client's preferences folder (%LOCALAPPDATA%\\Funcom\\Anarchy Online) is not on this computer: name the folder to import from")?,
    };
    let report = import(&source, &crate::settings::Settings::path())?;
    println!("{}", report.text());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn temp(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("mao-prefsimport-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    /// The original's folder as it is on a player's computer: an install hash, an install, its Prefs and scripts.
    fn original(root: &Path) -> PathBuf {
        let funcom = root.join("Funcom").join("Anarchy Online");
        let prefs = funcom.join("17d207a6").join("Anarchy Online").join("Prefs");
        write(&prefs.join("Prefs.xml"), "<Root>\n<Value name=\"DisplayWidth\" value=\"5120\" />\n</Root>\n");
        write(&prefs.join("acct").join("Prefs.xml"), "<Root>\n<Value name=\"MouseSensitivity\" value=\"0.700000\" />\n<Archive name=\"X\" code=\"0\"><Int32 name=\"V\" value=\"1\" /></Archive>\n</Root>\n");
        write(&prefs.join("acct").join("Login.cfg"), "x");
        write(&prefs.join("acct").join("Char42").join("Prefs.xml"), "<Root>\n<Value name=\"NumHotbars\" value=\"3\" />\n<Value name=\"ChatName\" value='&quot;a &amp; b&quot;' />\n</Root>\n");
        write(&prefs.join("acct").join("Char42").join("DockAreas").join("DockArea0.xml"), "<Root/>");
        write(&prefs.join("acct").join("Char42").join("Chat").join("Windows").join("Window1").join("Log.txt"), "a chat log");
        write(&prefs.join("acct").join("Char0").join("TextMacro.bin"), "m");
        write(&prefs.join("Browser").join("cache.xml"), "big");
        write(&prefs.parent().unwrap().join("scripts").join("buffs"), "/s hi\n");
        write(&prefs.parent().unwrap().join("scripts").join("custom_maps").join("map.aa"), "x");
        funcom
    }

    /// Found from the Funcom folder, an install's folder or the Prefs folder itself, named the same each way.
    #[test]
    fn the_prefs_folders_are_found_from_any_level() {
        let root = temp("find");
        let funcom = original(&root);
        let prefs = funcom.join("17d207a6").join("Anarchy Online").join("Prefs");
        let label = ["17d207a6".to_string(), "Anarchy Online".to_string()];
        for from in [funcom.clone(), funcom.join("17d207a6"), funcom.join("17d207a6").join("Anarchy Online"), prefs.clone()] {
            assert_eq!(find(&from), vec![(prefs.clone(), label.clone())], "from {}", from.display());
        }
        assert!(find(&root.join("nothing")).is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A backup of the Prefs folder under another name (unpacked from a `.zip`) is found from itself and from the
    /// folder it was unpacked into, named by its own name; an account's folder alone is not one.
    #[test]
    fn a_renamed_prefs_backup_is_found() {
        let root = temp("renamed");
        let funcom = original(&root);
        let backup = root.join("unpacked").join("Anarchy Online Prefs");
        copy_tree(&funcom.join("17d207a6").join("Anarchy Online").join("Prefs"), &backup, &|_| true, true).unwrap();
        let label = ["imported".to_string(), "Anarchy Online Prefs".to_string()];
        for from in [backup.clone(), root.join("unpacked")] {
            assert_eq!(find(&from), vec![(backup.clone(), label.clone())], "from {}", from.display());
        }
        assert!(find(&backup.join("acct")).is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The values are taken over this client's of the same name, the others kept, and read back as written.
    #[test]
    fn values_are_merged_over_the_clients_own() {
        let own = "<Root>\n    <Value name=\"NumHotbars\" value='1' />\n    <Value name=\"Kept\" value='5' />\n</Root>\n";
        let text = merged(own, &[("NumHotbars".into(), "3".into()), ("ChatName".into(), "\"a & b's\"".into())]);
        assert_eq!(values(&text), [("NumHotbars".to_string(), "3".to_string()), ("Kept".into(), "5".into()), ("ChatName".into(), "\"a & b's\"".into())]);
    }

    /// An import copies the preferences (not the browser's cache) and the scripts, takes the account's and the
    /// character's values, drops the character's own window places (kept in the backup) and marks its folder.
    #[test]
    fn an_import_takes_the_originals_settings() {
        let root = temp("import");
        let funcom = original(&root);
        let settings = root.join("conf").join("mao.ini");
        write(&settings, "");
        write(&settings.with_file_name("prefs.xml"), "<Root>\n    <Value name=\"MusicVolume\" value='0.5' />\n</Root>\n");
        let own = crate::charprefs::dir_in(&settings, 42);
        write(&own.join("layout.ini"), "Skills 10 20\n");
        write(&own.join("hotbar.ini"), "kept\n");
        let report = import_at(&funcom, &settings, "test", None).unwrap();
        let copy = root.join("conf").join(FOLDER).join("17d207a6").join("Anarchy Online");
        assert_eq!(report.copied, vec![(funcom.join("17d207a6").join("Anarchy Online").join("Prefs"), copy.clone())]);
        assert!(copy.join("Prefs").join("acct").join("Char42").join("DockAreas").join("DockArea0.xml").is_file());
        assert!(copy.join("Prefs").join("acct").join("Login.cfg").is_file());
        assert!(!copy.join("Prefs").join("Browser").exists());
        assert!(!copy.join("Prefs").join("acct").join("Char42").join("Chat").join("Windows").join("Window1").join("Log.txt").exists());
        assert_eq!(std::fs::read_to_string(copy.join("scripts").join("buffs")).unwrap(), "/s hi\n");
        assert!(!copy.join("scripts").join("custom_maps").exists());
        assert_eq!(imported_roots(&settings), vec![copy.join("Prefs")]);
        assert_eq!(report.account, Some(("acct".to_string(), 1)));
        assert_eq!(values(&std::fs::read_to_string(settings.with_file_name("prefs.xml")).unwrap()), [("MusicVolume".to_string(), "0.5".to_string()), ("MouseSensitivity".into(), "0.700000".into())]);
        assert_eq!(report.characters, vec![(42, 2)]);
        assert_eq!(values(&std::fs::read_to_string(own.join("prefs.xml")).unwrap()), [("NumHotbars".to_string(), "3".to_string()), ("ChatName".into(), "\"a & b\"".into())]);
        assert!(!own.join("layout.ini").exists());
        assert!(own.join("hotbar.ini").is_file());
        assert!(own.join(MARK).is_file());
        let kept = root.join("conf").join("backup-test");
        assert_eq!(report.backup, Some(kept.clone()));
        assert_eq!(std::fs::read_to_string(kept.join("chars").join("42").join("layout.ini")).unwrap(), "Skills 10 20\n");
        assert!(kept.join("prefs.xml").is_file());
        // (a second import of the same install replaces the first copy)
        std::fs::remove_file(funcom.join("17d207a6").join("Anarchy Online").join("scripts").join("buffs")).unwrap();
        import_at(&funcom, &settings, "test2", None).unwrap();
        assert!(!copy.join("scripts").join("buffs").exists());
        // (and the marked character's next start seeds none of the original's files from the shared ones)
        write(&settings.with_file_name("layout.ini"), "Skills 1 2\n");
        assert!(!crate::charprefs::seed_in(&settings, 42, crate::charprefs::FILES).contains(&"layout.ini".to_string()));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The other files: the `.cfg` settings this client knows (not the fixed keys, nor the bookkeeping), an ignore list,
    /// the tips switched off, the planet map's zoom, the inventory's cells and a chat filter's rules.
    #[test]
    fn the_other_files_are_read() {
        let login = "3rdPersonCamera 1\nUseNoBobCamera 1\nIsFirstTime 0\nCCSelectedName \"Bob\"\nAspectRation 1.777\nKEY_NEXT_HOSTILE_TARGET 15\nViewDistance 0.500000\n";
        assert_eq!(cfg_values(login), [("3rdPersonCamera".to_string(), "1".to_string()), ("UseNoBobCamera".into(), "1".into()), ("ViewDistance".into(), "0.500000".into())]);
        let mut bytes = vec![0, 0, 0xbe, 0xef, 0, 0, 0, 1, 0, 0, 0, 2];
        for name in ["Lesamert", "Tawn54"] {
            bytes.extend_from_slice(&[0x77, 0x30, 0x04, 0x76]);
            bytes.extend_from_slice(name.as_bytes());
            bytes.push(0);
        }
        assert_eq!(ignore_list(&bytes), ["Lesamert", "Tawn54"]);
        assert!(ignore_list(b"junk").is_empty());
        assert_eq!(disabled_tips("<root>\n    <DisabledTip tip_id=\"OnSelectingPlayer\" />\n</root>\n"), ["OnSelectingPlayer"]);
        assert_eq!(planet_zoom("<Root>\n<Archive name=\"PlanetMapViewConfig\" code=\"0\">\n<Int32 name=\"ZoomLev\" value=\"2\" />\n</Archive>\n</Root>\n"), Some(2));
        let inventory = "<Archive code=\"0\">\n<Archive code=\"0\" name=\"item_position_map\">\n<Array name=\"item_id\">\n<Identity value=\"Identity(104,64)\" />\n<Identity value=\"Identity(104,70)\" />\n<Identity value=\"Identity(105,98)\" />\n</Array>\n<Array name=\"item_pos\">\n<IPoint value=\"IPoint(0,0)\" />\n<IPoint value=\"IPoint(3,1)\" />\n<IPoint value=\"IPoint(1,1)\" />\n</Array>\n</Archive>\n</Archive>\n";
        assert_eq!(inventory_cells(inventory), [(64, (0, 0)), (70, (3, 1))].into_iter().collect());
        assert_eq!(filter_rules("<Root>\n<Archive name=\"ChatFilterRules\" code=\"0\">\n<String name=\"0\" value='&quot;gold&quot;' />\n</Archive>\n</Root>\n"), ["gold"]);
        let fixed = crate::keybindings::fixed_changed("KEY_NEXT_HOSTILE_TARGET 15\nKEY_COMMAND_CAMERA_RESET 76\nKEY_TOGGLE_CONTROL_CENTER 1\n");
        assert_eq!(fixed.len(), 1);
        assert_eq!(fixed[0].0, crate::settings::Action::CameraReset);
        assert_eq!(fixed[0].1, vec![crate::settings::parse_binding("Numpad6").unwrap()]);
    }

    /// An import with every kind of file: the `.cfg` values merged, the macros merged (the same one once, a taken
    /// number moved), the shortcut bars written with the macros' new numbers, the ignore list, tips, zoom and cells.
    #[test]
    fn an_import_takes_bars_macros_and_lists() {
        let root = temp("rest");
        let funcom = original(&root);
        let prefs = funcom.join("17d207a6").join("Anarchy Online").join("Prefs");
        let char42 = prefs.join("acct").join("Char42");
        write(&prefs.join("acct").join("Login.cfg"), "UseNoBobCamera 1\nIsFirstTime 0\nKEY_NEXT_HOSTILE_TARGET 15\n");
        write(&char42.join("Char.cfg"), "FadeCharacter 0\nBuildMenuX 10\n");
        write(&prefs.join("Prefs.xml"), "<Root>\n<Value name=\"DisplayWidth\" value=\"5120\" />\n<Value name=\"ChatFontSize\" value=\"140\" />\n<Value name=\"ChatFilterEnabled\" value=\"true\" />\n<Archive name=\"ChatFilterRules\" code=\"0\">\n<String name=\"0\" value='&quot;gold&quot;' />\n</Archive>\n</Root>\n");
        let mut theirs = crate::macros::Macros::default();
        theirs.create("Follow", "/follow", 1);
        theirs.create("Hi", "/s hi", 2);
        write(&char42.join("TextMacro.bin"), "");
        std::fs::write(char42.join("TextMacro.bin"), theirs.to_bytes()).unwrap();
        write(&char42.join("Containers").join("ShortcutBar_0.xml"), "<Archive code=\"0\">\n<Bool name=\"IsPrimary\" value=\"true\" />\n<Archive code=\"0\" name=\"position_map\">\n<Array name=\"item_id\">\n<Identity value=\"Identity(57008,49573)\" />\n<Identity value=\"Identity(51081,2)\" />\n<Identity value=\"Identity(53019,95000)\" />\n<Identity value=\"Identity(104,81)\" />\n</Array>\n<Array name=\"item_pos\">\n<IPoint value=\"IPoint(0,0)\" />\n<IPoint value=\"IPoint(3,0)\" />\n<IPoint value=\"IPoint(1,2)\" />\n<IPoint value=\"IPoint(7,0)\" />\n</Array>\n</Archive>\n<Int32 name=\"selected_bar\" value=\"2\" />\n<Int32 name=\"bar_orientation\" value=\"1\" />\n</Archive>\n");
        let settings = root.join("conf").join("mao.ini");
        write(&settings, "");
        // (this client's own: a macro under number 2 already, the same Follow as theirs, a name on the ignore list)
        let mut mine = crate::macros::Macros::default();
        mine.create("Follow", "/follow", 1);
        mine.create("Mine", "/s mine", 2);
        write(&settings.with_file_name("TextMacro.bin"), "");
        std::fs::write(settings.with_file_name("TextMacro.bin"), mine.to_bytes()).unwrap();
        let own = crate::charprefs::dir_in(&settings, 42);
        write(&settings.with_file_name("ignore.ini"), "someone\n");
        let mut bytes = vec![0, 0, 0xbe, 0xef, 0, 0, 0, 1, 0, 0, 0, 1, 1, 2, 3, 4];
        bytes.extend_from_slice(b"Tawn54\0");
        std::fs::write(char42.join("IgnoreList.bin"), bytes).unwrap();
        write(&char42.join("DisabledTipsMap.xml"), "<root>\n<DisabledTip tip_id=\"OnSelectingPlayer\" />\n</root>\n");
        write(&char42.join("Prefs.xml"), "<Root>\n<Value name=\"NumHotbars\" value=\"3\" />\n<Archive name=\"PlanetMapViewConfig\" code=\"0\">\n<Int32 name=\"ZoomLev\" value=\"2\" />\n</Archive>\n</Root>\n");
        write(&char42.join("Containers").join("Inventory.xml"), "<Archive code=\"0\">\n<Archive code=\"0\" name=\"item_position_map\">\n<Array name=\"item_id\">\n<Identity value=\"Identity(104,64)\" />\n</Array>\n<Array name=\"item_pos\">\n<IPoint value=\"IPoint(2,3)\" />\n</Array>\n</Archive>\n</Archive>\n");
        let report = import_at(&funcom, &settings, "t", None).unwrap();
        let shared = values(&std::fs::read_to_string(settings.with_file_name("prefs.xml")).unwrap());
        let has = |list: &[(String, String)], name: &str, value: &str| list.iter().any(|(n, v)| n == name && v == value);
        assert!(has(&shared, "UseNoBobCamera", "1") && has(&shared, "ChatFontSize", "140") && !shared.iter().any(|(n, _)| n == "IsFirstTime" || n == "DisplayWidth"));
        let mine_now = values(&std::fs::read_to_string(own.join("prefs.xml")).unwrap());
        assert!(has(&mine_now, "FadeCharacter", "0") && has(&mine_now, "NumHotbars", "3") && !mine_now.iter().any(|(n, _)| n == "BuildMenuX"));
        let filter = crate::chatfilter::Filter::from_text(&std::fs::read_to_string(settings.with_file_name("chatfilter.ini")).unwrap());
        assert_eq!((filter.enabled, filter.rules.clone()), (true, vec![(0, "gold".to_string())]));
        // (the macros: Follow once, theirs "Hi" moved to 3 as 2 was taken)
        let macros = crate::macros::Macros::from_bytes(&std::fs::read(settings.with_file_name("TextMacro.bin")).unwrap());
        assert_eq!(macros.len(), 3);
        assert_eq!(macros.get(3).map(|m| m.name.as_str()), Some("Hi"));
        let bars = crate::shortcutbar::from_text(&std::fs::read_to_string(own.join("shortcutbars.ini")).unwrap());
        assert_eq!((bars.primary, bars.bars[0].page, bars.bars[0].vertical), (0, 2, true));
        assert!(matches!(&bars.bars[0].cells[0], Some(crate::hotbar::Action::Special { id: 49573, .. })));
        assert!(matches!(&bars.bars[0].cells[3], Some(crate::hotbar::Action::Macro { id: 3, name }) if name == "Hi"));
        assert!(matches!(&bars.bars[0].cells[21], Some(crate::hotbar::Action::Nano { id: 95000, .. })));
        assert!(bars.bars[0].cells[7].is_none());
        assert_eq!(std::fs::read_to_string(settings.with_file_name("ignore.ini")).unwrap(), "someone\ntawn54\n");
        assert!(!own.join("ignore.ini").exists());
        assert!(std::fs::read_to_string(own.join("tips.ini")).unwrap().contains("disabled=OnSelectingPlayer"));
        assert_eq!(crate::layout::parse_tabs(&std::fs::read_to_string(own.join("tabs.ini")).unwrap()).get("PlanetMapZoomLev"), Some(&2));
        let places = crate::places::parse(&std::fs::read_to_string(settings.with_file_name("places.ini")).unwrap());
        assert_eq!(places.get(&(42, crate::places::INVENTORY)).and_then(|c| c.get(&64)), Some(&(2, 3)));
        assert!(report.notes.iter().any(|n| n.starts_with("Shortcut bars: 1 characters, 3 shortcuts (1 items")));
        assert!(report.text().contains("Macros: 2 added, 3 in all") || report.text().contains("Macros: 1 added, 3 in all"));
        let _ = std::fs::remove_dir_all(&root);
    }
}
