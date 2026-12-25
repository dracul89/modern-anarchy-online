//! The chat commands of the original game (the list its input line offers when a `/` is typed) and what this client does with
//! them: a typed line becomes a [`Parsed`].

/// Every command the original's input line lists for a player, in its order (the case is the original's). The original
/// lists the files of its `scripts` folder among them (FUN_100a44e8): those are read where they are
/// (`crate::scripts::names`, [`suggest_with`]), not written here. (Until 2026-11-12 the script files of one install,
/// `aliens` to `MapMarker`, stood in this list.)
pub const COMMANDS: &[&str] = &[
    "afk", "anon", "assist", "bank", "born", "bug", "camp", "cc", "ch", "char&viewdist",
    "chardist", "close", "duel", "dvalue", "emote", "filter", "follow", "fxscript", "g", "gfx", "group", "help", "ignore",
    "inspect", "invite", "items", "kick", "leave", "lft", "list", "macro", "me", "name", "o", "open", "option",
    "org", "petduel", "petition", "played", "quit", "r", "raid", "reclaim", "reply", "rp", "s", "say", "script", "selectself", "setoption", "shop", "shout",
    "showfile", "start", "stuck", "t", "team", "tell", "terminate", "text", "tipoftheday", "toggle", "tower", "version", "viewdist", "voice", "w", "waypoint", "whisper",
];

/// The emotes (GUI.dll's table at 0x101bae30, FUN_100b2fc3 looks a name up in it, any case): each name's place, from 1, is
/// its `AbstractAnimID`; FUN_100b348c makes `/<name>` a command for each, and `/emote <name>` takes them too.
pub const EMOTES: [&str; 70] = [
    "prostrate", "angry", "apachi", "applause", "itch", "backflip", "ballet", "blowkiss", "bow", "bulge", "chicken", "cross", "crossarm",
    "adjust", "curt", "disco", "drink", "eat", "fblock", "fishsize", "flamenco", "flip", "giggle", "gloat", "greet", "italian", "kneel",
    "laugh-b", "laugh-s", "legshake", "lookout", "moon", "nod", "nono", "pointba", "pointfor", "pointlef", "pointrig", "pointup", "pray",
    "puke", "pulp", "read", "rocky", "salute", "scared", "scratch", "shake", "shrug", "slap", "speech", "spit", "strong1", "strong2",
    "strong3", "strong4", "surprised", "surrender", "swroyal", "thinker", "thumbs", "wave", "ymca", "kiss", "kisslow", "kisshigh", "hug",
    "sleep", "lounge", "facepalm",
];

/// FUN_100b2fc3: an emote's `AbstractAnimID` by name (0 for none).
pub fn emote_id(name: &str) -> u32 {
    EMOTES.iter().position(|e| e.eq_ignore_ascii_case(name)).map_or(0, |i| i as u32 + 1)
}

/// A one-line description of the commands this client carries out (for `/help`).
pub const IMPLEMENTED: &[(&str, &str)] = &[
    ("tell <name> <text>", "a private message; without the text, a window for talking with that character; alone, one with your target"),
    ("%t %f %m", "in a line you send: the name of your target, of the one you fight, your own (%% for a percent sign)"),
    ("macro <name> <command>", "a macro: a name and a chat line, to drop on a hotbar slot; a press runs the line"),
    ("script <file> [words]", "run a file of chat lines from the scripts folder (also /<file>); %1, %2 in it are the words, /delay <ms> waits"),
    ("filter list|add|del|enable|disable|clear", "hide the lines of chat groups that a pattern matches"),
    ("dvalue <name> [value]", "show or set one of the original's stored settings"),
    ("played", "the time here, in Greenwich and in the game, the date, and from the server the time played"),
    ("born", "when the character was made, from the server"),
    ("team loot [all|leader|alpha]", "the team's loot order asked for, or set by its leader"),
    ("raid create|locks|list|listlocal", "make a raid of your team (its leader's to do), ask for your raid locks, list the raid or the team; the raid's window is /open raid"),
    ("start <http address>", "open a web address outside the game"),
    ("afk [text]", "away from the keyboard: tells are answered with the text; alone, a box for the text, or back when away; /afk status"),
    ("t <text>", "your team's channel"),
    ("duel", "ask the targeted player to duel; /duel accept, reject, stop or draw answer and end one"),
    ("petduel", "ask the targeted player for a duel of pets; /petduel accept, reject or stop answer and end one"),
    ("ch <group>", "the group this chat window's plain lines go to (the start of its name is enough)"),
    ("group <group> <text>", "one line to a group (also /g)"),
    ("reply <text>", "answer the last tell (also /r)"),
    ("o <text>", "your organization's channel"),
    ("org <command>", "the organization's commands: info, ranks, contract, history, tax, bank, invite, kick, promote, demote ... (/org help)"),
    ("items", "asks the server for the list of the account's items"),
    ("say <text>", "speak to the people around (plain text too); /shout or /s shouts, /whisper or /w whispers, /me emotes"),
    ("emote <name>", "do an emote (also /<name>: /wave, /bow, /dance-like ones such as /disco; sleep and lounge sitting)"),
    ("voice <sound name>", "speak a voice line (heal, help, inc, no, run, yes) to the people around"),
    ("befriend <name>", "put a character on your friends list (L shows it)"),
    ("ignore [name|list]", "hide a character's tells and channel lines (again: show them; alone: the target; list: who is ignored)"),
    ("camp", "sit down to log out (stand up or move to cancel)"),
    ("follow", "walk after the target (again, or any movement key: stop)"),
    ("inspect", "the target's info page"),
    ("open <window>", "show a window (inventory, stats, skills, ncu, friends, programs, perks, help, map, ...)"),
    ("close [window]", "hide a window, or all of them"),
    ("waypoint <x> <z>", "walk to a place (any movement key stops)"),
    ("selectself", "target your own character"),
    ("setoption [name value]", "a setting of the client; alone, the list"),
    ("chardist [n]", "how far characters are drawn (0 for all)"),
    ("viewdist [n]", "how far the world is seen (200 to 4000)"),
    ("quit", "leave the client"),
    ("text <text>", "the text as a line of your own chat, sent to nobody"),
    ("showfile <file>", "a help file of the game in the info window (Action window.html, combat.html, ...)"),
    ("tipoftheday", "the next tip of the day in the info window; /tipoftheday prev the one before"),
    ("toggle <window>", "shows the window if it is hidden, hides it if it is shown"),
    ("messagebox <text>", "a box with the text"),
    ("petition", "the petition window"),
    ("invite <name>", "asks the character into your private chat group; /kick <name> puts one out, /leave <name> leaves that character's group"),
    ("assist [name]", "fights whomever your target (or the character named) is fighting"),
    ("damage", "the damage meter (also /dps)"),
    ("tracker", "the mission tracker: pick a mission, see its steps and reward"),
    ("crafting [text]", "the tradeskill guide: what the game's items and books say about making things"),
    ("find <part of a name>", "where a thing is, on any of your characters this client has played"),
    ("implants", "the implant designer and twinking guide: clusters for each place, what the set adds and asks, the order to put it in (also /twink)"),
    ("bagrules", "the bag rules: which bags new items (loot, purchases, rewards) go into, and Sort now"),
    ("bankrules", "the bank rules: which items go into the bank while it is open, and Deposit now"),
    ("healer", "the healer window: the team's and raid's health, a click on a member casts your heal at it"),
    ("allbags", "everything you carry in one window: the inventory and every bag, narrowed by name or kind"),
    ("buffs", "the buff watch: the time left of the nano programs you chose to watch, a warning before one ends, and who in your team lacks one (also /buffwatch)"),
    ("search [text]", "the search bar: windows, items, nano programs, settings, commands, friends and places by a few letters (also its key, Ctrl+K)"),
    ("help", "this list"),
    ("version", "asks the server for its version"),
];

