//! Where the settings are kept, and their backups (this client's own: the players' wish of 2026-12-02, to carry their
//! screen from one computer to another).
//!
//! **The folder.** The settings live beside `mao.ini` ([`Settings::local_path`]: the config folder, or `MAO_SETTINGS`)
//! until the player moves them to a folder of their own choosing, a cloud drive's (OneDrive, Dropbox, iCloud Drive)
//! that another computer sees too. The folder chosen is named in `settings-folder.txt` in this computer's own folder
//! ([`POINTER`]); from then on `mao.ini` and every file beside it are read and written there ([`Settings::path`]),
//! except the files of this computer's own, which stay where they were ([`LOCAL`], [`LOCAL_DIRS`]): the logs, the
//! caches, the web pages' data, the screenshots and chat logs, the backups, and the display's settings — the window's
//! mode and size, the graphics device, the game's folder ([`is_device_setting`]), kept in `device.ini` ([`DEVICE_FILE`])
//! and read over `mao.ini`'s. A folder that cannot be found (a cloud drive not signed in) is not used: this computer's
//! own settings are, and [`problem`] says so.
//!
//! **Backups.** A backup is a `.zip` of every file that moves with the settings (the same set: [`synced_files`]), with
//! a note of when and where from as its comment. The player makes one anywhere ([`backup_to`]) and restores one
//! ([`restore`]); the client makes its own into `backups/` in this computer's folder ([`auto_backup`]): at each game
//! start (unless nothing changed since the last), and before a restore, an import or a move, the newest
//! [`KEEP`] of each kind kept. A restore puts the backup's files in place of the current ones (a backup of these made
//! first); this computer's display settings stay as they are.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::RwLock;

use crate::settings::Settings;

/// The file in this computer's own settings folder that names the folder the settings were moved to.
pub const POINTER: &str = "settings-folder.txt";

/// This computer's own settings ([`is_device_setting`]) when the rest were moved, in this computer's folder.
pub const DEVICE_FILE: &str = "device.ini";

/// The files of this computer's own, beside `mao.ini`: not moved, not backed up. (`run-<part>.txt`, the crash log's run
/// markers, and the import's `backup-<date>` folders too: [`is_local`].)
pub const LOCAL: &[&str] = &[POINTER, DEVICE_FILE, "crash.log", "game-log.txt", "game-log.previous.txt", "dimensions.txt", "launcher.ini", "display.ini", "pipeline.cache"];

/// The folders of this computer's own beside `mao.ini`: the help assistant's pages and model, the item index, the web
/// pages' data, the screenshots, the chat logs, the backups.
pub const LOCAL_DIRS: &[&str] = &["help", "items", "Browser", "screenshots", "chat", "backups"];

/// How many automatic backups of each kind are kept.
pub const KEEP: usize = 10;

/// Whether a name beside `mao.ini` is this computer's own.
pub fn is_local(name: &str) -> bool {
    LOCAL.iter().chain(LOCAL_DIRS).any(|l| l.eq_ignore_ascii_case(name)) || (name.starts_with("run-") && name.ends_with(".txt")) || name.starts_with("backup-") || name.starts_with('.')
}

/// Whether a setting of `mao.ini` is this computer's own: the window's and the drawing's (`[window]`), the game's folder
/// (`[game]`), the message log (`[debug]`), the help assistant's model and address (`[help]`), and the folders of a mod
/// and a skin (`aou_mod`, `gui_dir`).
pub fn is_device_setting(section: &str, key: &str) -> bool {
    matches!(section, "window" | "game" | "debug" | "help") || (section == "interface" && matches!(key, "aou_mod" | "gui_dir"))
}

/// The folder the pointer names (read once, and again when it changes): `None` while there is none.
static MOVED: RwLock<Option<Option<PathBuf>>> = RwLock::new(None);

/// What the pointer file names, whether the folder is there or not.
pub fn pointer() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    if let Some(known) = MOVED.read().ok().and_then(|m| m.clone()) {
        return known;
    }
    let named = read_pointer(&Settings::local_file(POINTER));
    if let Ok(mut m) = MOVED.write() {
        *m = Some(named.clone());
    }
    named
}

fn read_pointer(file: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(file).ok()?;
    text.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with(';')).map(PathBuf::from)
}

