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

/// The `Prefs` folders in `source` (itself one, or an install's, an install hash's or the Funcom folder: down to three
/// levels), each with the two folder names above it that name it under [`FOLDER`].
pub fn find(source: &Path) -> Vec<(PathBuf, [String; 2])> {
    let label = |prefs: &Path| -> [String; 2] {
        let above: Vec<String> = prefs.ancestors().skip(1).take(2).map(|p| p.file_name().map(|n| clean(&n.to_string_lossy())).unwrap_or_default()).collect();
        let pick = |k: usize, or: &str| above.get(k).filter(|s| !s.is_empty()).cloned().unwrap_or_else(|| or.to_string());
        [pick(1, "imported"), pick(0, "Anarchy Online")]
    };
    if named(source, "Prefs") && is_prefs(source) {
        return vec![(source.to_path_buf(), label(source))];
    }
    let mut found = Vec::new();
    let mut level = vec![source.to_path_buf()];
    for _ in 0..3 {
        let mut next = Vec::new();
        for dir in level {
            for sub in subfolders(&dir) {
                if named(&sub, "Prefs") && is_prefs(&sub) {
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

/// The newest of each: the account `Prefs.xml` written last, and each character's.
fn newest(roots: &[PathBuf]) -> (Option<(String, PathBuf)>, BTreeMap<u32, PathBuf>) {
    let mut account: Option<(SystemTime, String, PathBuf)> = None;
    let mut characters: BTreeMap<u32, (SystemTime, PathBuf)> = BTreeMap::new();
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
            if let Some(t) = written(&file)
                && characters.get(&id).is_none_or(|(at, _)| t > *at)
            {
                characters.insert(id, (t, file));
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

/// Imports the original's preferences from `source` into the settings beside `settings` (`mao.ini`'s path).
pub fn import(source: &Path, settings: &Path) -> Result<Report, String> {
    // (the settings as they were, in the automatic backups too: `settingsfolder.rs`)
    if let Err(e) = crate::settingsfolder::auto_backup("before-import", false) {
        return Err(format!("No backup of the settings could be made first: {e}"));
    }
    import_at(source, settings, &stamp())
}

/// [`import`], the backup folder named by `stamp`.
pub fn import_at(source: &Path, settings: &Path, stamp: &str) -> Result<Report, String> {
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
    if let Some((name, file)) = account {
        let taken = values(&read(&file));
        let shared = settings.with_file_name("prefs.xml");
        backup.keep(&shared).map_err(|e| e.to_string())?;
        std::fs::write(&shared, merged(&read(&shared), &taken)).map_err(|e| format!("{}: {e}", shared.display()))?;
        report.account = Some((name, taken.len()));
    }
    for (id, file) in characters {
        let own = crate::charprefs::dir_in(settings, id);
        std::fs::create_dir_all(&own).map_err(|e| format!("{}: {e}", own.display()))?;
        let taken = values(&read(&file));
        let prefs = own.join("prefs.xml");
        if !taken.is_empty() {
            backup.keep(&prefs).map_err(|e| e.to_string())?;
            std::fs::write(&prefs, merged(&read(&prefs), &taken)).map_err(|e| format!("{}: {e}", prefs.display()))?;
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
        let report = import_at(&funcom, &settings, "test").unwrap();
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
        import_at(&funcom, &settings, "test2").unwrap();
        assert!(!copy.join("scripts").join("buffs").exists());
        // (and the marked character's next start seeds none of the original's files from the shared ones)
        write(&settings.with_file_name("layout.ini"), "Skills 1 2\n");
        assert!(!crate::charprefs::seed_in(&settings, 42, crate::charprefs::FILES).contains(&"layout.ini".to_string()));
        let _ = std::fs::remove_dir_all(&root);
    }
}