/// The help topics `/help <topic>` knows and their pages (GUI.dll's command interpreter FUN_100a4d15 fills its topic map
/// with them, in this order).
const HELP_TOPICS: &[(&str, &str)] = &[
    ("org", "OrganisationCommands.html"),
    ("petition", "Petition Commands.html"),
    ("pet", "Pet Commands.html"),
    ("emote", "Social Moves Commands.html"),
    ("macro", "Macrocommands.html"),
    ("script", "Script Commands.html"),
    ("chat", "chatcommands.html"),
    ("team", "Team Commands.html"),
    ("misc", "MiscellaneousCommands.html"),
    ("list", "listcommand.html"),
    ("camera", "CameraHelp.html"),
    ("actionbar", "actionbarhelp.html"),
    ("towers", "TowerHelp.html"),
    ("voices", "Voicecommands.html"),
    ("perks", "Perks.html"),
    ("perk", "Perks.html"),
    ("factions", "FactionsHelp.html"),
    ("shadowlevel", "ShadowLevel.html"),
    ("raid", "RaidCommands.html"),
];

/// The help page `/help` shows in the info view (GUI.dll FUN_100b7345): with no topic `helpcommands.html`, else the
/// topic's page (FUN_100bc42f's lookup in the interpreter's map; matched here without regard to case, a guess); none for
/// a topic it does not know.
pub fn help_file(topic: Option<&str>) -> Option<&'static str> {
    match topic {
        None => Some("helpcommands.html"),
        Some(t) => HELP_TOPICS.iter().find(|h| h.0.eq_ignore_ascii_case(t)).map(|h| h.1),
    }
}

/// What a typed line asks for.
#[derive(Clone, Debug, PartialEq)]
pub enum Parsed {
    /// Nothing typed.
    Empty,
    /// A private message to a character; with no text, the window for talking with the character (FUN_100ba8d5 sends
    /// the empty text on, and FUN_10089940 opens the tell window for it).
    Tell { name: String, text: String },
    /// An answer to the last tell.
    Reply { text: String },
    /// `/ch <group name>`: the window's output group. `word` is the command as typed.
    Output { word: String, name: String },
    /// `/group <group name> <text>` (`/g`): a line to a group.
    Group { word: String, name: String, text: String },
    /// `/t <text>`: a line to the team's channel.
    Team { text: String },
    /// `/duel`: challenge the target (`None`), or `accept` (1), `reject` (2), `stop` (3), `draw` (4).
    Duel { what: Option<u32> },
    /// `/petduel`: challenge the target to a duel of pets (`None`), or `accept` (1), `reject` (2), `stop` (3).
    PetDuel { what: Option<u32> },
    /// `/befriend <name>`: a character to put on the friends list.
    Befriend { name: String },
    /// `/ignore <name>`, `/ignore list`, or `/ignore` alone for the target (FUN_100bafeb): hide a character's tells
    /// and channel lines.
    Ignore { name: String },
    /// `/viewdist <percent>` (GUI.dll FUN_100b69a7): the `ViewDistance` preference, the number (`atof`) times 0.01;
    /// none when nothing follows the command.
    ViewDist { share: Option<f32> },
    /// `/chardist <n>` (FUN_100b68dc): the `DisplayCharViewDistance` value (`atol`); none when nothing follows.
    CharDist { distance: Option<i32> },
    /// A command given fewer pieces than it wants: "Error: To few arguments" in the original's words (FUN_1009bad0 in
    /// colour 0x51).
    TooFewArguments,
    /// `/follow`: walk after the current target (again: stop).
    Follow,
    /// `/inspect <a character's number>` (GUI.dll FUN_100b280d): ask for what that character wears. The info page's
    /// "Inspect Equipment" link is this command.
    InspectEquipment { id: u32 },
    /// `/text`: a line of one's own chat.
    Text { text: String },
    /// `/showfile`: a file for the info view.
    ShowFile { file: String },
    /// `/tipoftheday`: the next tip, or the one before.
    TipOfTheDay { previous: bool },
    /// `/toggle`: a window shown or hidden, whichever it is not.
    Toggle { name: String },
    /// `/messagebox`: a box with a message.
    MessageBox { text: String },
    /// `/invite` (3), `/kick` (4), `/leave` (5): a private chat group's request by a character's name.
    PrivateByName { what: u8, name: String },
    /// `/cc <words>`: a command for the chat server.
    Cc { words: Vec<String> },
    /// `/rp`: the role-playing mark turned over.
    RolePlay,
    /// `/name <new name>`: a request to have the character renamed.
    NameRequest { name: String },
    /// `/gfx enable|disable <number>`: an effect template switched on or off.
    Gfx { on: bool, number: i32 },
    /// `/bug`: the original's report to its makers, which this client does not send.
    Bug,
    /// A command that, as written, does nothing in the original either.
    Nothing,
    /// `/assist`: fight the target's (or the named one's) opponent.
    Assist { name: Option<String> },
    /// `/open <window>` and `/close [window]`: show or hide a window (`close` alone hides them all).
    Window { name: String, open: bool },
    /// `/waypoint <x> <z>`: walk to a place.
    Waypoint { x: f32, z: f32 },
    /// `/fxscript <script> [parameters] #`: an effect script of the game's `cd_image/twk` folder run (GUI.dll
    /// FUN_100b70be): the line as the script engine's signal takes it, `/fxscript <script> <parameters>`.
    FxScript { line: String },
    /// `/selectself`: target the character itself.
    SelectSelf,
    /// `/setoption [name value]`: a setting of the client (alone: the list).
    SetOption { name: String, value: String },
    /// `/camp`: sit down to log out.
    Camp,
    /// `/perf`: the performance overlay shown or hidden.
    Perf,
    /// `/pet [<pet> ...|all] <command> [<argument>]` (Gamecode FUN_100542ad): `pet_line`.
    Pet { line: PetLine },
    /// `/tower <the rest of the line>` (GUI.dll FUN_100b375a): `net.rs` carries it out, which knows the target.
    Tower { rest: String },
    /// `/stuck`, `/anon`, `/list` and `/shop`: commands the server carries out (GUI.dll's `CCFanatic_c` list, FUN_100b4001, each
    /// sent as its text by FUN_100b36da: the line without its slash).
    Server { text: String },
    /// `/emote <name>` or `/<name>`: an emote (a social action, its `AbstractAnimID`; GUI.dll FUN_100b30bf).
    Social { id: u32 },
    /// `/emote` with a name that is none (FUN_100b30bf: "Error: No emote named '<name>'").
    NoEmote(String),
    /// `/voice <sound name>`: a voice line spoken (GUI.dll FUN_100b88b1; the name its first word).
    Voice { line: String },
    /// `/quit`: leave the client.
    Quit,
    /// `/afk [text]`: away from the keyboard (`afk.rs`).
    Afk { text: String },
    /// `/macro <name> <command>` (`macros.rs`).
    Macro { name: String, command: String },
    /// `/script <file> [words]`: the line after the command (`scripts.rs`).
    Script { line: String },
    /// `/dvalue <name> [value]`: a stored setting shown, or set (GUI.dll FUN_100b7716).
    DValue { name: String, value: Option<String> },
    /// `/filter <what> [rest]` (`chatfilter.rs`).
    Filter { what: String, rest: String },
    /// `/start <address>` (GUI.dll FUN_100ba073).
    Start { address: String },
    /// `/played` (GUI.dll FUN_100b2906): the time and date said, then the server asked for the time played.
    Played,
    /// `/born`: the server asked when the character was made.
    Born,
    /// `/org <command> [text]`: the organization's commands (`orgcommands.rs`).
    OrgCommand { text: String },
    /// `/items`, `/items list`: the server asked for the account's items.
    ItemsList,
    /// `/team [loot [all|leader|alpha]]` (Gamecode FUN_1003fe10): its words, in small letters.
    TeamCommand { words: Vec<String> },
    /// `/raid <create|list|listlocal|move|lootaccess|locks> ...` (Gamecode FUN_1003fe10; `raidcommands.rs`): the
    /// words after it, as typed.
    RaidCommand { text: String },
    /// `/bank <open|close|info>` (Gamecode FUN_1003fe10): its first word.
    Bank { word: String },
    /// `/char&viewdist <characters> <percent>` (GUI.dll FUN_100b6a54): both distances, as `/chardist` and `/viewdist`.
    BothDist { characters: i32, share: f32 },
    /// A line for the organization channel.
    Org { text: String },
    /// Plain speech or /say, /shout, /whisper, /me: vicinity chat.
    Vicinity { command: &'static str, text: String },
    /// `/help [topic]` (GUI.dll FUN_100b7345): the topic word, if one was typed.
    Help { topic: Option<String> },
    /// `/version`.
    Version,
    /// A command of the original's list this client does not carry out yet.
    Unsupported(String),
    /// A word that is not a command of the original.
    Unknown(String),
    /// A command missing something (the usage line).
    Usage(&'static str),
}

/// The commands that begin with what has been typed after the `/` (the first word only), in the original's order; empty once the
/// first word is complete and followed by a space.
pub fn suggest(input: &str) -> Vec<&'static str> {
    let Some(rest) = input.strip_prefix('/') else { return Vec::new() };
    if rest.contains(char::is_whitespace) {
        return Vec::new();
    }
    let prefix = rest.to_lowercase();
    COMMANDS.iter().copied().filter(|c| c.to_lowercase().starts_with(&prefix)).collect()
}

/// [`suggest`] with the script files there are among the commands, as the original lists them: by name, the case
/// not counting; a file named as a command is not listed twice.
pub fn suggest_with(input: &str, scripts: &[String]) -> Vec<String> {
    let Some(rest) = input.strip_prefix('/') else { return Vec::new() };
    if rest.contains(char::is_whitespace) {
        return Vec::new();
    }
    let prefix = rest.to_lowercase();
    let mut all: Vec<String> = suggest(input).into_iter().map(str::to_string).collect();
    all.extend(scripts.iter().filter(|s| s.to_lowercase().starts_with(&prefix) && !COMMANDS.iter().any(|c| c.eq_ignore_ascii_case(s))).cloned());
    all.sort_by_key(|c| c.to_lowercase());
    all
}

/// The command with this name (any case), as the original writes it.
/// Commands of this client's own, beyond the original's list.
/// `/pet` is Gamecode's own (FUN_100542ad), not in the input line's list, but the control center's Pets menu runs it.
pub const EXTRA: &[&str] = &["befriend", "pet", "perf", "damage", "dps", "find", "messagebox", "perks", "perk", "crafting", "craft", "tracker", "search", "implants", "twink", "bagrules", "bankrules", "healer", "allbags", "buffs", "buffwatch"];

/// `/pet`'s commands that take no argument and their `PetCommand` numbers (Gamecode FUN_100542ad's first table).
pub const PET_COMMANDS: &[(&str, u32)] = &[
    ("follow", 1), ("behind", 2), ("survive", 3), ("wait", 4), ("guard", 6), ("attack", 7), ("terminate", 10), ("free", 11), ("report", 14), ("heal", 12),
];

/// `/pet`'s commands that take one: the word after them (FUN_100542ad's second table).
pub const PET_ARGUMENT_COMMANDS: &[(&str, u32)] = &[("cycle", 5), ("social", 9), ("rename", 15), ("chat", 16), ("script", 17)];

/// The socials a pet is told to do (`/pet social <name>`): the value sent is the place in this list from 1 (the table at
/// Gamecode 0x1015fbd8, which FUN_100541b7 looks the name up in without regard to case).
pub const PET_SOCIALS: [&str; 70] = [
    "prostrate", "angry", "apachi", "applause", "itch", "backflip", "ballet", "blowkiss", "bow", "bulge", "chicken", "cross", "crossarm", "adjust",
    "curt", "disco", "drink", "eat", "fblock", "fishsize", "flamenco", "flip", "giggle", "gloat", "greet", "italian", "kneel", "laugh-b", "laugh-s",
    "legshake", "lookout", "moon", "nod", "nono", "pointba", "pointfor", "pointlef", "pointrig", "pointup", "pray", "puke", "pulp", "read", "rocky",
    "salute", "scared", "scratch", "shake", "shrug", "slap", "speech", "spit", "strong1", "strong2", "strong3", "strong4", "surprised", "surrender",
    "swroyal", "thinker", "thumbs", "wave", "ymca", "kiss", "kisslow", "kisshigh", "hug", "sleep", "lounge", "facepalm",
];

/// A `/pet` line as Gamecode's FUN_100542ad reads it: the pets it names, the command, its value and its text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PetLine {
    /// The pets' names as typed (none: every pet, or for a rename the selected target; `all` first: every pet).
    pub names: Vec<String>,
    pub command: u32,
    /// `cycle`'s 1 (`a...`) or 0 (`w...`); `social`'s place in [`PET_SOCIALS`].
    pub value: u32,
    /// `rename`'s name, `chat`'s line, `script`'s name.
    pub text: String,
}