/// The folder the settings were moved to, when there is one and it is there.
pub fn moved_to() -> Option<PathBuf> {
    pointer().filter(|d| d.is_dir())
}

/// The settings folder in use now.
pub fn current_dir() -> PathBuf {
    Settings::path().parent().map(Path::to_path_buf).filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| PathBuf::from("."))
}

/// This computer's own settings folder.
pub fn local_dir() -> PathBuf {
    Settings::local_path().parent().map(Path::to_path_buf).filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| PathBuf::from("."))
}

/// What is wrong with the folder the settings were moved to, if anything.
pub fn problem() -> Option<String> {
    let named = pointer()?;
    (!named.is_dir()).then(|| format!("The settings folder {} can't be found (a cloud drive not signed in, or a drive not there?). This computer's own settings are used until it is back.", named.display()))
}

fn set_pointer(dir: Option<&Path>) -> Result<(), String> {
    let file = Settings::local_file(POINTER);
    match dir {
        Some(dir) => {
            if let Some(parent) = file.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            std::fs::write(&file, format!("; the folder this client's settings were moved to (the launcher's Settings page moves them back)\n{}\n", dir.display())).map_err(|e| format!("writing {}: {e}", file.display()))?
        }
        None => {
            if file.exists() {
                std::fs::remove_file(&file).map_err(|e| format!("removing {}: {e}", file.display()))?;
            }
        }
    }
    if let Ok(mut m) = MOVED.write() {
        *m = Some(dir.map(Path::to_path_buf));
    }
    Ok(())
}

/// Every file that moves with the settings and goes into a backup, under `dir`, as paths relative to it (with `/`).
pub fn synced_files(dir: &Path) -> Vec<String> {
    fn walk(base: &Path, dir: &Path, top: bool, out: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        let mut entries: Vec<_> = entries.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let name = entry.file_name().to_string_lossy().to_string();
            if top && is_local(&name) {
                continue;
            }
            let path = entry.path();
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() {
                walk(base, &path, false, out);
            } else if kind.is_file()
                && let Ok(rel) = path.strip_prefix(base)
            {
                out.push(rel.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/"));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, true, &mut out);
    out
}

/// Copies the files that move with the settings from one folder to another (over files of the same name there; the
/// others there are left). Returns how many.
pub fn copy_synced(from: &Path, to: &Path) -> Result<usize, String> {
    let files = synced_files(from);
    for rel in &files {
        let target = to.join(rel);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("making {}: {e}", parent.display()))?;
        }
        std::fs::copy(from.join(rel), &target).map_err(|e| format!("copying {rel} to {}: {e}", to.display()))?;
    }
    Ok(files.len())
}

/// Removes the files and folders that move with the settings from a folder (before a restore puts the backup's there).
fn clear_synced(dir: &Path) -> Result<(), String> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Ok(()) };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if is_local(&name) {
            continue;
        }
        let path = entry.path();
        let done = if path.is_dir() { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) };
        done.map_err(|e| format!("removing {}: {e}", path.display()))?;
    }
    Ok(())
}

/// A short fingerprint of the files that move with the settings (their names, sizes and times): an automatic backup is
/// not made again while it is the newest one's.
fn fingerprint(dir: &Path, files: &[String]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut feed = |bytes: &[u8]| {
        for b in bytes {
            hash = (hash ^ *b as u64).wrapping_mul(0x100_0000_01b3);
        }
    };
    for rel in files {
        feed(rel.as_bytes());
        if let Ok(meta) = std::fs::metadata(dir.join(rel)) {
            feed(&meta.len().to_le_bytes());
            let modified = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
            feed(&modified.to_le_bytes());
        }
    }
    format!("{hash:016x}")
}

/// The comment a backup carries: what it is, from where, and the fingerprint of what it holds.
fn comment(dir: &Path, kind: &str, print: &str) -> String {
    format!("Modern Anarchy Online settings backup\nversion {}\nmade {}\nkind {kind}\nfrom {}\nfingerprint {print}\n", env!("CARGO_PKG_VERSION"), stamp(), dir.display())
}

