//! Script files: a text file of chat lines in the `scripts` folder, run with `/<file name> [arguments]` or
//! `/script <file name> [arguments]`. GUI.dll's, read on 2026-11-12:
//!
//! * **Loading** (FUN_100b1517; `/script` is FUN_1009d4e9, which hands it what follows the command; a command the
//!   input line does not know is handed over whole). The line, under 0xb5 bytes or `Script2Long` is said, is split
//!   into words; the first, its slashes taken out, is the file's name in `AnarchyPath_t::GetScriptsPath()`. No such
//!   file: `Unable2FindScriptX` with the name. An empty file, or one over 0x1000 bytes: said so, nothing run. Each
//!   line that is not empty and does not begin with `#` is queued, after its `%N` are filled in: `%` and a digit is
//!   replaced by word N of the line (0 is the file's name), or by nothing when there are not that many. Two
//!   characters are replaced whatever follows, while the number is read as far as its digits go (`atoi`): `%12` is
//!   word 12 followed by a `2`. The looking goes on from the character after the `%`, so a `%N` straight after one
//!   that stood for nothing is left as it is.
//! * **Running** (FUN_100b1d6c, each frame): one queued line a frame, carried out as if typed; a line that begins
//!   `/delay ` (any case) and a number waits that many milliseconds instead, counted in frame times.
//!
//! The original's folder is beside its preferences (`%LOCALAPPDATA%/Funcom/Anarchy Online/<install>/Anarchy
//! Online/scripts`). Here a `scripts` folder beside the client's settings is looked in first, then the original's
//! (of the install the character's preferences are in, [`crate::aoprefs`]); the file names are offered with the
//! commands when a `/` is typed, as the original offers them (FUN_100a44e8). The words are cut by Utils.dll's
//! `String::Tokenize` with no limit (FUN_100b1517 passes -1): [`tokenize`].

use std::path::PathBuf;

/// A script's command line is under this many bytes (FUN_100b1517).
pub const LINE_LIMIT: usize = 0xb5;
/// A script file is at most this many bytes.
pub const FILE_LIMIT: usize = 0x1000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// The command line is too long (`Script2Long`).
    LineTooLong,
    /// No file of that name (`Unable2FindScriptX`).
    NotFound(String),
    Empty,
    TooBig,
}

impl Problem {
    /// What the player is told (text.mdb 10001 by name, or the original's own words in the code).
    pub fn text(&self) -> String {
        match self {
            Problem::LineTooLong => crate::gui::xml::ldb_named(10001, "Script2Long", "The line is too long for a script."),
            Problem::NotFound(name) => mao_formats::ldb::format(&crate::gui::xml::ldb_named(10001, "Unable2FindScriptX", "There is no command or script named '%s'."), &[mao_formats::ldb::Arg::Text(name)]),
            Problem::Empty => "Script file is empty. Not loaded.".to_string(),
            Problem::TooBig => "Script file is bigger than 4096 bytes. Not loaded.".to_string(),
        }
    }
}

/// The folders scripts are looked for in: the client's own, then the original's.
pub fn dirs() -> Vec<PathBuf> {
    let mut dirs = vec![crate::settings::Settings::path().with_file_name("scripts")];
    if let Some(prefs) = crate::layout::character().and_then(|c| crate::aoprefs::prefs_dirs(c).map(|d| d.0)).or_else(crate::aoprefs::newest_prefs_root)
        && let Some(root) = prefs.parent()
    {
        dirs.push(root.join("scripts"));
    }
    dirs
}

/// The names of the script files there are (those not beginning with a dot), for the list of commands offered: the last
/// reading, read again on a thread of its own every few seconds and when another character plays (none until the first
/// reading is in). The chat's input bar asks every frame, and finding the folders ([`dirs`]) searches the original's
/// `Prefs` folders on disk (for a character the original never played here, every character's `Prefs.xml` too): done
/// on the frame's thread before the cache was looked at, that was 5.5 ms of every frame, and 9 ms every five seconds
/// once it was looked at first.
pub fn names() -> Vec<String> {
    use std::sync::atomic::{AtomicBool, Ordering};
    static SEEN: std::sync::Mutex<Option<(std::time::Instant, Option<u32>, Vec<String>)>> = std::sync::Mutex::new(None);
    static READING: AtomicBool = AtomicBool::new(false);
    let character = crate::layout::character();
    let seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let fresh = seen.as_ref().is_some_and(|(when, of, _)| when.elapsed().as_secs() < 5 && *of == character);
    if !fresh && !READING.swap(true, Ordering::AcqRel) {
        let read = move || {
            let names = read_names(&dirs());
            *SEEN.lock().unwrap_or_else(|e| e.into_inner()) = Some((std::time::Instant::now(), character, names));
            READING.store(false, Ordering::Release);
        };
        if std::thread::Builder::new().name("script-names".into()).spawn(read).is_err() {
            READING.store(false, Ordering::Release);
        }
    }
    seen.as_ref().filter(|(_, of, _)| *of == character).map(|(_, _, names)| names.clone()).unwrap_or_default()
}