/// FUN_100542ad: the words (one in double quotes may hold spaces); a last word that is a command without an argument is the
/// command, else the last is the argument of the word before it, which must be a command that takes one (`cycle`: a word
/// starting with `a` or `w`; `social`: one of [`PET_SOCIALS`]); the words before are the pets' names. Anything else sends
/// nothing.
pub fn pet_line(text: &str) -> Option<PetLine> {
    let mut words: Vec<String> = Vec::new();
    let mut rest = text.trim_start();
    while !rest.is_empty() {
        let (word, after) = match rest.strip_prefix('"') {
            Some(quoted) => quoted.split_once('"').unwrap_or((quoted, "")),
            None => rest.split_once(char::is_whitespace).unwrap_or((rest, "")),
        };
        words.push(word.to_string());
        rest = after.trim_start();
    }
    let find = |table: &[(&str, u32)], word: &str| table.iter().find(|c| c.0.eq_ignore_ascii_case(word)).map(|c| c.1);
    let last = words.pop()?;
    if let Some(command) = find(PET_COMMANDS, &last) {
        return Some(PetLine { names: words, command, value: 0, text: String::new() });
    }
    let command = find(PET_ARGUMENT_COMMANDS, &words.pop()?)?;
    let (value, text) = match command {
        5 => (match last.chars().next()?.to_ascii_lowercase() {
            'a' => 1,
            'w' => 0,
            _ => return None,
        }, String::new()),
        9 => (PET_SOCIALS.iter().position(|s| s.eq_ignore_ascii_case(&last))? as u32 + 1, String::new()),
        _ if last.is_empty() => return None,
        _ => (0, last),
    };
    Some(PetLine { names: words, command, value, text })
}

/// The names a sent line's `%` arguments stand for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Names {
    /// The player's own character.
    pub own: String,
    /// The selected target and the one fought.
    pub target: Option<String>,
    pub fighting: Option<String>,
}

/// `ChatGUIModule_c::ExpandChatTextArgs` 0x100866c6, which every command that sends text runs it through: `%t` is the
/// target's name, `%f` the name of the one fought, `%m` the player's own, `%%` a percent sign; any other `%x` and a
/// `%` at the end stay as they are. Without a target the original puts its own words there, marked up as text
/// (`&lt;no target&gt;`).
pub fn expand(text: &str, names: &Names) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('%') => out.push('%'),
            Some('f') => out.push_str(names.fighting.as_deref().unwrap_or("&lt;no fighting target&gt;")),
            Some('m') => out.push_str(&names.own),
            Some('t') => out.push_str(names.target.as_deref().unwrap_or("&lt;no target&gt;")),
            Some(other) => {
                out.push('%');
                out.push(other);
            }
            None => out.push('%'),
        }
    }
    out
}

/// `/cc` alone: the line FUN_100ba6f4 gives when its command has fewer than two pieces (a fixed line of the program's,
/// no text of the game's), in this client's words.
const CC_SYNTAX: &str = "That is not valid syntax.";

/// The CRT's `strtoul(text, NULL, 10)` on a 32-bit `unsigned long`: blanks skipped, a sign, the digits up to the first
/// other character (0 when there are none), ULONG_MAX on overflow, a minus negating the value.
fn strtoul10(text: &str) -> u32 {
    let t = text.trim_start();
    let (negative, digits) = match t.as_bytes().first() {
        Some(b'-') => (true, &t[1..]),
        Some(b'+') => (false, &t[1..]),
        _ => (false, t),
    };
    let mut value: u64 = 0;
    for b in digits.bytes().take_while(u8::is_ascii_digit) {
        value = value * 10 + u64::from(b - b'0');
        if value > u64::from(u32::MAX) {
            return u32::MAX;
        }
    }
    if negative { (value as u32).wrapping_neg() } else { value as u32 }
}