fn stamp() -> String {
    let now = time::OffsetDateTime::now_local().unwrap_or_else(|_| time::OffsetDateTime::now_utc());
    format!("{:04}-{:02}-{:02}_{:02}{:02}{:02}", now.year(), u8::from(now.month()), now.day(), now.hour(), now.minute(), now.second())
}

/// Writes a backup of the settings in `dir` to `file`. Returns how many files it holds.
pub fn write_backup(dir: &Path, file: &Path, kind: &str) -> Result<usize, String> {
    let files = synced_files(dir);
    if files.is_empty() {
        return Err(format!("There are no settings in {} to back up.", dir.display()));
    }
    if let Some(parent) = file.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| format!("making {}: {e}", parent.display()))?;
    }
    // (written beside the file, then put in its place: a backup cut short does not replace a good one)
    let partial = file.with_extension("zip.partial");
    let written = (|| -> Result<(), String> {
        let out = std::fs::File::create(&partial).map_err(|e| format!("writing {}: {e}", partial.display()))?;
        let mut zip = zip::ZipWriter::new(std::io::BufWriter::new(out));
        let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).large_file(true);
        let mut buffer = Vec::new();
        for rel in &files {
            buffer.clear();
            std::fs::File::open(dir.join(rel)).and_then(|mut f| f.read_to_end(&mut buffer)).map_err(|e| format!("reading {rel}: {e}"))?;
            zip.start_file(rel.as_str(), options).map_err(|e| format!("{rel}: {e}"))?;
            zip.write_all(&buffer).map_err(|e| format!("{rel}: {e}"))?;
        }
        zip.set_comment(comment(dir, kind, &fingerprint(dir, &files))).map_err(|e| e.to_string())?;
        zip.finish().map_err(|e| e.to_string())?.flush().map_err(|e| e.to_string())?;
        Ok(())
    })();
    if let Err(e) = written {
        let _ = std::fs::remove_file(&partial);
        return Err(e);
    }
    std::fs::rename(&partial, file).map_err(|e| format!("writing {}: {e}", file.display()))?;
    Ok(files.len())
}

/// What a backup file says of itself (its comment's lines), or why it is no backup of these settings.
pub fn describe(file: &Path) -> Result<Vec<(String, String)>, String> {
    let archive = zip::ZipArchive::new(std::fs::File::open(file).map_err(|e| format!("opening {}: {e}", file.display()))?).map_err(|e| format!("{} is no zip file: {e}", file.display()))?;
    let text = String::from_utf8_lossy(archive.comment()).to_string();
    let has_settings = archive.file_names().flatten().any(|n| n == "mao.ini" || n.starts_with("chars/"));
    if !text.starts_with("Modern Anarchy Online settings backup") && !has_settings {
        return Err(format!("{} is not a backup of this client's settings.", file.display()));
    }
    Ok(text.lines().skip(1).filter_map(|l| l.split_once(' ')).map(|(k, v)| (k.to_string(), v.to_string())).collect())
}

/// Puts a backup's files into `dir` (after [`clear_synced`]). Returns how many.
fn extract(file: &Path, dir: &Path) -> Result<usize, String> {
    let mut archive = zip::ZipArchive::new(std::fs::File::open(file).map_err(|e| format!("opening {}: {e}", file.display()))?).map_err(|e| e.to_string())?;
    let mut count = 0;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        // (a name that would leave the folder, or one of this computer's own files, is not written)
        let Some(rel) = entry.enclosed_name() else { continue };
        let top = rel.components().next().map(|c| c.as_os_str().to_string_lossy().to_string()).unwrap_or_default();
        if entry.is_dir() || is_local(&top) {
            continue;
        }
        let target = dir.join(&rel);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("making {}: {e}", parent.display()))?;
        }
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).map_err(|e| format!("reading {}: {e}", rel.display()))?;
        std::fs::write(&target, bytes).map_err(|e| format!("writing {}: {e}", target.display()))?;
        count += 1;
    }
    Ok(count)
}