/// The script files' names in these folders, the first folder's before a later one's of the same name, sorted.
fn read_names(dirs: &[PathBuf]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if !name.starts_with('.') && e.path().is_file() && !names.iter().any(|n| n.eq_ignore_ascii_case(&name)) {
                names.push(name);
            }
        }
    }
    names.sort_by_key(|n| n.to_lowercase());
    names
}

/// msvcr100's `iswspace` (the "C" locale's blanks, as the ao-msvc crate has them).
fn is_blank(c: i32) -> bool {
    matches!(c as u16, 0x09..=0x0d | 0x20 | 0xa0 | 0x1680 | 0x180e | 0x2000..=0x200a | 0x2028 | 0x2029 | 0x202f | 0x205f | 0x3000)
}

/// `String::GetUCChar` as `Tokenize` reads the text (not raw): a character written by its number counts as that
/// character; the end of the text is a NUL of one byte.
fn uc_char(text: &str, pos: usize) -> (i32, usize) {
    let Some(rest) = text.get(pos..).filter(|r| !r.is_empty()) else { return (0, 1) };
    if let Some((c, length)) = mao_net::chat::numbered_character(rest) {
        return (c as i32, length);
    }
    let c = rest.chars().next().unwrap_or('\0');
    (c as i32, c.len_utf8())
}

/// Utils.dll's `String::Tokenize` (the ao-utils port's `tokenize`): the text cut at blanks, a piece that begins with
/// a double quote running to a quote that a blank or the end follows, its quotes kept (a quote inside a word, or one
/// not followed by a blank, is part of the word). With `max_tokens` above 0 the last piece holds the rest of the text.
pub fn tokenize(text: &str, max_tokens: i32) -> Vec<String> {
    let mut tokens: Vec<String> = Vec::new();
    let size = text.len();
    if size == 0 {
        return tokens;
    }
    let (mut in_quote, mut start, mut pos) = (false, 0usize, 0usize);
    loop {
        let (c, length) = uc_char(text, pos);
        let mut boundary = false;
        if !in_quote && pos == start && pos != size && is_blank(c) {
            start += length;
        } else if pos < size && c == i32::from(b'"') {
            if !in_quote {
                if pos == start {
                    in_quote = true;
                } else {
                    boundary = true;
                }
            } else if pos == size - 1 || is_blank(uc_char(text, pos + length).0) {
                in_quote = false;
                tokens.push(text[start..pos + length].to_string());
                start = pos + length;
            } else {
                boundary = true;
            }
        } else {
            boundary = true;
        }
        if boundary {
            if pos == size || (!in_quote && is_blank(c)) {
                if pos != start {
                    tokens.push(text[start..pos].to_string());
                }
                start = pos + length;
            }
            if tokens.len() as i32 == max_tokens.wrapping_sub(1) {
                if pos < size {
                    tokens.push(text[start.min(size)..].to_string());
                }
                break;
            }
        }
        pos += length;
        if pos > size {
            break;
        }
    }
    tokens
}

/// The words of a command line ([`tokenize`]); the first is the script's name, its slashes taken out.
pub fn words(line: &str) -> Vec<String> {
    let mut words: Vec<String> = tokenize(line, -1);
    if let Some(first) = words.first_mut() {
        *first = first.replace('/', "");
    }
    words
}

/// A script's text as the lines to run, with the command line's words put in.
pub fn lines(text: &str, words: &[String]) -> Vec<String> {
    text.lines().filter(|l| !l.is_empty() && !l.starts_with('#')).map(|l| fill(l, words)).collect()
}

/// One line's `%N` filled in (see the module's note for the two-character rule).
fn fill(line: &str, words: &[String]) -> String {
    let mut line: Vec<u8> = line.as_bytes().to_vec();
    let mut from = 0;
    while let Some(at) = line[from.min(line.len())..].iter().position(|&b| b == b'%').map(|p| p + from) {
        from = at + 1;
        if !line.get(at + 1).is_some_and(u8::is_ascii_digit) {
            continue;
        }
        let digits: String = line[at + 1..].iter().take_while(|b| b.is_ascii_digit()).map(|&b| b as char).collect();
        let number = digits.parse::<usize>().unwrap_or(usize::MAX);
        let word = words.get(number).map(|w| w.as_bytes().to_vec()).unwrap_or_default();
        line.splice(at..at + 2, word);
    }
    String::from_utf8_lossy(&line).into_owned()
}