fn known(word: &str) -> Option<&'static str> {
    COMMANDS.iter().chain(EXTRA).copied().find(|c| c.eq_ignore_ascii_case(word))
}

/// The first argument of a group command and what follows it: a word, or several in quotes (kept, as the original's
/// arguments keep them).
fn group_name(text: &str) -> Option<(&str, &str)> {
    let text = text.trim();
    let end = match text.strip_prefix('"') {
        Some(rest) => rest.find('"').map_or(text.len(), |n| n + 2),
        None => text.find(char::is_whitespace).unwrap_or(text.len()),
    };
    (end > 0).then(|| (&text[..end], text[end..].trim()))
}

/// How many pieces the original cuts a command's line into (GUI.dll's registrations, FUN_100bb3e0, FUN_100b2ac9
/// and FUN_100b4001, hand the number to FUN_100a3c6a; the runner FUN_100a3d83 gives it to `String::Tokenize`,
/// Utils.dll 0x1000e2a6): the line is cut at blanks until one piece fewer than the number is had, and **all that
/// is left is the last piece**, blanks and all. So `/name`, with 2, gets everything after the command as one
/// piece, and `/tell`, with 3, the name and then the whole text. -1 is no limit (`/cc`). A piece that begins with a
/// double quote runs to the next quote that a blank or the line's end follows, and keeps its quotes.
///
/// Read on 2026-11-16, after a live `/name` showed the first word alone was being sent; FUN_100b348c's and the
/// rest of FUN_100b2ac9's and FUN_100b4001's on 2026-11-19 (`/anon`, `/terminate`, `/version`, `/rp`, `/reclaim`;
/// FUN_100b348c gives `/<emote>` 1 and `/emote` 2). `/org` and `/team` are registered by none of them: the input line
/// hands such a line whole to Gamecode's text commands (`N3Msg_TextCommand` 0x10017743 → FUN_1003fe10), which read
/// its words from a `strstream` with `>>` (FUN_10043ec8, FUN_100441b7): cut at blanks, as `split_whitespace` does.
#[cfg(test)]
pub const PIECES: &[(&str, i32)] = &[
    ("anon", 2), ("terminate", 1), ("version", -1), ("rp", 1), ("reclaim", 1),
    ("fxscript", 3), ("help", 2), ("selectself", 1), ("bug", 2), ("showfile", 2), ("tipoftheday", 2), ("option", 3), ("setoption", 3),
    ("dvalue", 3), ("open", 2), ("toggle", 2), ("close", 2), ("assist", 2), ("text", 2), ("camp", 1), ("quit", 1), ("chardist", 2),
    ("viewdist", 2), ("char&viewdist", 3), ("cc", -1), ("afk", 2), ("tell", 3), ("reply", 2), ("r", 2), ("petition", 2), ("name", 2),
    ("invite", 2), ("kick", 2), ("leave", 2), ("ignore", 2), ("voice", 2), ("macro", 3), ("petduel", 2), ("duel", 2), ("lft", 2),
    ("filter", 3), ("waypoint", 4), ("inspect", 2), ("emote", 2), ("gfx", 3), ("tower", 2),
];

/// C's `atol`: blanks, a sign and the digits at the start of `text`; 0 when there are none. (A number past the 32 bits
/// is held at their ends here.)
pub fn atol(text: &str) -> i32 {
    let t = text.trim_start();
    let (negative, digits) = match t.as_bytes().first() {
        Some(b'-') => (true, &t[1..]),
        Some(b'+') => (false, &t[1..]),
        _ => (false, t),
    };
    let n = digits.bytes().take_while(u8::is_ascii_digit).fold(0i64, |n, d| (n * 10 + (d - b'0') as i64).min(1 << 32));
    (if negative { -n } else { n }).clamp(i32::MIN as i64, i32::MAX as i64) as i32
}

/// C's `atof`: the longest number at the start of `text` (blanks, a sign, digits with a point, an exponent); 0 when
/// there is none.
pub fn atof(text: &str) -> f64 {
    let t = text.trim_start().as_bytes();
    let mut end = 0;
    if matches!(t.first(), Some(b'+' | b'-')) {
        end = 1;
    }
    let digits = |from: usize| from + t[from..].iter().take_while(|b| b.is_ascii_digit()).count();
    let whole = digits(end);
    let mut last = whole;
    let mut any = whole > end;
    if t.get(whole) == Some(&b'.') {
        let fraction = digits(whole + 1);
        any |= fraction > whole + 1;
        last = fraction;
    }
    if !any {
        return 0.0;
    }
    if matches!(t.get(last), Some(b'e' | b'E')) {
        let mut e = last + 1;
        if matches!(t.get(e), Some(b'+' | b'-')) {
            e += 1;
        }
        let exponent = digits(e);
        if exponent > e {
            last = exponent;
        }
    }
    std::str::from_utf8(&t[..last]).ok().and_then(|n| n.parse().ok()).unwrap_or(0.0)
}

/// `/viewdist`'s number as the `ViewDistance` preference: a float times the float 0.01 (FUN_100b69a7's
/// `_DAT_101bb800`).
pub fn view_share(text: &str) -> f32 {
    atof(text) as f32 * 0.01f64 as f32
}

/// The client's view distance for the original's `ViewDistance` preference: a share of 1000, the camera's far plane,
/// not under 50.2 (N3.dll 0x1001fc91), as the option window maps it.
pub fn view_distance_metres(share: f32) -> f32 {
    (share * 1000.0).max(50.2)
}

/// The client's character distance for the original's `DisplayCharViewDistance`: 5 to 80 as it is, 70 for anything
/// else (N3.dll 0x1001f964), as the option window maps it.
pub fn char_distance_metres(value: i32) -> f32 {
    if (5..=80).contains(&value) { value as f32 } else { 70.0 }
}