/// Restores the backup `file` into the settings folder `dir`: what is there now is backed up into `backups` first, then
/// replaced by the backup's files; `mao.ini`'s settings of this computer's own (`keep_device`: when they are kept in it,
/// not in `device.ini`) stay as they were. Returns how many files were restored and the backup made first.
pub fn restore_into(file: &Path, dir: &Path, backups: &Path, keep_device: bool) -> Result<(usize, Option<PathBuf>), String> {
    describe(file)?;
    let before = auto_backup_in(dir, backups, "before-restore", false)?;
    let device = keep_device.then(|| std::fs::read_to_string(dir.join("mao.ini")).ok()).flatten().map(|t| Settings::split_device(&t).1);
    clear_synced(dir)?;
    let count = extract(file, dir)?;
    if let Some(device) = device.filter(|d| !d.trim().is_empty()) {
        let restored = std::fs::read_to_string(dir.join("mao.ini")).unwrap_or_default();
        let (rest, _) = Settings::split_device(&restored);
        let _ = std::fs::write(dir.join("mao.ini"), format!("{rest}\n{device}"));
    }
    Ok((count, before))
}

/// Makes an automatic backup of the settings in `dir` into `backups` (`<date>_<kind>.zip`), unless `skip_same` and the
/// newest backup there holds the same files; the newest [`KEEP`] of the kind are kept. Returns the file made.
pub fn auto_backup_in(dir: &Path, backups: &Path, kind: &str, skip_same: bool) -> Result<Option<PathBuf>, String> {
    let files = synced_files(dir);
    if files.is_empty() {
        return Ok(None);
    }
    let made = backups_in(backups);
    if skip_same {
        let print = fingerprint(dir, &files);
        if made.last().and_then(|newest| describe(newest).ok()).is_some_and(|d| d.iter().any(|(k, v)| k == "fingerprint" && *v == print)) {
            return Ok(None);
        }
    }
    let mut file = backups.join(format!("{}_{kind}.zip", stamp()));
    let mut n = 2;
    while file.exists() {
        file = backups.join(format!("{}_{kind}-{n}.zip", stamp()));
        n += 1;
    }
    write_backup(dir, &file, kind)?;
    // (the oldest of the kind go)
    let mut same: Vec<PathBuf> = backups_in(backups).into_iter().filter(|p| kind_of(p) == kind).collect();
    while same.len() > KEEP {
        let _ = std::fs::remove_file(same.remove(0));
    }
    Ok(Some(file))
}

/// The backups in a folder, oldest first (by when they were written, then by name).
fn backups_in(dir: &Path) -> Vec<PathBuf> {
    let mut made: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(dir)
        .map(|e| e.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "zip")).map(|p| (std::fs::metadata(&p).and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH), p)).collect())
        .unwrap_or_default();
    made.sort();
    made.into_iter().map(|(_, p)| p).collect()
}

/// An automatic backup's kind, from its name (`<date>_<time>_<kind>[-n].zip`).
pub fn kind_of(file: &Path) -> String {
    let stem = file.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let kind = stem.splitn(3, '_').nth(2).unwrap_or("");
    match kind.rsplit_once('-') {
        Some((k, n)) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => k.to_string(),
        _ => kind.to_string(),
    }
}

/// The folder the automatic backups are in (this computer's own).
pub fn backups_dir() -> PathBuf {
    local_dir().join("backups")
}

/// [`auto_backup_in`] for the settings in use.
pub fn auto_backup(kind: &str, skip_same: bool) -> Result<Option<PathBuf>, String> {
    if cfg!(test) {
        return Ok(None);
    }
    auto_backup_in(&current_dir(), &backups_dir(), kind, skip_same)
}

/// The automatic backups, newest first: the file and its kind.
pub fn auto_backups() -> Vec<(PathBuf, String)> {
    let mut made = backups_in(&backups_dir());
    made.reverse();
    made.into_iter().map(|p| (p.clone(), kind_of(&p))).collect()
}

/// A backup of the settings in use, to `file`.
pub fn backup_to(file: &Path) -> Result<String, String> {
    let dir = current_dir();
    let count = write_backup(&dir, file, "manual")?;
    Ok(format!("Backed up {count} files of {} to {}.", dir.display(), file.display()))
}