/// The lines of the script a command line names (what was typed, with or without its slash), from `dirs`.
pub fn load_from(dirs: &[PathBuf], line: &str) -> Result<Vec<String>, Problem> {
    if line.len() >= LINE_LIMIT {
        return Err(Problem::LineTooLong);
    }
    let words = words(line);
    let name = words.first().cloned().unwrap_or_default();
    // (a name is a file's name in the folder, nothing more)
    let plain = !name.is_empty() && !name.contains(['\\', ':']) && name != "." && name != "..";
    let Some(path) = dirs.iter().map(|d| d.join(&name)).find(|p| plain && p.is_file()) else { return Err(Problem::NotFound(name)) };
    let bytes = std::fs::read(&path).map_err(|_| Problem::NotFound(name))?;
    if bytes.is_empty() {
        return Err(Problem::Empty);
    }
    if bytes.len() > FILE_LIMIT {
        return Err(Problem::TooBig);
    }
    Ok(lines(&String::from_utf8_lossy(&bytes), &words))
}

pub fn load(line: &str) -> Result<Vec<String>, Problem> {
    load_from(&dirs(), line)
}

/// The queued lines of the scripts being run.
#[derive(Debug, Default)]
pub struct Runner {
    lines: Vec<String>,
    at: usize,
    /// A `/delay` being waited out: the seconds gone and wanted.
    waiting: Option<(f32, f32)>,
    /// The scripts queued since the queue was last empty, by name in lower case: one of them is not queued again until
    /// the queue has run out, so a script that names itself (or two that name each other) runs once, not for ever. Not
    /// the original's (FUN_100b1517 queues whatever it is given): docs/research/MULTIBOXING.md, option G.
    names: Vec<String>,
}

impl Runner {
    pub fn add(&mut self, lines: Vec<String>) {
        self.lines.extend(lines);
    }

    /// A script's lines queued under its name; false (nothing queued) when a script of that name is queued already.
    pub fn add_named(&mut self, name: &str, lines: Vec<String>) -> bool {
        let name = name.to_lowercase();
        if self.names.contains(&name) {
            return false;
        }
        self.names.push(name);
        self.add(lines);
        true
    }

    #[cfg(test)]
    pub fn running(&self) -> bool {
        self.at < self.lines.len()
    }