pub fn parse(line: &str) -> Parsed {
    let line = line.trim();
    if line.is_empty() {
        return Parsed::Empty;
    }
    let Some(rest) = line.strip_prefix('/') else { return Parsed::Vicinity { command: "say", text: line.to_string() } };
    let (word, text) = match rest.split_once(char::is_whitespace) {
        Some((w, t)) => (w, t.trim()),
        None => (rest, ""),
    };
    // (`/<emote>`: FUN_100b30bf takes the command's name without its slash)
    if emote_id(word) != 0 {
        return Parsed::Social { id: emote_id(word) };
    }
    let Some(command) = known(word) else { return Parsed::Unknown(word.to_string()) };
    match command.to_lowercase().as_str() {
        "tell" => {
            let (name, message) = match text.split_once(char::is_whitespace) {
                Some((n, m)) => (n, m.trim()),
                None => (text, ""),
            };
            // (FUN_100ba8d5 does nothing with fewer than two pieces: `/tell` alone)
            if name.is_empty() { Parsed::Nothing } else { Parsed::Tell { name: name.to_string(), text: message.to_string() } }
        }
        "reply" | "r" => {
            if text.is_empty() {
                Parsed::Usage("/reply <text>")
            } else {
                Parsed::Reply { text: text.to_string() }
            }
        }
        "ignore" => Parsed::Ignore { name: text.to_string() },
        "camp" => Parsed::Camp,
        "stuck" | "anon" | "list" | "shop" => Parsed::Server { text: rest.to_string() },
        "perf" => Parsed::Perf,
        // (this client's own tool windows: `extras.rs`)
        "damage" | "dps" => Parsed::Window { name: "damage".to_string(), open: true },
        "tracker" => Parsed::Window { name: "tracker".to_string(), open: true },
        // (`/crafting [text]`: the tradeskill guide, with that to look for)
        "crafting" | "craft" => Parsed::Window { name: format!("crafting {text}").trim().to_string(), open: true },
        // (`/find <part of a name>`: the item finder with that to look for; alone, the window)
        "find" => Parsed::Window { name: format!("find {text}").trim().to_string(), open: true },
        "implants" | "twink" => Parsed::Window { name: "implants".to_string(), open: true },
        "bagrules" => Parsed::Window { name: "bagrules".to_string(), open: true },
        "bankrules" => Parsed::Window { name: "bankrules".to_string(), open: true },
        "healer" => Parsed::Window { name: "healer".to_string(), open: true },
        "allbags" => Parsed::Window { name: "allbags".to_string(), open: true },
        "buffs" | "buffwatch" => Parsed::Window { name: "buffs".to_string(), open: true },
        // (`/search [text]`: the search bar, with that typed)
        "search" => Parsed::Window { name: format!("search {text}").trim().to_string(), open: true },
        "pet" => match pet_line(text) {
            Some(line) => Parsed::Pet { line },
            None => Parsed::Usage("/pet [<pet>...|all] follow|behind|survive|wait|guard|attack|terminate|free|report|heal, or cycle a|w, social <name>, rename <name>, chat <line>, script <name>"),
        },
        "voice" => match text.split_whitespace().next() {
            Some(line) => Parsed::Voice { line: line.to_string() },
            None => Parsed::Usage("/voice <sound name>"),
        },
        "follow" => Parsed::Follow,
        // (FUN_100b280d: nothing alone; else the second piece read by `strtoul(.., 10)`, 0 for a word, and
        // `N3Msg_Inspect` of that character)
        "inspect" => match text.split_whitespace().next() {
            Some(word) => Parsed::InspectEquipment { id: strtoul10(word) },
            None => Parsed::Nothing,
        },
        // (`/lft` opens its window, as the original's command does. `/raid` does not: it is the raid's commands, a
        // line for Gamecode's text interpreter, and until 2026-11-18 it opened the raid window here, which is
        // `/open raid` and the control center's menu entry)
        "lft" => Parsed::Window { name: command.to_lowercase(), open: true },
        "raid" => Parsed::RaidCommand { text: text.to_string() },
        "open" => Parsed::Window { name: text.to_string(), open: true },
        "close" => Parsed::Window { name: text.to_string(), open: false },
        "selectself" => Parsed::SelectSelf,
        "afk" => Parsed::Afk { text: text.to_string() },
        // (FUN_100b8c82: a name and a command, or the usage)
        "macro" => match text.split_once(char::is_whitespace) {
            Some((name, command)) if !command.trim().is_empty() => Parsed::Macro { name: name.to_string(), command: command.trim().to_string() },
            _ => Parsed::Usage("/macro <name> <command>"),
        },
        "script" => {
            if text.is_empty() {
                Parsed::Usage("/script <script file> [words for its %1, %2 ...]")
            } else {
                Parsed::Script { line: text.to_string() }
            }
        }
        "dvalue" => match text.split_once(char::is_whitespace) {
            _ if text.is_empty() => Parsed::Usage("/dvalue <OptionName> [value]"),
            Some((name, value)) => Parsed::DValue { name: name.to_string(), value: Some(value.trim().to_string()) },
            None => Parsed::DValue { name: text.to_string(), value: None },
        },
        "filter" => match text.split_once(char::is_whitespace) {
            _ if text.is_empty() => Parsed::Usage("/filter [list|del|add|enable|disable|clear]"),
            Some((what, rest)) => Parsed::Filter { what: what.to_lowercase(), rest: rest.trim().to_string() },
            None => Parsed::Filter { what: text.to_lowercase(), rest: String::new() },
        },
        "start" => match text.split_whitespace().next() {
            Some(address) => Parsed::Start { address: address.to_string() },
            None => Parsed::Usage("/start <http address>"),
        },
        // (`/played`, `/bank`, `/born`, `/team` and `/tower` are handed by GUI.dll to Gamecode's own text commands,
        // `N3Msg_TextCommand` 0x10017743 and its FUN_1003fe10: each makes a `CharacterAction` of its own, or says a
        // feedback text. They are not the server commands `/stuck` is, and the server refuses them sent that way.
        // docs/LIVE_TEST_LIST.md, "Commands taken out on 2026-11-12". `/tower` alone does nothing, FUN_100b375a.)
        "tower" if text.trim().is_empty() => Parsed::Nothing,
        "tower" => Parsed::Tower { rest: text.trim().to_string() },
        "played" => Parsed::Played,
        "born" => Parsed::Born,
        "team" => Parsed::TeamCommand { words: text.split_whitespace().map(str::to_lowercase).collect() },
        "bank" => Parsed::Bank { word: text.split_whitespace().next().unwrap_or("").to_lowercase() },
        // (FUN_100b6a54: the first piece by `atol`, the rest of the line by `atof`; fewer than three pieces, an error)
        "char&viewdist" => match text.split_once(char::is_whitespace) {
            Some((characters, view)) => Parsed::BothDist { characters: atol(characters), share: view_share(view) },
            None => Parsed::TooFewArguments,
        },
        "setoption" | "option" => {
            let mut words = text.split_whitespace();
            Parsed::SetOption { name: words.next().unwrap_or("").to_string(), value: words.next().unwrap_or("").to_string() }
        }
        // (FUN_100b70be wants the script's name at least and hands the whole line on as it is; a script is only run when
        // a parameters part follows its name, which the scripts' own calls fill with a lone `#`, a comment)
        "fxscript" => match text.split_whitespace().count() {
            0 => Parsed::Usage("/fxscript <script> [parameters] #  (a script of the game's cd_image/twk folder, without .txt)"),
            _ => Parsed::FxScript { line: format!("/fxscript {}", text.trim()) },
        },
        "waypoint" => {
            let n: Vec<f32> = text.split(|c: char| c.is_whitespace() || c == ',').filter_map(|t| t.parse().ok()).collect();
            match n[..] {
                [x, z] => Parsed::Waypoint { x, z },
                _ => Parsed::Usage("/waypoint <x> <z>"),
            }
        }
        // (FUN_100b68dc, FUN_100b69a7: all after the command is one piece, read as C's `atol` / `atof` read it, with no
        // limits; nothing after it is too few pieces)
        "chardist" => Parsed::CharDist { distance: (!text.is_empty()).then(|| atol(text)) },
        "viewdist" => Parsed::ViewDist { share: (!text.is_empty()).then(|| view_share(text)) },
        "quit" => Parsed::Quit,
        "befriend" => {
            if text.is_empty() {
                Parsed::Usage("/befriend <name>")
            } else {
                Parsed::Befriend { name: text.split_whitespace().next().unwrap_or(text).to_string() }
            }
        }
        // (`/o` is the organization's chat, FUN_1009cdfe; `/org` is the organization's commands, Gamecode's)
        "o" => {
            if text.is_empty() {
                Parsed::Usage("/o <text>")
            } else {
                Parsed::Org { text: text.to_string() }
            }
        }
        "org" => Parsed::OrgCommand { text: text.to_string() },
        // (Gamecode FUN_1003fe10's `items`: alone or with `list` the server is asked for the list; `delete <number>`
        // has the server delete one, which this client leaves alone)
        "items" => match text.split_whitespace().next().map(str::to_lowercase).as_deref() {
            None | Some("list") => Parsed::ItemsList,
            Some(_) => Parsed::Unsupported(format!("items {}", text.split_whitespace().next().unwrap_or(""))),
        },
        // (GUI.dll FUN_100b8d78: no word challenges the target; else one of three words)
        "petduel" => match text.to_lowercase().as_str() {
            "" => Parsed::PetDuel { what: None },
            "accept" => Parsed::PetDuel { what: Some(1) },
            "reject" => Parsed::PetDuel { what: Some(2) },
            "stop" => Parsed::PetDuel { what: Some(3) },
            _ => Parsed::Usage("/petduel (asks the target player for a duel of pets), /petduel accept, /petduel reject, /petduel stop"),
        },
        // (GUI.dll's `/duel` handler: no word challenges the target; else one of four words)
        "duel" => match text.to_lowercase().as_str() {
            "" => Parsed::Duel { what: None },
            "accept" => Parsed::Duel { what: Some(1) },
            "reject" => Parsed::Duel { what: Some(2) },
            "stop" => Parsed::Duel { what: Some(3) },
            "draw" => Parsed::Duel { what: Some(4) },
            _ => Parsed::Usage("/duel (asks the target player), /duel accept, /duel reject, /duel stop, /duel draw"),
        },
        // (FUN_1009d028: `/t` is the team's channel; `/tell` the private message)
        "t" => {
            if text.is_empty() {
                Parsed::Usage("/t <text>")
            } else {
                Parsed::Team { text: text.to_string() }
            }
        }
        // (FUN_1009c5b8: the group's name and nothing more; a name with spaces goes in quotes)
        "ch" => match group_name(text) {
            Some((name, "")) => Parsed::Output { word: format!("/{word}"), name: name.to_string() },
            _ => Parsed::Usage("/ch <group name>"),
        },
        // (FUN_1009c977: the group's name, then the line)
        "group" | "g" => match group_name(text) {
            Some((name, line)) if !line.is_empty() => Parsed::Group { word: format!("/{word}"), name: name.to_string(), text: line.to_string() },
            _ => Parsed::Usage("/group <group name> <text>"),
        },
        "emote" => match text.split_whitespace().next() {
            None => Parsed::Usage("/emote <emote-name>"),
            Some(name) if emote_id(name) == 0 => Parsed::NoEmote(name.to_string()),
            Some(name) => Parsed::Social { id: emote_id(name) },
        },
        // (FUN_1009d247: `/whisper` and `/w` kind 1, `/shout` and `/s` 2, `/me` 3, the rest 0)
        "say" | "shout" | "whisper" | "s" | "w" | "me" => {
            let name = match command.to_lowercase().as_str() {
                "s" | "shout" => "shout",
                "w" | "whisper" => "whisper",
                "me" => "emote",
                _ => "say",
            };
            if text.is_empty() {
                Parsed::Usage("/say <text>")
            } else {
                Parsed::Vicinity { command: name, text: text.to_string() }
            }
        }
        "help" => Parsed::Help { topic: text.split_whitespace().next().map(str::to_string) },
        "version" => Parsed::Version,
        // `/text <text>` (GUI.dll FUN_100b5f02): the text as a line of one's own chat, sent nowhere.
        "text" => {
            if text.is_empty() {
                Parsed::Empty
            } else {
                Parsed::Text { text: text.to_string() }
            }
        }
        // `/showfile <file>` (FUN_100b7455): the file in the info view, `file://<file>`.
        "showfile" => {
            if text.is_empty() {
                Parsed::Usage("/showfile filename")
            } else {
                Parsed::ShowFile { file: text.to_string() }
            }
        }
        // `/tipoftheday [prev]` (FUN_100b74fc): the next tip of the game's `text/TipOfTheDay.html`, or the one before.
        "tipoftheday" => Parsed::TipOfTheDay { previous: text.eq_ignore_ascii_case("prev") },
        // `/toggle <window>` (FUN_100b7da5, with `/open` and `/close`): the window shown when hidden, hidden when shown.
        "toggle" => {
            if text.is_empty() {
                Parsed::Usage("/toggle window")
            } else {
                Parsed::Toggle { name: text.to_string() }
            }
        }
        // `/messagebox <message>` (FUN_100b805e): a box with the message and an OK button.
        "messagebox" => {
            if text.is_empty() {
                Parsed::Usage("/messagebox <message>")
            } else {
                Parsed::MessageBox { text: text.to_string() }
            }
        }
        // `/petition` (FUN_100b5e9c): the petition window.
        "petition" => Parsed::Window { name: "petition".to_string(), open: true },
        // `/invite <nick>`, `/kick <nick>`, `/leave <nick>` (FUN_100bacca, FUN_100badd5, FUN_100baee0: chat requests 3, 4
        // and 5): the player's private chat group, someone asked into it or put out of it; and another's group left.
        "invite" | "kick" | "leave" => {
            let what = match command.to_lowercase().as_str() {
                "invite" => 3,
                "kick" => 4,
                _ => 5,
            };
            // (two pieces, [`PIECES`]: all that follows the command is the name)
            match Some(text).filter(|t| !t.is_empty()) {
                Some(name) => Parsed::PrivateByName { what, name: name.to_string() },
                None => Parsed::Usage(match what {
                    3 => "/invite <nick>",
                    4 => "/kick <nick>",
                    _ => "/leave <nick>",
                }),
            }
        }
        // `/rp` (FUN_100b27c2).
        "rp" => Parsed::RolePlay,
        // `/name <request>` (FUN_100baba6: the second piece of the line, which is all that follows the command,
        // [`PIECES`]; without one, the usage, which the original writes as `<new name>`). The request is the name
        // service's own language, seen live on 2026-11-16: `nick <name>`, `first <name>`, `last <name>`,
        // `<first|last> remove`, `policy`, `status`, `delete all`, `delete <id>`, `help`.
        "name" => match text {
            "" => Parsed::Usage("/name <new name>"),
            request => Parsed::NameRequest { name: request.to_string() },
        },
        // `/gfx enable|disable <number>` (FUN_100b3863: fewer than two words is an error; a first word that is
        // neither, written just so, does nothing; the number is read as C's `atoi` reads it).
        "gfx" => {
            let mut words = text.split_whitespace();
            match (words.next(), words.next()) {
                (Some(what), Some(number)) => {
                    let digits: String = number.chars().enumerate().take_while(|&(k, c)| c.is_ascii_digit() || (k == 0 && (c == '-' || c == '+'))).map(|(_, c)| c).collect();
                    let number = digits.parse().unwrap_or(0);
                    match what {
                        "enable" => Parsed::Gfx { on: true, number },
                        "disable" => Parsed::Gfx { on: false, number },
                        _ => Parsed::Nothing,
                    }
                }
                _ => Parsed::Usage("/gfx enable|disable <number>"),
            }
        }
        "bug" => Parsed::Bug,
        // `/cc <words>` (FUN_100ba6f4): the words go to the chat server; without one the original says its syntax
        // is wrong.
        "cc" => {
            let words: Vec<String> = text.split_whitespace().map(str::to_string).collect();
            // (FUN_100ba6f4: fewer than two pieces is a line of the program's own saying the syntax is invalid, here in
            // this client's words; no usage line)
            if words.is_empty() { Parsed::Text { text: CC_SYNTAX.to_string() } } else { Parsed::Cc { words } }
        }
        // `/assist [name]` (FUN_100b81b4 -> `N3Msg_AssistFight`): fight whomever the target, or the named one, fights.
        "assist" => Parsed::Assist { name: text.split_whitespace().next().map(str::to_string) },
        // (the server's own commands, sent to it as they are typed: the original lists `/perks` and `/perk` with
        // `/stuck`, `/anon`, `/list` and `/shop`)
        "perks" | "perk" => Parsed::Server { text: rest.to_string() },
        _ => Parsed::Unsupported(command.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_whole_list_is_offered_for_a_bare_slash() {
        assert_eq!(suggest("/").len(), COMMANDS.len());
        assert_eq!(COMMANDS.len(), 70);
        // (the script files there are go among them)
        let scripts = ["aou_gui_slim".to_string(), "Text".to_string(), "MapMarker".to_string()];
        assert_eq!(suggest_with("/aou_gui_s", &scripts), vec!["aou_gui_slim"]);
        assert_eq!(suggest_with("/ma", &scripts), vec!["macro", "MapMarker"]);
        assert_eq!(suggest_with("/te", &scripts), vec!["team", "tell", "terminate", "text"]);
        assert!(suggest_with("/macro x", &scripts).is_empty());
        assert_eq!(suggest("/TE"), vec!["team", "tell", "terminate", "text"]);
        assert!(suggest("/tell ").is_empty());
        assert!(suggest("hello").is_empty());
    }

    #[test]
    fn the_percent_arguments_become_names() {
        let names = Names { own: "Me".into(), target: Some("Abc".into()), fighting: None };
        assert_eq!(expand("hi %t, I am %m", &names), "hi Abc, I am Me");
        assert_eq!(expand("%f is at 50%% and %x stays, as 100%", &names), "&lt;no fighting target&gt; is at 50% and %x stays, as 100%");
        assert_eq!(expand("%%t %t", &Names::default()), "%t &lt;no target&gt;");
    }

    #[test]
    fn lines_become_commands() {
        assert_eq!(parse("/tell Abc hello there"), Parsed::Tell { name: "Abc".into(), text: "hello there".into() });
        assert_eq!(parse("/TELL Abc hi"), Parsed::Tell { name: "Abc".into(), text: "hi".into() });
        assert_eq!(parse("/tell Abc"), Parsed::Tell { name: "Abc".into(), text: String::new() });
        // (FUN_100ba8d5: alone, nothing)
        assert_eq!(parse("/tell"), Parsed::Nothing);
        assert_eq!(parse("/r thanks"), Parsed::Reply { text: "thanks".into() });
        assert_eq!(parse("/ignore Abc"), Parsed::Ignore { name: "Abc".into() });
        assert_eq!(parse("/ignore"), Parsed::Ignore { name: String::new() });
        assert_eq!(parse("/camp"), Parsed::Camp);
        let pet = |names: &[&str], command: u32, value: u32, text: &str| Parsed::Pet { line: PetLine { names: names.iter().map(|n| n.to_string()).collect(), command, value, text: text.into() } };
        assert_eq!(parse("/pet attack"), pet(&[], 7, 0, ""));
        // (NPC-005, FUN_100542ad: the words before the command are the pets named; a rename carries its name)
        assert_eq!(parse("/pet rename Rex"), pet(&[], 15, 0, "Rex"));
        assert_eq!(parse("/pet \"My Bot\" rename \"New Name\""), pet(&["My Bot"], 15, 0, "New Name"));
        assert_eq!(parse("/pet all Rename X"), pet(&["all"], 15, 0, "X"));
        assert_eq!(parse("/pet Rex Fido guard"), pet(&["Rex", "Fido"], 6, 0, ""));
        assert_eq!((parse("/pet cycle aggressive"), parse("/pet cycle w"), parse("/pet social WAVE")), (pet(&[], 5, 1, ""), pet(&[], 5, 0, ""), pet(&[], 9, 62, "")));
        // (a last word that is a command alone is the command: "cycle" is then a pet's name)
        assert_eq!(parse("/pet cycle attack"), pet(&["cycle"], 7, 0, ""));
        // (a command that wants its argument and has none, an unknown social, an unknown word: nothing is sent)
        for line in ["/pet rename", "/pet social wiggle", "/pet cycle x", "/pet dance"] {
            assert!(matches!(parse(line), Parsed::Usage(_)), "{line}");
        }
        assert_eq!(parse("/stuck"), Parsed::Server { text: "stuck".into() });
        assert_eq!(parse("/list doctor"), Parsed::Server { text: "list doctor".into() });
        assert_eq!(parse("/pet Terminate"), pet(&[], 10, 0, ""));
        // (no `/sit` in the original's list: a script's name, as any unknown word)
        assert_eq!(parse("/sit"), Parsed::Unknown("sit".into()));
        assert_eq!(parse("/follow"), Parsed::Follow);
        // (FUN_100b280d: alone nothing; the word read by strtoul, 0 for a name)
        assert_eq!(parse("/inspect"), Parsed::Nothing);
        assert_eq!(parse("/inspect 2065585191"), Parsed::InspectEquipment { id: 2065585191 });
        assert_eq!(parse("/inspect Somebody"), Parsed::InspectEquipment { id: 0 });
        assert_eq!(parse("/inspect 12ab"), Parsed::InspectEquipment { id: 12 });
        assert_eq!((strtoul10("99999999999"), strtoul10("-1"), strtoul10("+7")), (u32::MAX, u32::MAX, 7));
        assert_eq!(parse("/open skills"), Parsed::Window { name: "skills".into(), open: true });
        assert_eq!(parse("/raid"), Parsed::RaidCommand { text: String::new() });
        assert_eq!(parse("/raid move 12 3"), Parsed::RaidCommand { text: "move 12 3".into() });
        assert_eq!(parse("/lft"), Parsed::Window { name: "lft".into(), open: true });
        assert_eq!(parse("/open raid"), Parsed::Window { name: "raid".into(), open: true });
        assert_eq!(parse("/damage"), Parsed::Window { name: "damage".into(), open: true });
        assert_eq!(parse("/dps"), Parsed::Window { name: "damage".into(), open: true });
        assert_eq!(parse("/tracker"), Parsed::Window { name: "tracker".into(), open: true });
        assert_eq!(parse("/find Treatment Kit"), Parsed::Window { name: "find Treatment Kit".into(), open: true });
        assert_eq!(parse("/find"), Parsed::Window { name: "find".into(), open: true });
        assert_eq!(parse("/bagrules"), Parsed::Window { name: "bagrules".into(), open: true });
        assert_eq!(parse("/bankrules"), Parsed::Window { name: "bankrules".into(), open: true });
        assert_eq!(parse("/allbags"), Parsed::Window { name: "allbags".into(), open: true });
        assert_eq!((parse("/implants"), parse("/twink")), (Parsed::Window { name: "implants".into(), open: true }, Parsed::Window { name: "implants".into(), open: true }));
        assert_eq!((parse("/search"), parse("/search planet map")), (Parsed::Window { name: "search".into(), open: true }, Parsed::Window { name: "search planet map".into(), open: true }));
        assert_eq!(parse("/crafting nano crystal"), Parsed::Window { name: "crafting nano crystal".into(), open: true });
        assert_eq!(parse("/craft"), Parsed::Window { name: "crafting".into(), open: true });
        // (commands of the original carried out since 2026-11-12)
        assert_eq!(parse("/text hello there"), Parsed::Text { text: "hello there".into() });
        assert_eq!(parse("/text"), Parsed::Empty);
        assert_eq!(parse("/showfile Action window.html"), Parsed::ShowFile { file: "Action window.html".into() });
        assert_eq!(parse("/showfile"), Parsed::Usage("/showfile filename"));
        assert_eq!(parse("/tipoftheday"), Parsed::TipOfTheDay { previous: false });
        assert_eq!(parse("/tipoftheday prev"), Parsed::TipOfTheDay { previous: true });
        assert_eq!(parse("/toggle skills"), Parsed::Toggle { name: "skills".into() });
        assert_eq!(parse("/toggle"), Parsed::Usage("/toggle window"));
        assert_eq!(parse("/messagebox Dinner is ready"), Parsed::MessageBox { text: "Dinner is ready".into() });
        assert_eq!(parse("/petition"), Parsed::Window { name: "petition".into(), open: true });
        assert_eq!(parse("/invite Somebody"), Parsed::PrivateByName { what: 3, name: "Somebody".into() });
        assert_eq!(parse("/kick Somebody now"), Parsed::PrivateByName { what: 4, name: "Somebody now".into() });
        assert_eq!(parse("/leave Somebody"), Parsed::PrivateByName { what: 5, name: "Somebody".into() });
        assert_eq!(parse("/kick"), Parsed::Usage("/kick <nick>"));
        assert_eq!(parse("/assist"), Parsed::Assist { name: None });
        assert_eq!(parse("/assist Somebody"), Parsed::Assist { name: Some("Somebody".into()) });
        assert_eq!(parse("/perks"), Parsed::Server { text: "perks".into() });
        assert_eq!(parse("/lft"), Parsed::Window { name: "lft".into(), open: true });
        assert_eq!((parse("/items"), parse("/items LIST")), (Parsed::ItemsList, Parsed::ItemsList));
        assert_eq!(parse("/items delete 3"), Parsed::Unsupported("items delete".into()));
        assert_eq!(parse("/org info"), Parsed::OrgCommand { text: "info".into() });
        assert_eq!(parse("/org"), Parsed::OrgCommand { text: String::new() });
        assert_eq!(parse("/close"), Parsed::Window { name: String::new(), open: false });
        assert_eq!(parse("/waypoint 450.5, 310"), Parsed::Waypoint { x: 450.5, z: 310.0 });
        assert_eq!(parse("/waypoint 450"), Parsed::Usage("/waypoint <x> <z>"));
        // (`/fxscript`: the line as the engine's signal takes it; a lone name is handed on as it is, as FUN_100b70be does)
        assert_eq!(parse("/fxscript EP03_Orbital_Attack"), Parsed::FxScript { line: "/fxscript EP03_Orbital_Attack".into() });
        assert_eq!(parse("/fxscript Alien_Event_Flyby_01 Float LifeTime 30.0 #"), Parsed::FxScript { line: "/fxscript Alien_Event_Flyby_01 Float LifeTime 30.0 #".into() });
        assert!(matches!(parse("/fxscript"), Parsed::Usage(_)));
        assert_eq!(parse("/selectself"), Parsed::SelectSelf);
        assert_eq!(parse("/setoption vsync on"), Parsed::SetOption { name: "vsync".into(), value: "on".into() });
        assert_eq!(parse("/viewdist 60"), Parsed::ViewDist { share: Some(60.0 * 0.01f32) });
        assert_eq!(parse("/viewdist 250 more"), Parsed::ViewDist { share: Some(250.0 * 0.01f32) });
        assert_eq!(parse("/viewdist"), Parsed::ViewDist { share: None });
        assert_eq!((parse("/chardist 40"), parse("/chardist x"), parse("/chardist")), (Parsed::CharDist { distance: Some(40) }, Parsed::CharDist { distance: Some(0) }, Parsed::CharDist { distance: None }));
        assert_eq!(parse("/QUIT"), Parsed::Quit);
        assert_eq!(parse("/befriend Abc"), Parsed::Befriend { name: "Abc".into() });
        assert_eq!(parse("/befriend"), Parsed::Usage("/befriend <name>"));
        assert_eq!(parse("/o hello org"), Parsed::Org { text: "hello org".into() });
        assert_eq!((parse("/duel"), parse("/duel Accept"), parse("/duel draw")), (Parsed::Duel { what: None }, Parsed::Duel { what: Some(1) }, Parsed::Duel { what: Some(4) }));
        assert!(matches!(parse("/duel now"), Parsed::Usage(_)));
        assert_eq!((parse("/petduel"), parse("/petduel REJECT"), parse("/petduel stop")), (Parsed::PetDuel { what: None }, Parsed::PetDuel { what: Some(2) }, Parsed::PetDuel { what: Some(3) }));
        assert!(matches!(parse("/petduel draw"), Parsed::Usage(_)));
        // (the original's `/t` is the team's channel, not a tell)
        assert_eq!(parse("/t on my way"), Parsed::Team { text: "on my way".into() });
        assert_eq!(parse("/t"), Parsed::Usage("/t <text>"));
        assert_eq!(parse("/ch clan"), Parsed::Output { word: "/ch".into(), name: "clan".into() });
        assert_eq!(parse("/CH \"Clan OOC\""), Parsed::Output { word: "/CH".into(), name: "\"Clan OOC\"".into() });
        assert_eq!(parse("/ch"), Parsed::Usage("/ch <group name>"));
        assert_eq!(parse("/ch clan ooc"), Parsed::Usage("/ch <group name>"));
        assert_eq!(parse("/g \"Clan OOC\" hello there"), Parsed::Group { word: "/g".into(), name: "\"Clan OOC\"".into(), text: "hello there".into() });
        assert_eq!(parse("/group trade selling a pistol"), Parsed::Group { word: "/group".into(), name: "trade".into(), text: "selling a pistol".into() });
        assert_eq!(parse("/group trade"), Parsed::Usage("/group <group name> <text>"));
        assert_eq!(parse("/voice heal"), Parsed::Voice { line: "heal".into() });
        assert_eq!(parse("/voice"), Parsed::Usage("/voice <sound name>"));
        assert_eq!(parse("hello world"), Parsed::Vicinity { command: "say", text: "hello world".into() });
        assert_eq!(parse("/s HEY"), Parsed::Vicinity { command: "shout", text: "HEY".into() });
        assert_eq!(parse("/help"), Parsed::Help { topic: None });
        assert_eq!(parse("/help pet now"), Parsed::Help { topic: Some("pet".into()) });
        assert_eq!((help_file(None), help_file(Some("Perk")), help_file(Some("raid")), help_file(Some("nothing"))), (Some("helpcommands.html"), Some("Perks.html"), Some("RaidCommands.html"), None));
        assert_eq!((parse("/gfx disable 1017"), parse("/gfx enable 12x")), (Parsed::Gfx { on: false, number: 1017 }, Parsed::Gfx { on: true, number: 12 }));
        assert_eq!((parse("/gfx 1 on"), parse("/gfx Enable 3"), parse("/gfx enable")), (Parsed::Nothing, Parsed::Nothing, Parsed::Usage("/gfx enable|disable <number>")));
        assert_eq!((parse("/rp"), parse("/name Zed now"), parse("/name"), parse("/bug it broke")), (Parsed::RolePlay, Parsed::NameRequest { name: "Zed now".into() }, Parsed::Usage("/name <new name>"), Parsed::Bug));
        // (two pieces: the whole of what follows is the request, and the name of the private group's commands)
        assert_eq!(parse("/name nick  Zed"), Parsed::NameRequest { name: "nick  Zed".into() });
        assert_eq!(parse("/invite Zed now"), Parsed::PrivateByName { what: 3, name: "Zed now".into() });
        assert!(PIECES.iter().all(|(c, _)| known(c).is_some()), "{:?}", PIECES.iter().filter(|(c, _)| known(c).is_none()).collect::<Vec<_>>());
        assert_eq!(parse("/cc addbuddy  Zed"), Parsed::Cc { words: vec!["addbuddy".into(), "Zed".into()] });
        assert_eq!(parse("/cc"), Parsed::Text { text: CC_SYNTAX.to_string() });
        assert_eq!(parse("/afk  back at nine "), Parsed::Afk { text: "back at nine".into() });
        assert_eq!(parse("/macro Heal /pet heal  now"), Parsed::Macro { name: "Heal".into(), command: "/pet heal  now".into() });
        assert_eq!(parse("/macro Heal"), Parsed::Usage("/macro <name> <command>"));
        assert_eq!(parse("/script greet Zed"), Parsed::Script { line: "greet Zed".into() });
        assert_eq!(parse("/dvalue AutoAFK"), Parsed::DValue { name: "AutoAFK".into(), value: None });
        assert_eq!(parse("/dvalue AutoAFK false"), Parsed::DValue { name: "AutoAFK".into(), value: Some("false".into()) });
        assert_eq!(parse("/filter ADD ^WTS .*"), Parsed::Filter { what: "add".into(), rest: "^WTS .*".into() });
        assert_eq!(parse("/filter list"), Parsed::Filter { what: "list".into(), rest: String::new() });
        assert_eq!(parse("/start https://example.org/a b"), Parsed::Start { address: "https://example.org/a".into() });
        assert_eq!(parse("/played"), Parsed::Played);
        assert_eq!(parse("/bank INFO now"), Parsed::Bank { word: "info".into() });
        assert_eq!(parse("/born"), Parsed::Born);
        assert_eq!(parse("/team Loot ALPHA"), Parsed::TeamCommand { words: vec!["loot".into(), "alpha".into()] });
        assert_eq!(parse("/team"), Parsed::TeamCommand { words: vec![] });
        assert_eq!((parse("/tower"), parse("/tower  all Terminate ")), (Parsed::Nothing, Parsed::Tower { rest: "all Terminate".into() }));
        assert_eq!(parse("/char&viewdist 50 60"), Parsed::BothDist { characters: 50, share: 60.0 * 0.01f32 });
        assert_eq!(parse("/char&viewdist 50"), Parsed::TooFewArguments);
        // (C's readings of a number)
        assert_eq!((atol(" -12abc"), atol("abc"), atol("99999999999")), (-12, 0, i32::MAX));
        assert_eq!((atof("1.5e2x"), atof(".5"), atof("-"), atof("7."), atof("2e")), (150.0, 0.5, 0.0, 7.0, 2.0));
        assert_eq!((view_distance_metres(0.6), view_distance_metres(0.0), char_distance_metres(40), char_distance_metres(0), char_distance_metres(81)), (600.0, 50.2, 40.0, 70.0, 70.0));
        // (a script file's name is not a command of the list: the chat window looks for the file)
        assert_eq!(parse("/aou_about"), Parsed::Unknown("aou_about".into()));
        assert_eq!(parse("/AFK"), Parsed::Afk { text: String::new() });
        assert_eq!(parse("/nonsense x"), Parsed::Unknown("nonsense".into()));
        assert_eq!(parse("   "), Parsed::Empty);
    }
}