/// Restores a backup into the settings in use (refused while a game runs: it would write its own over them).
pub fn restore(file: &Path) -> Result<String, String> {
    if game_running() {
        return Err("A game is running: close it first, or it writes its own settings over the restored ones when it ends.".to_string());
    }
    let dir = current_dir();
    let (count, before) = restore_into(file, &dir, &backups_dir(), moved_to().is_none())?;
    let mut text = format!("Restored {count} files from {} into {}.", file.display(), dir.display());
    if let Some(before) = before {
        text += &format!(" The settings there before are in {}.", before.display());
    }
    Ok(text)
}

/// Whether a game of this client's runs (a process of it started for a character: `net <game> enter <name> --live`).
pub fn game_running() -> bool {
    let Ok(mut system) = sysinfo::System::new() else { return false };
    system.refresh_processes_specifics(sysinfo::ProcessesToUpdate::All, true, sysinfo::ProcessRefreshKind::nothing().with_cmd(sysinfo::UpdateKind::Always));
    let me = sysinfo::get_current_pid().ok();
    system.processes().iter().any(|(pid, p)| Some(*pid) != me && p.name().to_string_lossy().to_ascii_lowercase().starts_with("mao-client") && p.cmd().iter().any(|a| a == "enter") && p.cmd().iter().any(|a| a == "--live"))
}

/// What to do when the folder chosen already holds settings (from another computer).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrival {
    /// The settings here go there, over theirs (theirs are backed up first).
    Bring,
    /// The settings there are used; this computer keeps its own display settings.
    Take,
}

/// Whether a folder holds this client's settings.
pub fn holds_settings(dir: &Path) -> bool {
    dir.join("mao.ini").is_file()
}

/// Moves the settings to `to` (a folder a cloud drive keeps; [`Arrival`] when it holds settings already), this
/// computer's own display settings kept in its own folder. Returns what was done.
pub fn move_to(to: &Path, arrival: Arrival) -> Result<String, String> {
    if game_running() {
        return Err("A game is running: close it first.".to_string());
    }
    let from = current_dir();
    let to = std::path::absolute(to).unwrap_or_else(|_| to.to_path_buf());
    if same_folder(&from, &to) {
        return Err(format!("The settings are in {} already.", to.display()));
    }
    if same_folder(&to, &local_dir()) {
        return move_home(true);
    }
    if std::fs::canonicalize(&from).is_ok_and(|from| std::fs::canonicalize(&to).unwrap_or_else(|_| to.clone()).starts_with(from)) || to.starts_with(&from) {
        return Err("Pick a folder outside the settings folder.".to_string());
    }
    std::fs::create_dir_all(&to).map_err(|e| format!("making {}: {e}", to.display()))?;
    // (this computer's display settings, as they are now, for its own `device.ini`)
    let settings = Settings::load();
    auto_backup("before-move", false)?;
    let mut text = String::new();
    let theirs = holds_settings(&to);
    if theirs && arrival == Arrival::Take {
        text += &format!("The settings in {} are used from now on; this computer's display and graphics settings stay its own.", to.display());
    } else {
        if theirs {
            let kept = auto_backup_in(&to, &backups_dir(), "replaced", false)?;
            if let Some(kept) = kept {
                text += &format!("The settings that were in {} are kept in {}. ", to.display(), kept.display());
            }
        }
        let count = copy_synced(&from, &to)?;
        text += &format!("Moved {count} files to {}; this computer's display and graphics settings stay in {}.", to.display(), local_dir().display());
    }
    let (_, device) = Settings::split_device(&settings.to_text());
    let device_file = Settings::local_file(DEVICE_FILE);
    std::fs::write(&device_file, format!("; this computer's own settings (the rest are in {})\n{device}", to.join("mao.ini").display())).map_err(|e| format!("writing {}: {e}", device_file.display()))?;
    set_pointer(Some(&to))?;
    // (the settings there written as they are kept there: without this computer's own)
    if !(theirs && arrival == Arrival::Take) {
        let (rest, _) = Settings::split_device(&std::fs::read_to_string(to.join("mao.ini")).unwrap_or_default());
        let _ = std::fs::write(to.join("mao.ini"), rest);
    }
    Ok(text)
}