    /// A frame of `dt` seconds: the line to carry out now, if any.
    pub fn tick(&mut self, dt: f32) -> Option<String> {
        let Some(line) = self.lines.get(self.at) else {
            self.lines.clear();
            self.at = 0;
            self.waiting = None;
            self.names.clear();
            return None;
        };
        if line.get(..7).is_some_and(|p| p.eq_ignore_ascii_case("/delay ")) {
            match &mut self.waiting {
                // (the frame the delay is met only starts it)
                None => {
                    let ms: i32 = line[7..].trim().split(|c: char| !c.is_ascii_digit() && c != '-').next().and_then(|n| n.parse().ok()).unwrap_or(0);
                    self.waiting = Some((0.0, ms as f32 / 1000.0));
                }
                Some((gone, wanted)) => {
                    *gone += dt;
                    if *wanted <= *gone {
                        self.at += 1;
                        self.waiting = None;
                    }
                }
            }
            return None;
        }
        self.at += 1;
        Some(line.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The names in the folders: none beginning with a dot, no folder, the first folder's when two have one name, sorted
    /// whatever the case.
    #[test]
    fn the_script_names_are_read_from_the_folders() {
        let base = std::env::temp_dir().join(format!("mao-script-names-{}", std::process::id()));
        let (one, two) = (base.join("one"), base.join("two"));
        for (dir, files) in [(&one, &["b", ".hidden", "Attack"][..]), (&two, &["attack", "c"][..])] {
            std::fs::create_dir_all(dir.join("folder")).unwrap();
            for f in files {
                std::fs::write(dir.join(f), "/s hi").unwrap();
            }
        }
        assert_eq!(read_names(&[one, two, base.join("none")]), vec!["Attack", "b", "c"]);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_scripts_lines_take_the_command_lines_words() {
        let w = words("/greet Zed  there");
        assert_eq!(w, ["greet", "Zed", "there"]);
        // (`String::Tokenize`: a quoted piece is one word, quotes and all; a quote inside a word, or one a blank does
        // not follow, does not close it)
        assert_eq!(words("/greet \"Big Zed\" there"), ["greet", "\"Big Zed\"", "there"]);
        assert_eq!(tokenize("a\"b c \"d e\"f g\" \"open end", -1), ["a\"b", "c", "\"d e\"f g\"", "\"open end"]);
        // (a blank written by its number is a blank to it, as `GetUCChar` reads it)
        assert_eq!(tokenize("one&#32;two three", -1), ["one", "two", "three"]);
        assert_eq!(tokenize("  one two three", 2), ["one", "two three"]);
        let text = "# a comment\r\n/say hello %1, %2!\r\n\r\n/me runs %0 for %3%1\n/say 100%% of %12 and %x\n";
        assert_eq!(lines(text, &w), ["/say hello Zed, there!", "/me runs greet for %1", "/say 100%% of 2 and %x"]);
        // (after a word is put in, the looking goes on one character further: a `%N` that slid into the place of one
        // filled with nothing is passed by, as the original passes it)
        assert_eq!(fill("%3 %1", &w), " Zed");
        // (a word put in is looked through again from its second character on)
        assert_eq!(fill("%1", &["s".into(), "a%2".into(), "b".into()]), "ab");
    }

    #[test]
    fn a_script_is_found_by_its_name_in_the_folders() {
        let dir = std::env::temp_dir().join(format!("mao-scripts-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("hello"), "/say hi %1\n/delay 500\n/say bye\n").unwrap();
        std::fs::write(dir.join("nothing"), "").unwrap();
        std::fs::write(dir.join("big"), vec![b'x'; FILE_LIMIT + 1]).unwrap();
        let dirs = [dir.join("missing"), dir.clone()];
        assert_eq!(load_from(&dirs, "/hello Zed"), Ok(vec!["/say hi Zed".to_string(), "/delay 500".to_string(), "/say bye".to_string()]));
        assert_eq!(load_from(&dirs, "hello"), Ok(vec!["/say hi ".to_string(), "/delay 500".to_string(), "/say bye".to_string()]));
        assert_eq!(load_from(&dirs, "/nosuch a b"), Err(Problem::NotFound("nosuch".into())));
        assert_eq!(load_from(&dirs, "/nothing"), Err(Problem::Empty));
        assert_eq!(load_from(&dirs, "/big"), Err(Problem::TooBig));
        assert_eq!(load_from(&dirs, &format!("/hello {}", "x".repeat(LINE_LIMIT))), Err(Problem::LineTooLong));
        assert_eq!(load_from(&dirs, "/..\\hello"), Err(Problem::NotFound("..\\hello".into())));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_line_a_frame_and_delays_are_waited_out() {
        let mut r = Runner::default();
        assert_eq!(r.tick(0.1), None);
        r.add(vec!["/say one".into(), "/DELAY 250".into(), "/say two".into()]);
        assert!(r.running());
        assert_eq!(r.tick(0.1).as_deref(), Some("/say one"));
        // (the delay: the frame it is met, then frames until a quarter of a second has gone)
        assert_eq!((r.tick(0.1), r.tick(0.1), r.tick(0.1)), (None, None, None));
        assert_eq!(r.tick(0.1), None);
        assert_eq!(r.tick(0.1).as_deref(), Some("/say two"));
        assert!(!r.running());
        assert_eq!(r.tick(0.1), None);
        // (another script's lines go after those still to run)
        r.add(vec!["a".into()]);
        r.add(vec!["b".into()]);
        assert_eq!((r.tick(0.1).as_deref(), r.tick(0.1).as_deref()), (Some("a"), Some("b")));
    }

    /// A script that names itself, by its last line, is not queued again: it runs once. Once the queue has run out it
    /// can be started again.
    #[test]
    fn a_script_does_not_queue_itself_again() {
        let mut r = Runner::default();
        assert!(r.add_named("Loop", vec!["/say round".into(), "/loop".into()]));
        assert_eq!(r.tick(0.1).as_deref(), Some("/say round"));
        assert_eq!(r.tick(0.1).as_deref(), Some("/loop"));
        // (the chat window hands the line back as a script command: refused, any case)
        assert!(!r.add_named("loop", vec!["/say round".into(), "/loop".into()]));
        assert_eq!(r.tick(0.1), None);
        assert!(!r.running());
        // (another script while one runs is queued as before)
        assert!(r.add_named("other", vec!["x".into()]));
        assert_eq!(r.tick(0.1).as_deref(), Some("x"));
        assert_eq!(r.tick(0.1), None);
        assert!(r.add_named("loop", vec!["/say again".into()]));
        assert_eq!(r.tick(0.1).as_deref(), Some("/say again"));
    }
}
