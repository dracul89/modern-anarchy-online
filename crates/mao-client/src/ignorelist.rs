//! The ignore list's file: one list for all the player's characters.
//!
//! The original keeps a list for each character: `IgnoreSystem_t` (GUI.dll 0x10124559) is made with the character's
//! path and keeps `IgnoreList.bin` in `Prefs/<account>/Char<id>/`. This client did the same from 2026-11-23
//! (`chars/<id>/ignore.ini`, `charprefs.rs`). Since 2026-12-19 it does not, by the user's wish: someone ignored on one
//! character is ignored on every character, so a spammer is ignored once. This is the client's own, not the original's.
//!
//! The list is `ignore.ini` beside `mao.ini`, lower-case names a line each, where this client keeps what the original
//! keeps with the account (`charprefs.rs`). The client has one such place, not one for each account: characters of two
//! accounts played from the same settings folder share the list.
//!
//! Each character's list of before is taken in once: its names are added to the shared list and its file is renamed
//! [`TAKEN_IN`], so a name taken off the list later does not come back from it. A name is put on or taken off the list
//! as the file has it at that moment ([`set_in`]), not as it was read at the start: two games open at once, each with a
//! character, do not write over each other's names. The other game hides the new name's lines from its next start (or
//! its own next `/ignore`).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The list's file, and what a character's own list of before is renamed to once its names are in the shared one.
const NAME: &str = "ignore.ini";
const TAKEN_IN: &str = "ignore.ini.merged";

/// The list's file beside a settings file.
pub fn file_in(settings: &Path) -> PathBuf {
    settings.with_file_name(NAME)
}

/// The names of a list's text: a line each, lower case, the empty lines left out.
pub fn names(text: &str) -> BTreeSet<String> {
    text.lines().map(|l| l.trim().to_lowercase()).filter(|l| !l.is_empty()).collect()
}

/// A list as its file's text.
pub fn text(list: &BTreeSet<String>) -> String {
    list.iter().map(|n| format!("{n}\n")).collect()
}

fn read(path: &Path) -> BTreeSet<String> {
    std::fs::read_to_string(path).map(|t| names(&t)).unwrap_or_default()
}

/// The list: the shared file's names, with those of every character's own list of before (`chars/<id>/ignore.ini`)
/// taken in. The shared file is written first and the characters' files renamed after, so a failure between the two
/// leaves a name in both rather than in neither.
pub fn load_in(settings: &Path) -> BTreeSet<String> {
    let path = file_in(settings);
    let mut list = read(&path);
    let own: Vec<PathBuf> = std::fs::read_dir(settings.with_file_name("chars")).map(|d| d.flatten().map(|e| e.path().join(NAME)).filter(|p| p.is_file()).collect()).unwrap_or_default();
    if own.is_empty() {
        return list;
    }
    let before = list.len();
    for file in &own {
        list.extend(read(file));
    }
    if list.len() > before && std::fs::write(&path, text(&list)).is_err() {
        return list;
    }
    for file in &own {
        let _ = std::fs::rename(file, file.with_file_name(TAKEN_IN));
    }
    list
}

/// A name put on the list or taken off it, as the file has the list now; the list after.
pub fn set_in(settings: &Path, name: &str, on: bool) -> BTreeSet<String> {
    let mut list = load_in(settings);
    let key = name.trim().to_lowercase();
    if on {
        list.insert(key);
    } else {
        list.remove(&key);
    }
    let _ = std::fs::write(file_in(settings), text(&list));
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("mao-ignorelist-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    fn list(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    /// Two characters ignored different spammers before the list was shared: each now has both, with the names the
    /// shared file had; the characters' files are set aside, so a name taken off later stays off.
    #[test]
    fn every_characters_list_of_before_becomes_the_one_list() {
        let root = temp("merge");
        let settings = root.join("mao.ini");
        let (one, two) = (crate::charprefs::dir_in(&settings, 1001), crate::charprefs::dir_in(&settings, 1002));
        std::fs::create_dir_all(&one).unwrap();
        std::fs::create_dir_all(&two).unwrap();
        // (a third character that never ignored anyone has no file)
        std::fs::create_dir_all(crate::charprefs::dir_in(&settings, 1003)).unwrap();
        std::fs::write(root.join("ignore.ini"), "oldseed\n").unwrap();
        std::fs::write(one.join("ignore.ini"), "oldseed\ngoldseller\n").unwrap();
        std::fs::write(two.join("ignore.ini"), "Spammer\n\n").unwrap();
        assert_eq!(load_in(&settings), list(&["goldseller", "oldseed", "spammer"]));
        assert_eq!(std::fs::read_to_string(root.join("ignore.ini")).unwrap(), "goldseller\noldseed\nspammer\n");
        assert!(!one.join("ignore.ini").exists() && !two.join("ignore.ini").exists());
        assert_eq!(std::fs::read_to_string(one.join("ignore.ini.merged")).unwrap(), "oldseed\ngoldseller\n");
        // a name taken off the list is off for every character, and does not come back at the next start
        assert_eq!(set_in(&settings, "GoldSeller", false), list(&["oldseed", "spammer"]));
        assert_eq!(load_in(&settings), list(&["oldseed", "spammer"]));
        // (the list is no longer among the files a character gets a copy of)
        assert!(!crate::charprefs::FILES.contains(&"ignore.ini"));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A name is put on the list the file holds at that moment: what another character's game wrote meanwhile is kept.
    #[test]
    fn a_name_is_added_to_the_list_as_the_file_has_it() {
        let root = temp("set");
        let settings = root.join("mao.ini");
        assert!(load_in(&settings).is_empty());
        assert_eq!(set_in(&settings, " Spammer ", true), list(&["spammer"]));
        // (the other game ignores someone)
        std::fs::write(root.join("ignore.ini"), "spammer\nbeggar\n").unwrap();
        assert_eq!(set_in(&settings, "Goldseller", true), list(&["beggar", "goldseller", "spammer"]));
        assert_eq!(std::fs::read_to_string(root.join("ignore.ini")).unwrap(), "beggar\ngoldseller\nspammer\n");
        assert_eq!(set_in(&settings, "SPAMMER", false), list(&["beggar", "goldseller"]));
        let _ = std::fs::remove_dir_all(&root);
    }
}