/// Brings the settings back to this computer's own folder (`copy_back`: with the files from the folder they were in,
/// else as they were here before they were moved).
pub fn move_home(copy_back: bool) -> Result<String, String> {
    if game_running() {
        return Err("A game is running: close it first.".to_string());
    }
    let Some(from) = pointer() else {
        return Err("The settings are in this computer's own folder already.".to_string());
    };
    let here = local_dir();
    let settings = moved_to().is_some().then(Settings::load);
    auto_backup("before-move", false)?;
    let mut text = String::new();
    if copy_back && from.is_dir() {
        let count = copy_synced(&from, &here)?;
        text += &format!("Copied {count} files back from {}. ", from.display());
    }
    set_pointer(None)?;
    // (one `mao.ini` again: the settings there with this computer's own)
    if copy_back && let Some(settings) = settings {
        settings.save();
    }
    let _ = std::fs::remove_file(Settings::local_file(DEVICE_FILE));
    text += &format!("The settings are in {} again; {} is left as it is.", here.display(), from.display());
    Ok(text)
}

fn same_folder(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// `mao-client settings-folder [folder | --home] [--bring | --take]`, `mao-client backup [file]`, `mao-client restore <file>`.
pub fn run(command: &str, args: &[String]) -> Result<(), String> {
    match command {
        "settings-folder" => {
            let flag = |f: &str| args.iter().any(|a| a == f);
            let folder = args.iter().find(|a| !a.starts_with("--"));
            let text = if flag("--home") {
                move_home(!flag("--leave"))?
            } else if let Some(folder) = folder {
                let to = PathBuf::from(folder);
                let arrival = if flag("--take") {
                    Arrival::Take
                } else if flag("--bring") || !holds_settings(&to) {
                    Arrival::Bring
                } else {
                    return Err(format!("{} holds settings already: add --take to use them, or --bring to put this computer's over them (theirs are backed up first).", to.display()));
                };
                move_to(&to, arrival)?
            } else {
                let mut text = format!("The settings are in {}.", current_dir().display());
                if let Some(p) = problem() {
                    text += &format!("\n{p}");
                }
                text
            };
            println!("{text}");
        }
        "backup" => {
            let file = args.first().map(PathBuf::from).unwrap_or_else(|| PathBuf::from(format!("mao-settings-{}.zip", stamp())));
            println!("{}", backup_to(&file)?);
        }
        "restore" => {
            let Some(file) = args.first() else {
                let list = auto_backups();
                if list.is_empty() {
                    return Err("usage: mao-client restore <backup.zip>".to_string());
                }
                println!("usage: mao-client restore <backup.zip>; the automatic backups, newest first:");
                for (file, kind) in list {
                    println!("  {} ({kind})", file.display());
                }
                return Ok(());
            };
            println!("{}", restore(Path::new(file))?);
        }
        _ => return Err(format!("unknown command {command}")),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// The display, graphics device and game folder are this computer's; the rest of `mao.ini` moves, comments with
    /// their settings, and both halves read back as the whole did.
    #[test]
    fn the_device_settings_are_split_from_the_rest() {
        let whole = Settings { width: 2560, height: 1440, game_dir: "D:/AO".into(), theme: "aou_cyt".into(), hotbars: 3, ..Default::default() }.to_text();
        let (rest, device) = Settings::split_device(&whole);
        assert!(device.contains("[window]") && device.contains("width = 2560") && device.contains("dir = D:/AO") && device.contains("; windowed | borderless"));
        assert!(!rest.contains("width =") && !rest.contains("dir = D:/AO") && !rest.contains("aou_mod ="));
        assert!(rest.contains("theme = aou_cyt") && rest.contains("[keys]") && !device.contains("[keys]"));
        let back = Settings::from_text(&format!("{rest}\n{device}"));
        assert_eq!((back.width, back.height, back.game_dir.as_str(), back.theme.as_str(), back.hotbars), (2560, 1440, "D:/AO", "aou_cyt", 3));
        assert_eq!(back.to_text(), whole);
    }

    /// The files of this computer's own neither move nor go into a backup.
    #[test]
    fn local_files_stay() {
        let root = std::env::temp_dir().join(format!("mao-sf-local-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for name in ["mao.ini", "layout.ini", "chars/7/layout.ini", "crash.log", "run-game.txt", "game-log.txt", "screenshots/a.png", "help/models/m.bin", "backups/x.zip", "Browser/c.db", "backup-2026/layout.ini", "scripts/buffs", "original/h/i/Prefs/Prefs.xml"] {
            write(&root.join(name), "x");
        }
        assert_eq!(synced_files(&root), ["chars/7/layout.ini", "layout.ini", "mao.ini", "original/h/i/Prefs/Prefs.xml", "scripts/buffs"]);
        let to = root.with_extension("to");
        let _ = std::fs::remove_dir_all(&to);
        assert_eq!(copy_synced(&root, &to).unwrap(), 5);
        assert!(to.join("chars").join("7").join("layout.ini").is_file() && !to.join("crash.log").exists());
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&to);
    }

    /// A backup holds the settings and comes back as it was; a restore backs up what it replaces, drops files the
    /// backup did not have, and keeps this computer's display settings.
    #[test]
    fn a_backup_restores_what_it_held() {
        let root = std::env::temp_dir().join(format!("mao-sf-backup-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (dir, backups) = (root.join("conf"), root.join("conf").join("backups"));
        let laptop = Settings { width: 1366, height: 768, theme: "aou_cyt".into(), ..Default::default() };
        write(&dir.join("mao.ini"), &laptop.to_text());
        write(&dir.join("chars").join("7").join("layout.ini"), "Skills 10 20 LT\n");
        write(&dir.join("crash.log"), "local");
        let file = root.join("carried.zip");
        assert_eq!(write_backup(&dir, &file, "manual").unwrap(), 2);
        assert!(describe(&file).unwrap().iter().any(|(k, v)| k == "kind" && v == "manual"));
        // (later: other places, a new file, another theme, another screen)
        let desktop = Settings { width: 5120, height: 1440, theme: "original".into(), ..Default::default() };
        write(&dir.join("mao.ini"), &desktop.to_text());
        write(&dir.join("chars").join("7").join("layout.ini"), "Skills 300 40 RB\n");
        write(&dir.join("chars").join("8").join("layout.ini"), "Map 1 1\n");
        let (count, before) = restore_into(&file, &dir, &backups, true).unwrap();
        assert_eq!(count, 2);
        assert_eq!(std::fs::read_to_string(dir.join("chars").join("7").join("layout.ini")).unwrap(), "Skills 10 20 LT\n");
        assert!(!dir.join("chars").join("8").exists() && dir.join("crash.log").is_file());
        let now = Settings::from_text(&std::fs::read_to_string(dir.join("mao.ini")).unwrap());
        assert_eq!((now.theme.as_str(), now.width, now.height), ("aou_cyt", 5120, 1440));
        // (what was replaced is in the backup made first)
        let before = before.unwrap();
        assert!(before.starts_with(&backups) && before.to_string_lossy().contains("before-restore"));
        let back = root.join("back");
        extract(&before, &back).unwrap();
        assert_eq!(std::fs::read_to_string(back.join("chars").join("8").join("layout.ini")).unwrap(), "Map 1 1\n");
        // (a file that is no backup is refused)
        write(&root.join("not.zip"), "no zip");
        assert!(restore_into(&root.join("not.zip"), &dir, &backups, true).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// An automatic backup is not made again while nothing changed, and the newest of each kind are kept.
    #[test]
    fn automatic_backups_skip_the_same_and_keep_the_newest() {
        let root = std::env::temp_dir().join(format!("mao-sf-auto-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (dir, backups) = (root.join("conf"), root.join("backups"));
        write(&dir.join("mao.ini"), "[interface]\ntheme = original\n");
        assert!(auto_backup_in(&dir, &backups, "start", true).unwrap().is_some());
        assert!(auto_backup_in(&dir, &backups, "start", true).unwrap().is_none());
        for n in 0..KEEP + 3 {
            write(&dir.join("layout.ini"), &format!("Skills {n} 0\n"));
            // (a new file name each time: the names carry the time to the second)
            let made = auto_backup_in(&dir, &backups, "start", false).unwrap().unwrap();
            assert!(made.is_file());
        }
        auto_backup_in(&dir, &backups, "before-restore", false).unwrap();
        let names: Vec<String> = std::fs::read_dir(&backups).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        assert_eq!(names.iter().filter(|n| n.contains("_start")).count(), KEEP);
        assert_eq!(names.iter().filter(|n| n.contains("_before-restore")).count(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }
}
