//! `mao-client net ...`: the network side.
//!
//! Credentials come from the environment (`MAO_USER`, `MAO_PASSWORD`),
//! never from arguments or files, and are never printed. The server is
//! Rubi-Ka unless `MAO_SERVER` (`host:port`) says otherwise.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant};

use mao_net::frame::{self, Reader};
use mao_net::inventory;
use mao_net::n3::{self, Message};
use mao_net::session::{self, Connection};
use mao_net::system::{self, Character};

use mao_formats::model::{self, Material, Model, Part, Vertex};
use mao_formats::resource::ResourceDatabase;
use std::sync::Arc;

// `World::add`'s messages, by what they tell of
mod crowdtime;
mod arrival;
mod battlestation;
mod character_actions;
mod chat_link;
mod doors;
mod entities;
mod fight;
mod items;
mod land;
mod nanos;
mod newcomers;
mod orders;
mod organizations;
mod people;
mod play;
mod said;
mod things;

fn show(list: &[Character]) {
    for c in list {
        println!("{:>10} {:<16} level {:>3} profession {} breed {} sex {} in {:?} (proxy {:x?})", c.id, c.name, c.level, c.profession, c.breed, c.sex, c.area, &c.proxy[..2]);
    }
}

/// The game's version: the first line of `version.id`.
fn version(game: &str) -> Result<String, String> {
    let text = mao_formats::files::read_to_string(Path::new(game).join("version.id")).map_err(|e| format!("version.id: {e}"))?;
    Ok(text.lines().next().unwrap_or("").trim().to_string())
}

fn credentials() -> Result<(String, String), String> {
    let user = std::env::var("MAO_USER").map_err(|_| "set MAO_USER and MAO_PASSWORD")?;
    let password = std::env::var("MAO_PASSWORD").map_err(|_| "set MAO_USER and MAO_PASSWORD")?;
    Ok((user, password))
}

fn login(game: &str) -> Result<(Connection, Vec<Character>), String> {
    let (user, password) = credentials()?;
    let server = std::env::var("MAO_SERVER").unwrap_or_else(|_| session::RUBI_KA.to_string());
    let mut connection = Connection::connect(server.as_str()).map_err(|e| e.to_string())?;
    let (list, account) = match session::login_account(&mut connection, &user, &password, &version(game)?) {
        // (a character of the account in limbo, system message 0x4e: the original's limbo window offers that one
        // character alone, and its Login sends the 0x16 for it on this connection (`LimboWindow_c::SlotLoginPressed` →
        // `LoginModule_c::SlotSelectCharacter`): it is the only one here)
        Err(session::Error::Limbo(limbo)) => {
            eprintln!("{:?} is in limbo for {} seconds: only it can be entered", limbo.character.name, limbo.timeout);
            (vec![limbo.character], None)
        }
        other => other.map_err(|e| e.to_string())?,
    };
    if let Some((slots, flags, _)) = account {
        eprintln!("account: {slots} character slots, expansion flags {flags:#x}");
    }
    Ok((connection, list))
}

/// Follow a 0x3c redirect (entering a shop and the like): log in again at the
/// default server (the redirect's address if that fails), ask for the same
/// character and enter the world there.
/// Follows a redirect the way the original does: straight to the game server it names, with the character and the session key the
/// login handed out (every zoning of a session reuses the same key: the captures of the original show it, and it connects within
/// a few milliseconds of the old connection's end). Logging in again instead is refused until the server lets go of the old session,
/// which took a minute or more.
fn hop_direct(target: &str, character: u32, key: [u8; 8]) -> Result<Connection, String> {
    let (host, port) = target.rsplit_once(':').ok_or("a redirect without a port")?;
    let octets: Vec<u8> = host.split('.').filter_map(|n| n.parse().ok()).collect();
    let address: [u8; 4] = octets.try_into().map_err(|_| "a redirect that is not an address")?;
    let ticket = system::Ticket { id: character, address, port: port.parse().map_err(|_| "a bad redirect port")?, key, rest: Vec::new() };
    session::enter_world(&ticket).map_err(|e| e.to_string())
}

fn hop(game: &str, target: &str, character: u32, say: &dyn Fn(String)) -> Result<Connection, String> {
    let (user, password) = credentials()?;
    let version = version(game)?;
    let default = std::env::var("MAO_SERVER").unwrap_or_else(|_| session::RUBI_KA.to_string());
    let mut last = String::new();
    // (The address in a redirect is not a login server: it closes the connection. The normal
    // login hands out a ticket for the right game server; the redirect address is the fallback.)
    // The old session lingers a moment on the server (the login is refused until it is gone): try again a few times.
    // (After a real zone line the server takes a while to let go of the character: the logins are refused for
    // some seconds, so keep trying for a minute and say so.)
    for attempt in 0..90 {
        if attempt > 0 {
            std::thread::sleep(Duration::from_secs(1));
            if attempt % 8 == 1 {
                say(format!("Zoning: waiting for the server to let go of the character ({attempt}s)..."));
            }
        }
    for server in [default.as_str(), target] {
        let outcome = (|| -> Result<Connection, String> {
            let mut chat = Connection::connect(server).map_err(|e| e.to_string())?;
            session::login(&mut chat, &user, &password, &version).map_err(|e| e.to_string())?;
            let ticket = session::login_character(&mut chat, character).map_err(|e| e.to_string())?;
            eprintln!("game server {} (login at {server})", ticket.host());
            session::enter_world(&ticket).map_err(|e| e.to_string())
        })();
        match outcome {
            Ok(connection) => return Ok(connection),
            Err(e) => {
                eprintln!("login at {server} failed: {e}");
                last = e;
            }
        }
    }
    }
    Err(last)
}

/// Where a character is being walked to (see `World::paths`): a creature by the places it was sent, in their order
/// (`NPCVehicle_t`'s steering, FUN_10070ed6, asks for the goal without the followed dynel, FUN_10070776(0)); a player
/// after the character it follows (`PlayerVehicle_t`'s, FUN_10071537, asks with it, FUN_10070776(1) → FUN_100706ce).
#[derive(Clone, Debug, PartialEq)]
enum Route {
    Waypoints(Vec<[f32; 3]>),
    Chase(u32),
}

/// The ground as the walked creatures need it (`World::walk_paths`).
struct Footing<'a> {
    /// The first surface straight down from a place, no further than a depth: its height (the surface's line test).
    below: &'a dyn Fn([f32; 3], f32) -> Option<f32>,
    /// The height a body stands at by a place (its feet): the surface under it, a step up counted.
    under: &'a dyn Fn([f32; 3]) -> Option<f32>,
}

impl Footing<'static> {
    /// No ground known: the heights stay as the messages gave them.
    #[cfg(test)]
    const NONE: Footing<'static> = Footing { below: &|_, _| None, under: &|_| None };
}

/// How fast the walked creatures go (m/s): a walk is `CharVehicle_t`'s mode 2, whose speed FUN_1006f9eb sets to
/// [`WALK_SPEED`] for every character, the same 1.5 the wandering creatures were measured at live.
const PATH_SPEED: f32 = WALK_SPEED;
/// How near a creature after a target comes (FUN_100706ce, `CharVehicle_t`'s goal while it follows a dynel, +0x180): to
/// `DAT_10161ad0` = 4.0 metres short of the target, standing where it is once within 4 (its square within
/// `DAT_10161ad8` = 16), the distance taken in three dimensions.
const CHASE_NEAR: f32 = 4.0;
/// How near a creature comes to a place of its path before it goes on to the next (FUN_10070776 → FUN_10070562: the
/// place is dropped while the creature is within the vehicle's arrive distance of it on the flat, the squares compared,
/// strictly less; the distance is the vehicle's +0x3a4 through its slot +0xb0, 1.0 from `CharVehicle_t`'s constructor
/// and never written again). The last place is dropped the same way, so a creature stops up to a metre short of it.
const WAYPOINT_NEAR: f32 = 1.0;
/// How far under a path's first place the ground is looked for to put the creature on (FUN_1007034b: a line from the
/// place to `DAT_1015e7ac` = 1.5 under it; the places are sent about a metre over the ground).
const PATH_DROP: f32 = 1.5;

/// What a `Stat` message's alien experience line adds to the experience's own change (Gamecode FUN_100a2006): when the
/// message tells an alien level (169) above the one held, the held stat 178, the experience that level took (the new
/// experience starts again from 0 past it); else nothing. Stat 178 comes after 40 in the message's map, so it is the
/// held value. (A held 178 this client does not have counts as 0.)
fn alien_level_extra(held_level: Option<i64>, told_level: Option<i64>, held_next: Option<i64>) -> i64 {
    match (held_level, told_level) {
        (Some(held), Some(told)) if held < told => held_next.unwrap_or(0),
        _ => 0,
    }
}

/// The name a `CorpseFullUpdate` carries ("Remains of Leet"), read in the order of Gamecode's reader of
/// `CorpseFullUpdateIIR_t` (FUN_1009fa4c → FUN_1009f88a → FUN_100a0c87 → FUN_100a1661): after the byte before the stream,
/// the corpse's version word and the dynel's, its identity, the place and turn (seven floats) when the identity's type
/// word is 0, a word, an identity, two bytes and the stats (FUN_1002e7d9: a count word, `(n + 1) × 0x3f1`, and n pairs of
/// words) comes a length word and that many bytes (+0x6c), the name up to its zero. None when the message is shorter.
fn corpse_name(data: &[u8]) -> Option<String> {
    let word = |at: usize| data.get(at..at + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let mut at = 9;
    let placed = word(at)? == 0;
    at += 8;
    if placed {
        at += 28;
    }
    at += 4 + 8 + 2;
    let pairs = (word(at)? / 0x3f1).checked_sub(1)?;
    at += 4 + 8 * pairs;
    let length = word(at)?;
    let text = data.get(at + 4..at + 4 + length)?;
    let name = text.split(|&b| b == 0).next().unwrap_or_default();
    Some(String::from_utf8_lossy(name).into_owned())
}

/// `MAO_TRACE=1`: print the server messages that matter for zoning and
/// the like (not the bulk of entity and position traffic), with the time.
fn trace(frame: &frame::Frame, clock: Instant) {
    const BULK: [u32; 12] = [0x54111123, 0x2b333d6e, 0x271b3a6b, 0x3b1d2268, 0x36510078, 0x4c7d403b, 0x3b11256f, 0x46002f16, 0x465a5d73, 0x260f3671, 0x195e496e, 0x1d3c0f1c];
    let t = clock.elapsed().as_secs_f32();
    if let Some(m) = Message::parse(frame) {
        // (MAO_TRACE_ALL=1: the bulk messages' kinds and identities too; MAO_TRACE_FULL=1: every byte of a message, where 28 are shown)
        if BULK.contains(&m.kind) && std::env::var_os("MAO_TRACE_ALL").is_some() {
            // (with MAO_TRACE_FULL too, the bulk messages' bytes, for a short test that looks for an unknown message)
            let bytes: String = if std::env::var_os("MAO_TRACE_FULL").is_some() { m.data.iter().map(|b| format!("{b:02x}")).collect() } else { String::new() };
            eprintln!("[{t:7.2}] server bulk {:08x} from {:x}:{:x} ({} bytes) {bytes}", m.kind, m.identity.0, m.identity.1, m.data.len());
        }
        if !BULK.contains(&m.kind) {
            let head: String = m.data.iter().take(if m.kind == 0x52526858 { 64 } else if m.kind == 0x64582a07 { 400 } else if std::env::var_os("MAO_TRACE_FULL").is_some() { usize::MAX } else { 28 }).map(|b| format!("{b:02x}")).collect();
            eprintln!("[{t:7.2}] server n3 {:08x} from {:x}:{:x} ({} bytes) {head}", m.kind, m.identity.0, m.identity.1, m.data.len());
        }
    } else if frame.kind != frame::PING {
        let head: String = frame.body.iter().take(28).map(|b| format!("{b:02x}")).collect();
        eprintln!("[{t:7.2}] server frame kind {} ({} bytes) {head}", frame.kind, frame.body.len());
    }
}

/// Tallies of what the world sends.
#[derive(Default)]
struct World {
    own: u32,
    rotations: BTreeMap<u32, [f32; 4]>,
    /// What the entity messages say about each: (name, is a player).
    names: BTreeMap<u32, (String, bool)>,
    infos: BTreeMap<u32, mao_net::n3::EntityInfo>,
    kinds: BTreeMap<u32, usize>,
    entities: BTreeMap<u32, ([f32; 3], usize)>,
    /// When each entity last changed position (for the walk cycle).
    last_move: BTreeMap<u32, Instant>,
    /// Each other character's movement as its movement messages left it, which moves it between them (`OtherMove`,
    /// `move_others`).
    others_move: BTreeMap<u32, OtherMove>,
    /// Where each other character is drawn while it catches up with the place a movement message put it at (the
    /// original's reconcile point, `reconcile`); none when it is drawn where it is.
    drawn: BTreeMap<u32, [f32; 3]>,
    /// When each last jumped (the jump and landing animations).
    jumped: BTreeMap<u32, Instant>,
    /// When each was last heard of and its speed in units a second.
    last_seen: BTreeMap<u32, Instant>,
    speeds: BTreeMap<u32, f32>,
    /// A playfield announcement not yet acted on: (playfield, arrival).
    arrival: Option<(u32, [f32; 3])>,
    /// The game's clock (the server's `GameTime` message sets it).
    game_clock: crate::gametime::Clock,
    /// The character's items, from the world-entry message (until taken).
    inventory: Option<Vec<inventory::Entry>>,
    /// The character's stats by stat number (the world-entry message and the later `Stat` messages), and whether
    /// they changed since they were last sent to the interface.
    stats: BTreeMap<u32, i64>,
    stats_changed: bool,
    /// The summed effects of the worn items (see `derived`), added to the stored stats for display.
    item_mods: BTreeMap<u32, i64>,
    /// The same bonuses by where they come from: worn items, perks, active nanos (for the hover breakdown).
    mods_by_source: [BTreeMap<u32, i64>; 4],
    /// The perks (and research ranks) the world-entry message lists for the character.
    perks: Vec<u32>,
    /// The organization benefits the server lists (`OrgServer` type 6): quality, low and high item template.
    org_benefits: Vec<inventory::Entry>,
    /// The nano programs active on the character (`SimpleCharFullUpdate`), the inventory the effects are summed over, and
    /// whether any of the three changed since `item_mods` was last worked out.
    nanos: Vec<u32>,
    /// The running nanos with the time each had left when the server told us, and when that was (for the NCU window).
    nano_times: Vec<(u32, u32)>,
    nano_times_at: Option<Instant>,
    nano_list_changed: bool,
    /// The nano programs the character has (from the world-entry message), and whether the list is new.
    program_ids: Vec<u32>,
    programs_changed: bool,
    /// The character's perk actions as the server lists them (`CharacterAction` 0xb4 at entry: the action's item template, its
    /// number and its four-letter code), and the perk locks running (0xcf: a lock and its seconds; 0xce: the lock is free).
    perk_actions: Vec<(u32, u32, [u8; 4])>,
    /// The duel messages the server sent the character, not yet shown: what, the flag, the other character.
    duel_events: Vec<(u32, u32, u32)>,
    /// The stats of the special attacks the server listed for the character (`SpecialAttackWeapon`), once it has, and
    /// whether the list changed.
    specials: Option<Vec<u32>>,
    specials_changed: bool,
    /// The weapons worn the last time their special actions were worked out (place and template) with the actions'
    /// numbers, and the whole list of numbers the window was last told.
    weapon_specials: (Vec<(u32, u32, Option<i64>)>, Vec<u32>),
    /// The item moves asked for and shown at once, until the server answers: from, to, and whether an item at `to`
    /// went the other way. A refusal takes the move back (seen live 2026-11-10: the server answers a move it takes with
    /// `ContainerAddItem` naming the old place and the new, and one it refuses with `CharacterAction` 0x92 naming the
    /// old place).
    moves_asked: Vec<(u32, u32, bool)>,
    /// The server has said the character can backstab (`CharacterAction` 0xb5): a sneak attack weapon in a hand
    /// then gives Backstab too.
    backstab: bool,
    /// The inventory places put into the trade with an NPC that is under way (`KnubotTrade`): the server says nothing
    /// when it takes them, only which items it gives back (`KnubotRejectedItems`).
    npc_given: Vec<u32>,
    specials_told: Option<Vec<u32>>,
    /// The item of each special attack the server listed, by its stat (the list's low template; Gamecode FUN_1006b14c makes
    /// an item of it at the character's level, FUN_1006a166 keeps the first for a stat): its range is the special's own.
    special_items: BTreeMap<u32, u32>,
    perk_locks: BTreeMap<u32, (Instant, f32)>,
    perk_actions_changed: bool,
    perks_changed: bool,
    /// The character an `/inspect` waits on: its info packet opens the info view on it when it comes.
    inspecting: Option<u32>,
    /// The worn items an `Inspect` answer brought, to be named and told.
    inspected: Option<(u32, Vec<mao_net::n3::Inspected>)>,
    /// Nano casts that involve the character, not yet told: (caster, target, nano).
    casts: Vec<(u32, u32, u32)>,
    /// The level of the characters and creatures whose info packets came.
    levels: BTreeMap<u32, u8>,
    /// The organization name of the characters an `OrgInfoPacket` told about.
    orgs: BTreeMap<u32, String>,
    /// Casts to show the cast effect of: (caster, nano program).
    cast_bursts: Vec<(u32, u32, u32, f32)>,
    /// When a character last cast a nano on itself, by (character, nano): the server repeats an aura's cast every few seconds.
    self_casts: std::collections::HashMap<(u32, u32), Instant>,
    /// The nanos the player asked to cast and when: those casts always show.
    asked_casts: std::collections::HashMap<u32, Instant>,
    /// Casts to show the flight and landing of: (caster, target, nano program).
    shots_pending: Vec<(u32, u32, u32)>,
    /// The hits that bend a character's mesh (`_GfxControlDeformer_t`), by the character and when they landed.
    deforms: std::collections::HashMap<u32, (mao_formats::gfx::Deform, Instant)>,
    /// The worn meshes of each character from its `AppearanceUpdate`: attachment position, static mesh instance and the texture
    /// instance that replaces the mesh's own (0 for none).
    equipment: BTreeMap<u32, Vec<(u8, u32, u32)>>,
    /// The creature (NPC template) a character is polymorphed into by a running nano program.
    morphs: BTreeMap<u32, u32>,
    /// The playfield is the Grid (`PlayfieldAnarchy_t::IsGrid`: its first area is named "Grid"): everyone is drawn as
    /// [`GRID_TEMPLATE`].
    grid: bool,
    /// Which way a character is sidestepping (-1 left, 1 right) while it is: only the player's own is known.
    strafing: BTreeMap<u32, i8>,
    /// Whether a character is moving backwards (its own: the back key; the others: the move against their facing).
    backing: BTreeMap<u32, bool>,
    /// Whether another character walks (true) or runs (false), by its movement mode as the original keeps it: the
    /// mode it was announced in (2 walk, 3 run) and the switches the server passes on (`WALK_MODE` 0x18, `RUN_MODE`
    /// 0x19); FUN_1006c370 picks the walk or run animations by that mode, not by the speed.
    walk_modes: BTreeMap<u32, bool>,
    /// The programs running on the other characters, each with the time it had left (milliseconds) when that was
    /// told, and when: those a character's full update lists, those the server starts on it while it is in view
    /// (`CharacterAction` 0x62 for the character: `program_started`), until the server takes one off (`Buff`:
    /// `program_ended`), its time is up, or the character goes. A target's NCU window, the auras, another's
    /// polymorph body and its vehicle are read from here.
    ///
    /// Until 2026-11-18 `Buff` was taken for "this program is running", repeated by the server every twenty seconds
    /// or so, and a program counted as running for thirty seconds after each. It is the opposite: `BuffIIR_c`'s exec
    /// (FUN_100726e5 → FUN_10051041) ends the program, and in the captures it comes when a program's time is up
    /// (five seconds after a five-second one's start, hundreds of times), when it is cancelled, and just before the
    /// 0x62 of a program cast again, which is what looked like a repeat.
    others_nanos: BTreeMap<u32, BTreeMap<u32, (u32, Instant)>>,
    /// The vehicle program (a Phasefront hoverboard or hoverbike) each character runs: its `ChangeMesh` spells, keyed on the
    /// body, give the vehicle body the character is drawn as (`Characters::vehicle`).
    riding: BTreeMap<u32, u32>,
    /// The body a character has in place of its own, as (NPC template, body scale in percent). One's own: a worn
    /// Yalmaha's `ChangeMesh` without criteria and its scale (`mao_formats::item::craft`), or the same of a running
    /// program. Another player's (since 2026-11-18): the `MonsterData` and `Scale` of its full update, a craft or a
    /// polymorph's creature, until it is announced without one or goes away; and a craft it puts on or takes off
    /// while in view (`others_wear`). A mech's body (`mechs`) wins over all of these.
    crafts: BTreeMap<u32, (u32, u32)>,
    /// The mech each player character sits in, as the mech's own stats (`MechInfoIIR_t` 0x58574239, handler
    /// FUN_10075646): the original keeps them at the character's +0x2c8 (`StatHolder_t`) and, while they are there, reads
    /// and sets every stat but those [`mech_keeps`] names in them in place of the character's own (the getter
    /// FUN_10059399, the setter FUN_1005a3b1): the mech's `RunSpeed` and health move the character, its `MonsterData` and
    /// `Scale` are the body. Stat 662 (0x296) holds the mech's number; set to 0 it drops the stats. Until 2026-12-06 the
    /// message was not read: an ordered mech left the character running at its own speed while the server moved the
    /// mech's, which pulled it back over and over.
    mechs: BTreeMap<u32, BTreeMap<u32, i64>>,
    /// One's own values of the stats a mech stands in for while one sits in it (`None`: not held): `stats` shows the
    /// mech's meanwhile, as the original's getter reads them, and these come back when one gets out (`sync_own_mech`).
    mech_saved: BTreeMap<u32, Option<i64>>,
    /// One's own character got into a mech (or its mech was told again): the play loop switches to running and tells the
    /// server, the movement 0x19, as the action 0x12 that FUN_10075646 runs for it does (FUN_10042fc9 → FUN_100427d6 →
    /// `N3Msg_MovementChanged(0x19)`).
    mech_run: bool,
    /// The values one's own stats had before a list set them for a while (the original's map at the stat helper's +8,
    /// FUN_10064d77 / FUN_1006420f; `None`: the stat was not held). See [`World::temp_stat`].
    saved_stats: BTreeMap<u32, Option<i64>>,
    /// The stats the worn items' wear lists set (`mao_formats::item::worn_sets`), as last worked out: a stat coming into
    /// it begins a temporary set, one leaving it ends it.
    worn_sets: BTreeMap<u32, i64>,
    /// Health and maximum from the info packets (the server answers an info request with them).
    health: BTreeMap<u32, (i64, i64)>,
    /// Other characters' stats as the server's `Stat` messages set them (FUN_100a2006 sets each on the dynel, which its
    /// full update did not: stat 224 `Features`, 215, 449 and 451 are what the attack check reads of a target, FUN_10069a9f).
    others_stats: BTreeMap<u32, BTreeMap<u32, i64>>,
    /// Each other character's `InPlay` (stat 194): set from its first full update's flags, bit 1 (the creation callback
    /// FUN_1007803b), set later by `CharInPlay` (`CharInPlayIIR_t`, FUN_10072b96) or a `Stat`. The targeting keys pass
    /// over one not in play (`N3Msg_GetCloseTarget`).
    in_play: BTreeMap<u32, bool>,
    /// The character's pets by their place in the pet window (`PetWindowModule_c`'s map: `AddPet` 0x1007f0f9 puts a new pet
    /// in the first free place from 1, `GetFreePetSlot` 0x1007ee0d), from the server's `AddPet` and `RemovePet`; a new
    /// playfield starts the list again, as the original's new client character does (its pets come again after it).
    pets: BTreeMap<u32, (u32, u32)>,
    /// The most nano each pet was seen to have (`pet_nanos`), the pet window's nano bar's full length, and the
    /// number last seen (for the log's line on a change).
    pet_nano_most: BTreeMap<u32, (i64, i64)>,
    /// The pets whose names flash red in the pet window, with how many times and since when: `PetToMaster` (`0d381f02`,
    /// `PetToMasterIIR_c`: read FUN_10076917, apply FUN_1007699d) to one's own character, command 1 with its count (the
    /// captures' 0x0a, with "Your pet is out of range") or command 2 with none, raises global signal +0x40 (FUN_10011fa1) with
    /// the pet and the count, which `PetView_c` (FUN_1007d273) takes as its flash counter (`pets::flash_value`).
    pet_flashes: BTreeMap<u32, (u32, Instant)>,
    /// The health each character was last known to have (from the damage events: the target's health after the hit).
    last_hp: BTreeMap<u32, i64>,
    /// The social action each character is doing: its name and when it began (from `SocialActionCmd`).
    socials: BTreeMap<u32, (&'static str, Instant)>,
    /// Each character's cast under way, for its casting animations (`CastAnimation`, `World::cast_animation`).
    casting: BTreeMap<u32, CastAnimation>,
    /// The characters sitting on the ground (their `SwitchToSit` movement, until a `LeaveSit` or another movement): drawn
    /// in the sitting-down animation (action 0xd5, `ground-start`), held.
    seated: std::collections::BTreeSet<u32>,
    /// The creatures announced sitting on the ground (`EntityInfo::move_mode` 8): they are there already, so they hold
    /// the ground's idle (action 0xd7) and do not sit down first. Arete Landing's Wounded Dockworkers are these: their
    /// template names `idle-sleep-ground` for that action, and they lie flat (the original's shot 474 of 2026-10-30).
    grounded: std::collections::BTreeSet<u32>,
    /// What the server last said of one's own sitting, for the play loop to take (its `sitting`): the full update one's
    /// own character is made from (Gamecode FUN_1007835c makes the dynel only when there is none, at the login and in a
    /// new playfield, and its vehicle reads the movement mode straight in, FUN_1006f587: mode 8 sitting on the ground, as
    /// a character that logged off by `/camp` comes back; any other standing), and the `CharacterAction`s 0x56 and 0x57
    /// for it, which give its movement controller sitting down and standing up (FUN_1006f2e1). The original's sit toggle
    /// (`N3Msg_SitToggle`, 0x10028fcb) sits by the movement 0x1e but stands only by asking 0x57: the character is up when
    /// the server's 0x57 comes back.
    own_seat: Option<bool>,
    /// The seated characters sleeping or lounging: their `WaitState` (stat 430), 0xf sleeping and 0x10 lounging, as the
    /// transitions `SwitchToSleepMode` (FUN_1006ec48) and `SwitchToLoungeMode` (FUN_1006edf2) set it. A `SocialActionCmd`
    /// of 0x44 or 0x45 (FUN_1007aec0) hands the movement controller 0x21 or 0x22; `CharacterAction` 0x57 (case 22) then
    /// asks `LeaveSleepMode` (0x29) or `LeaveLoungeMode` (0x2a) instead of `LeaveSit`, which go back to sitting on the
    /// ground (mode 8: FUN_1006ece8 and FUN_1006ee92 play the lie-down backwards into `idle-ground`).
    resting: BTreeMap<u32, u32>,
    /// The characters swimming (their `SwitchToSwimMode` movement, until a `LeaveSwimMode`; one's own also by the client's
    /// own test of the water's depth): drawn in the swim and idle-swim animations.
    swimming: std::collections::BTreeSet<u32>,
    /// The characters that died (`CharacterAction` 99, `Death`, from the one dying): the death's action (its `Parameter2`: 500
    /// `die-knees`, 503 `die-shot` ...) and when. Cleared by its `Despawn` or a new full update.
    dead: BTreeMap<u32, (u32, Instant)>,
    /// The corpse (its 0xc76a instance, from `CorpseFullUpdate`) left by each dead character: the one announced where the
    /// body lies. Using the body uses the corpse, as clicking a body does in the original (the corpse is what the server opens).
    corpses: BTreeMap<u32, u32>,
    /// The name a dead character had before its body took its corpse's name ("Remains of ..."), kept until its own
    /// `Despawn`: the original's dynel keeps its name until it goes (the corpse is a dynel of its own), so a hit or heal
    /// told about it meanwhile names the one that died (FUN_10012c3e, the name from the victim's stat holder).
    died_as: BTreeMap<u32, (String, bool)>,
    /// The corpses this client has no body for (one that lay there before the character came, or whose creature it
    /// never had): where each lies and how it looks by its own announcement (`mao_net::n3::corpse_look`). The
    /// original draws such a corpse by its own mesh, FUN_1007eaf0.
    remains: BTreeMap<u32, ([f32; 3], mao_net::n3::CorpseLook)>,
    /// The characters that died lately and where (kept past their `Despawn`, which the server sends just before the corpse).
    bodies: BTreeMap<u32, ([f32; 3], Instant)>,
    /// How the server moves the creatures (`FollowTarget`, `260f3671`, Gamecode's `FollowTargetIIR_c`, up to 30 places):
    /// along a path of places, which both of its types carry (`path_to_follow`). The client walks them there between
    /// the server's own position messages; a `SetPos` (`195e496e`) puts one down where it says.
    paths: BTreeMap<u32, Route>,
    /// The creatures a path just put on its first place: to be set on the ground under it at the next step
    /// (`walk_paths`, which has the ground; the message's reader has not).
    to_ground: std::collections::BTreeSet<u32>,
    /// Whether one's own character is walking, running or sidestepping this moment (its animation follows it exactly).
    own_moving: bool,
    /// One's own movement mode is walking (the walk/run toggle; the original's mode 2, else 3).
    own_walking: bool,
    /// One's own character flies (the original's fly mode, 7): the server ran the fly spell on it (`flying`), or, the
    /// client's own reading where no list came, a running program or a worn item has the spell
    /// (`mao_formats::item::grants_flight`).
    own_flying: bool,
    /// One's own character crawls: its `WaitState` (stat 430) is 0xe, which `SwitchToCrawlMode` (the movement 0x1b,
    /// FUN_1006eb8f) sets and `LeaveCrawlMode` (0x28, FUN_1006eb2c) sets back to 0. Kept from the movements the client
    /// sends: the Crawl tile's, and getting up (`stand_up`).
    own_crawling: bool,
    /// One's own character sat up from sleeping (`LeaveSleepMode`, FUN_1006ece8) and has not got up or lain down
    /// since: its `WaitState` is 0 then though it sits, where sitting up from lounging (FUN_1006ee92) gives 2
    /// ([`World::own_wait_state`]).
    own_woke: bool,
    /// The playfield does not allow flying (`playfield_forbids_flying`), which a flight item's requirements ask.
    no_flying: bool,
    /// The part of `own_flying` that comes from the running programs (the others are a worn item's and the server's
    /// spell list: the game loop joins them).
    nano_flying: bool,
    /// One's own flight from a program or a worn item was ended by what ends fly mode in the original (`end_flight`: the
    /// character action 0xac, a class-5 tower site near, the state flag 0x2000000): it stays ended until neither has the
    /// flying spell any more, as the original's would until a new list switched fly mode on again.
    flight_cut: bool,
    /// The other characters in fly mode (7): announced so (the movement mode in a player's full update), switched to
    /// it by a spell list of the server's (spell 0xcf92, `spelllist::Outcome::Fly`) or by the wear list of an item
    /// they put on in view (`others_wear`), until the list ends, the item comes off, they are announced otherwise,
    /// leave, or the playfield changes.
    flying: std::collections::BTreeSet<u32>,
    /// The creatures the server last sent running along their path or after their target (`FollowTarget`'s mode 0x19);
    /// the others walk.
    path_runs: std::collections::BTreeSet<u32>,
    /// Whom each character is fighting (the `Attack` message from it, its full update's `FightingTarget`; `StopFight` ends it):
    /// a fighting character has its weapon drawn (`WeaponHolder_t` +0x44 at 2, FUN_1006a1b1; 1 again at FUN_100690c8).
    fighting: BTreeMap<u32, u32>,
    /// Each fighting character's turn towards its target (`Facing`).
    facings: BTreeMap<u32, Facing>,
    /// The weapons' own ids (their `WeaponItemFullUpdate` identity) and templates.
    weapon_templates: BTreeMap<u32, u32>,
    /// When the client's reload is done (the weapon's stat 210 after the `Reload`), to tell "Reloading completed".
    reload_done: Option<Instant>,
    /// The weapons the characters hold, by (owner, place): the item's template (`WeaponItemFullUpdate`: the owner, the place in
    /// `Unknown2`'s low byte, the template in stat 702, `ACGItemTemplateID`).
    weapons: BTreeMap<(u32, u8), u32>,
    /// The characters with the dynel flag 0x800 (`SimpleChar_t` +0x138): set by a full update's flag bit 21 (FUN_1007835c) and
    /// by `CharacterAction` 0xa7 with parameter 2 not zero, cleared by 0xa7 with 0 (case 57, 0x1005e919). Its readers are the
    /// weapon holder's (+0x1d4): without it a weapon equipped in a place other than 0 empties the place 0 shown in the hand
    /// (FUN_1006ac49 from 0x83's FUN_1006b2dd); with it the weapon list draws its place 100 there (FUN_1006ab10, FUN_1006b14c).
    weapon_flag: std::collections::BTreeSet<u32>,
    /// Their Energy (stat 26: the rounds left), by (owner, place): `WeaponItemFullUpdate`'s, then each attack's `AmmoCount`
    /// (FUN_1006ae3c sets it when the weapon has the stat).
    weapon_energy: BTreeMap<(u32, u8), i64>,
    /// What the last attack of each (attacker, place) put on the place's weapon (FUN_1006ae3c: the target, the hit type +0x2c
    /// and the damage +0x30), for the attack notes' sounds (FUN_1009b9f3).
    attacks: BTreeMap<(u32, u32), (u32, i32, i64)>,
    /// The characters that died since the last frame, for their death's sound (`CharDie_t`, FUN_1007b803).
    died: Vec<u32>,
    /// The character itself is dead (GUI.dll `FlowControlModule_t::DeadMessage`: `m_isAlive` false and the movement input
    /// mode cleared) until it is back (`AliveMessage`: the arrival in a playfield, or health again).
    own_dead: bool,
    /// The health when it died: health above it is a revival.
    dead_health: i64,
    /// The nano casts under way, for their sounds (`CharCastNano_t`).
    nano_casts: crate::sounds::NanoCasts,
    /// The casts' sounds to play: (at whom, sound, delay, volume).
    cast_sounds: Vec<(u32, u32, f32, f32)>,
    /// The mines, traps and central controllers, for their sounds (`hazards`).
    hazards: crate::hazards::Hazards,
    /// The playfield's district music overrides (`ScriptIIR_t`).
    music_overrides: crate::sounds::MusicOverrides,
    /// Notum Wars seen on the character (the sound module's +0xbc: stat 389 bit 0 once, kept).
    expansion: bool,
    /// The script events come (`ScriptIIR_t`), run by the game loop.
    script_events: Vec<crate::sounds::ScriptIir>,
    /// The hazards' sounds to play: (sound, where).
    hazard_sounds: Vec<(u32, [f32; 3])>,
    /// Effects to make at a place (`CreateEffect2` at a dynel): (template, where, the colour `_EffectHandler_t::SetColor`
    /// gives it), for the viewer.
    placed_effects: Vec<(i32, [f32; 3], Option<u32>)>,
    /// The effects the server's spell lists made on characters (`SpellListIIR_t`, `spelllist`), not yet started: (character,
    /// effect template, seconds when the spell sets them).
    spell_effects_made: Vec<(u32, i32, Option<f32>)>,
    /// The spell lists' effects running on each character, drawn as its running programs' are: effect template → (when it began,
    /// its seconds). One without seconds runs until the character goes, as the original's stays until the list ends it.
    spell_effects: BTreeMap<u32, BTreeMap<i32, (Instant, Option<f32>)>>,
    /// The start and stop colours a 0xcfd4 spell gave the effect it made on a character (`spelllist::colours`): (character,
    /// effect template) → colours.
    spell_colours: BTreeMap<(u32, i32), ([f32; 4], [f32; 4])>,
    /// The spell lists' runs waiting on a delay or more hits (`spelllist::Queue`, each character's FUN_10002595 queue), and the
    /// moment the spell runner's clock starts (its seconds stand in for `GameTime_t` +0x28).
    spell_queue: crate::spelllist::Queue,
    spell_epoch: Option<Instant>,
    /// Each character's state flags (stat 224) as the spell lists' stuns change them (`spelllist::StateFlags`): one's own
    /// cannot move while neither bit 2 nor 4 is set.
    state_flags: BTreeMap<u32, crate::spelllist::StateFlags>,
    /// One's own stat 224 as its world entry gave it: what the counts of its state flags start from (FUN_1004496c, as the
    /// character is made), whatever the stat says by the time a spell list first changes them.
    own_born_flags: Option<u32>,
    /// The nano programs read for starting and ending them (`World::program`): each one's line and its own spell lists,
    /// read from the database once.
    programs: BTreeMap<u32, Arc<Program>>,
    /// The state flags' changes queued for later (`spelllist::Outcome::FlagsLater`, the character's signal holder's timed
    /// events, FUN_1002dfc8 / FUN_1002dc9e): (character, flags, added or taken away, due on the spell runner's clock).
    flag_events: Vec<(u32, u32, bool, f64)>,
    /// Each character's control state (`spelllist::Control`: fear, the spell 0xcff0) and its byte +0x21d, taken from its full
    /// update as it is made; one's own special attacks go nowhere while the byte is set.
    control: BTreeMap<u32, crate::spelllist::Control>,
    /// The playfield's districts (`sounds::DistrictMap`), for the characters' fight modes (`fight_mode`), and the fight mode
    /// of one's own character's district as last told (FUN_1003f5b2's +0x74; -1 before any).
    district_map: Option<std::sync::Arc<crate::sounds::DistrictMap>>,
    /// The playfield the character is in (the network loop's `current`; `combat::battlestation` asks it).
    playfield: u32,
    own_fight_mode: Option<i64>,
    /// Whether that district has a land control range (district data +0x44 above 0), for the grace's length.
    own_land_control: bool,
    /// The playfield's `FightModeHandler_t` (`destinations::FightModeHandler`, made anew with each playfield: it is the
    /// `PlayfieldAnarchy_t`'s) and the `FightModeUpdate`s waiting for their playfield's districts (FUN_10124e42's 2).
    fight_handler: mao_net::destinations::FightModeHandler,
    fight_updates: Vec<mao_net::destinations::DestinationList>,
    /// One's own PvP grace and disgrace periods (`combat::Periods`: the dynel's +0x138 bits 2 and 16, its part's +0xf4).
    periods: crate::combat::Periods,
    /// The lightning's strikes heard (where, seed) and the eye's jolts, for the viewer.
    strikes: Vec<([f32; 3], u32)>,
    jolts: Vec<f32>,
    /// The landings' places (Y up) for their effect 0x2c, for the viewer.
    landings: Vec<[f32; 3]>,
    /// The rounds guns fired at their attacks' notes (`gunfire`), for the viewer.
    gun_fired: Vec<crate::gunfire::Fired>,
    /// The melee energy weapons' hits at their attacks' notes (`blade`), for the viewer.
    blade_struck: Vec<crate::blade::Struck>,
    /// The melee specials' blows where they are heard, and Dimach's lights as its swing starts (the one who swings
    /// and a number of its own), for the viewer (`specials`).
    special_struck: Vec<crate::specials::Struck>,
    special_charged: Vec<(u32, u32)>,
    /// The melee specials told whose blows are yet to be shown, by the one who made them: the special, the weapon's
    /// place, the target, the damage, when it was told, and how many of its blows were shown.
    special_blows: BTreeMap<u32, (crate::specials::Special, u32, u32, i64, Instant, u8)>,
    /// Which round of its swing a character's next attack note is: the swing it counts in (when it began) and the
    /// rounds so far.
    swing_rounds: BTreeMap<u32, (Instant, u8)>,
    /// The effect scripts' visuals this frame (the sky), for the viewer.
    sky_frame: Option<crate::fxs::visuals::Frame>,
    /// Each character's last attack (`AttackInfo`, `MissedAttackInfo`, `SpecialAttackInfo`): the weapon's place, when, a number
    /// picking the swing (`swing_rand`), and the animation class (0xb, or a special's).
    swings: BTreeMap<u32, (u32, Instant, u32, u32)>,
    /// The natural weapon each character's last `AttackInfo` named by its code (the message's last word, which FUN_1006ae3c
    /// looks up among the items FUN_1006b14c made, FUN_10068c19); 0 for a weapon in a place.
    swing_codes: BTreeMap<u32, u32>,
    /// The CRT `rand()` each swing's variant is picked by: FUN_10045976 takes `rand() % count` of an action's variants at each
    /// start (the original's state is the CRT's own, shared with its other callers, so its sequence cannot be matched).
    swing_rand: crate::audio::Rand,
    /// The special each character has queued (`CharSecSpecAttack` from the server: FUN_10068cd9 pushes the special's stat on
    /// the attack part's queue at +0x8c, whose front FUN_10068aa3 gives the next `SpecialAttackInfo` its animation class).
    queued_specials: BTreeMap<u32, u32>,
    /// The delay (hundredths) of the last perk action the server queued (`QueuePerk`, 0x50), shown as the "Special" timer bar.
    queued_perk: Option<u32>,
    /// The character's timer list (Gamecode's +0x1e8: attacks, specials, nano casts, items, reloads) and its bars
    /// (`TimerSystemModule_t`), moved on each frame by [`World::tick_timers`].
    timers: crate::timers::TimerList,
    timer_bars: crate::timers::TimerBars,
    /// When the timers last moved on.
    timers_moved: Option<Instant>,
    /// The client's own nano cast under way (FUN_1005141d's cast, +0x18 its timer's place) and when it lands.
    own_cast: Option<(usize, Instant)>,
    /// The CRT's `rand()` for the attack timers' start (FUN_10068331).
    timer_rand: crate::audio::Rand,
    /// The characters the server put in the sneak mode (`CharacterAction` 0xa2: movement 0x1c), until another movement mode.
    sneaking: std::collections::BTreeSet<u32>,
    /// Another character's `Scale` (stat 360) in the modifier map, and the part of it its body was last sized with
    /// ([`World::scale_modified`], [`World::body_scale`]).
    scale_mods: BTreeMap<u32, (i64, i64)>,
    /// The server told one's own sneaking character to leave the sneak mode (`leave_sneak`): the play loop sends the
    /// movement that leaves it (0x24), as the original's vehicle does.
    sneak_left: bool,
    /// The specials the server timed (skill stat, seconds; 0 = ready again), not yet given to the hotbars.
    special_events: Vec<(u32, f32)>,
    /// The skills the server has locked (`SpecialUsed`, Gamecode FUN_10064fb4's list): until when, by the stat. A locked
    /// special is not asked for again: the game's wait line instead (`feedback::unable_to_perform`).
    special_locks: std::collections::HashMap<u32, Instant>,
    /// Lines the server's game messages made (damage, healing, "You successfully perform ..."), for the chat window.
    game_lines: Vec<crate::chatwindow::Line>,
    /// The floating texts the fight lines made (FUN_10012c3e → FUN_10011171, `feedback::text_colour`), not yet handed to the
    /// viewer: the character over whom, the text and its colour (ARGB).
    combat_texts: Vec<(u32, String, u32)>,
    /// The containers (corpses, chests, the bank, the overflow, the organization's) the character has open, each in a window
    /// of its own (GUI.dll's `SlotContainerOpened`, 0x100c7bef: one view per container identity), and whether that changed.
    loots: Vec<Loot>,
    /// How many times each container was opened: a window shut comes up again when its container is opened anew.
    loot_opened: BTreeMap<(u32, u32), u32>,
    loot_changed: bool,
    /// Where the character stood when the bank came (Gamecode FUN_1007254b keeps it at the container list's +0x90), while
    /// the bank is open: walking more than 5 m away from it closes the bank (FUN_1003f8fc).
    bank_anchor: Option<[f32; 3]>,
    /// Characters of the team (or, in a raid, the raid) whose full update came: the game loop names each to the server
    /// (`CharacterAction` 0x80, Gamecode FUN_1006610b from the full update's apply FUN_1007835c).
    team_seen: Vec<u32>,
    /// One's own backpacks that are open (a bag of the inventory the character used), by the bag's identity, and
    /// whether any changed.
    bags: BTreeMap<(u32, u32), Loot>,
    /// The bags looked into for the item index only (`itemindex.rs`): known, but with no window.
    silent_bags: std::collections::BTreeSet<(u32, u32)>,
    bags_changed: bool,
    /// The last full position report (`0x16`) the server sent of one's own character (its echo of ours, or its own when it
    /// refuses a move: then it repeats the last place it took, every few seconds). Only logged: the original ignores the
    /// server's movement messages of one's own character (FUN_1006c20f).
    own_report: Option<[f32; 3]>,
    /// An `N3Teleport` within the playfield of one's own character (a generated mission's move): the destination and rotation,
    /// for the play loop to put the character at at once.
    own_teleport: Option<([f32; 3], [f32; 4])>,
    /// The playfield stopped by an `N3Teleport` of one's own character to another place (`n3EngineClient_t::StartTeleport`,
    /// N3.dll 0x100076ad: `StopPlayfield` kills its dynels and the character stands still) until the playfield message: since when.
    playfield_stopped: Option<Instant>,
    /// A corpse whose contents just arrived and have not been auto-looted yet: its handle and the places to take.
    fresh_corpse: Option<(u32, Vec<u32>)>,
    /// The takes into the inventory sent and not yet answered (when each was sent): each holds one of the backpack's
    /// free places ([`World::hold_place`]).
    places_held: Vec<Instant>,
    /// With a shop open, the items put into the purchase and not yet come (low id, high id, quality): a bought backpack
    /// comes only as a container with nothing in it, [`World::bought_bag`].
    buying: Option<Vec<(u32, u32, u32)>>,
    /// The items one's own backpacks are, as their announcements say, by the container's number.
    bag_items: std::collections::HashMap<u32, (u32, u32, u32)>,
    /// The items other characters' backpacks are, by the container's number: a trade partner's, announced as they put
    /// it into the trade (the live trades of 2026-12-25).
    offered_bags: std::collections::HashMap<u32, (u32, u32, u32)>,
    /// One's own items in a trade with a player, by their slot in the trade's inventory: out of the inventory while they
    /// are in it ([`World::trade_item_in`]).
    trade_own: crate::shop::TradeSlots<Option<inventory::Entry>>,
    worn: Vec<inventory::Entry>,
    /// The backpack places of items that came new (given by the server, taken from a corpse or a chest, out of the
    /// overflow, or new in a full list of the inventory), for the bag rules (`bagrules.rs`) to put away. Not the items the
    /// player moved by hand: out of a bag, out of the bank, taken off.
    arrivals: Vec<u32>,
    mods_dirty: bool,
    /// The identity type each entity was first heard of with (what a use message names it by).
    types: BTreeMap<u32, u32>,
    /// The client's selected target as the requirements see it: what `N3Msg_SelectedTarget` (0x10017790) keeps in the
    /// own character's +0x1d0 object at +0x5c (FUN_1003fd9f), copied from the loop's selection before it is judged.
    selected: Option<u32>,
    /// The items standing in the world (`SimpleItemFullUpdate` with a place), by instance: their flags (stat 0, the
    /// dynel's +0x4c that the flag checks of vtable +0x14 read, FUN_10003d5b) and template (stat 23), for what an attack at
    /// one asks (FUN_10069a9f).
    item_dynels: BTreeMap<u32, (u32, u32)>,
    /// The vending machines (booths: shops, and the mission booths' companions) with their positions.
    vendors: BTreeMap<u32, [f32; 3]>,
    /// The Notum Wars tower sites of each playfield heard of (`PlayfieldAllTowers`, then `PlayfieldTowerUpdateClient`;
    /// `mao_net::landcontrol`), the playfield the last list was for, and whether the map should be told.
    towers: BTreeMap<u32, Vec<mao_net::landcontrol::Tower>>,
    tower_playfield: u32,
    towers_changed: bool,
    /// The tower sites' lightning (`tower_lightning`): the land control's clock, the time gathered for the next round of
    /// rolls, the rolls' numbers, the pairs of towers a bolt is to be made between, and the bolts made, for the frame.
    tower_clock: f32,
    tower_roll_due: f32,
    tower_rand: crate::audio::Rand,
    tower_bolts_made: Vec<(u32, u32)>,
    tower_bolts: Vec<crate::effects::Bolt>,
    /// The playfield's land-control map (`LandControlMap_t`, 0xf4248, loaded with its districts) and the character's
    /// district name and land control level range (`N3Msg_GetLCDistrictInfo`), with whether the map should be told.
    land_map: Option<std::sync::Arc<mao_formats::landcontrolmap::LandControlMap>>,
    land_map_changed: bool,
    lc_district: Option<(String, i32, i32)>,
    lc_district_changed: bool,
    /// The player cities' houses blob of each playfield (`PlayfieldAllCities`).
    cities: BTreeMap<u32, Vec<u8>>,
    /// The houses of the playfield the character is in (`crate::houses`), and whether the list changed since they were
    /// last put into the scene.
    houses: Vec<mao_net::landcontrol::House>,
    houses_changed: bool,
    /// The terminals the server announces (`SimpleItemFullUpdate` on a `0xc73d` with a place): in an instance (ICC's shops) the
    /// playfield's own terminals go by these ids, not by their dynel table's.
    terminals: BTreeMap<u32, [f32; 3]>,
    /// An instanced playfield's runs of ids for its built-in objects (kind, first table index, count, first id: the playfield
    /// message's [`Message::instance_runs`]); empty where the table's ids are the server's.
    instance_runs: Vec<(u32, u32, u32, u32)>,
    /// The character's overflow (`0x6e`): what was given with no room for it, or is on its way in (Gamecode: a second
    /// `NewInventory_t` of the character, made empty with it, FUN_1004b5f1). A `TemplateAction` into it puts an item at
    /// its first free place (FUN_1004d68c), the server's `ContainerAddItem` from `(0x6e, place)` brings one into the
    /// inventory (FUN_1003917d), and an `InventoryUpdate` with the handle 0x6e gives the whole list and opens its window.
    overflow: Vec<inventory::Entry>,
    /// The doors of the playfield by number: the key of the door's model in `props` and its position (from the dynel table).
    door_slots: BTreeMap<u8, (u32, [f32; 3])>,
    /// The server's ids of the doors (from their status messages) and until when each door (by number) stays open.
    door_ids: std::collections::BTreeSet<u32>,
    /// The template (`StaticInstance`, stat 23) of each door the server announced (a generated mission's): its model.
    door_templates: BTreeMap<u32, u32>,
    doors_open: BTreeMap<u8, Instant>,
    /// The doors the character's touch holds open: they shut as it leaves (`Door_t`'s frame, FUN_1007ff44).
    doors_touched: std::collections::BTreeSet<u8>,
    /// The doors the server said stay open with nobody at them (`door_stays`).
    doors_stay: std::collections::BTreeSet<u8>,
    /// Each door's body sphere (`door_sphere`), where its mesh is known.
    door_spheres: std::collections::HashMap<u8, (f32, f32)>,
    /// The machines the server announces with a model (mesh instance, position, rotation): drawn like the other entities.
    props: BTreeMap<u32, (u32, [f32; 3], [f32; 4])>,
    /// The travel list of the playfield, from the server (until taken).
    destinations: Option<mao_net::destinations::DestinationList>,
    /// The places a grid exit leads to, when the server sends them (for the teleport target window), and the list's
    /// token, which goes back with the answer.
    grid_list: Option<mao_net::grid::List>,
    /// The city controller's session (from the server's "open a GUI session" to its "close"), and whether it changed
    /// (or ended) since the window was last told.
    city: Option<crate::cityterminal::Session>,
    city_changed: bool,
    /// The controller's map is to be told the houses and the building items again.
    city_map_due: bool,
    grid_token: Vec<u8>,
    /// The server's word on the character's place in the battlestation's queue, for the signup terminal's window.
    queue_place: Option<i32>,
    /// The laser tags of the server's list, the battlestation's messages and a tower item's checklist answer, for
    /// their windows (`mao_net::notum`).
    laser_tags: Option<Vec<mao_net::notum::LaserTag>>,
    battle_events: Vec<crate::battlestation::Event>,
    checklist: Option<u32>,
    /// The server refused the attack sent (`CharacterAction` 0x76): the loop's mark of an attack on its way goes.
    attack_refused: bool,
    /// The usable objects the server announces (doors, mail terminals, booths: identity type
    /// 0xc76a, message `4f474e05`) with their positions; targeted with Ctrl+Tab and used with E.
    objects: BTreeMap<u32, [f32; 3]>,
    /// The playfield's built-in terminals, booths and signs (`crate::table_dynels`): picked with the mouse, used and
    /// described like the others.
    table: Vec<(u32, u32, [f32; 3], u32, String)>,
    /// Their meshes, for the mouse (`crate::table_pick_meshes`), by kind and instance.
    table_meshes: std::collections::HashMap<(u32, u32), (Arc<crate::picking::PickMesh>, mao_formats::model::Matrix, u32)>,
    /// The models of the objects the server announces with one (`props`), for the mouse, by the model's instance: read once
    /// (`World::read_prop_pick_meshes`).
    prop_pick_meshes: std::collections::HashMap<u32, Option<Arc<crate::picking::PickMesh>>>,
    /// The kind of mission each of the playfield's mission terminals gives, by its table number (`mission_terminals`).
    mission_kinds: std::collections::HashMap<u32, u8>,
    /// Pages for the info view (a target's description), until taken.
    info_urls: Vec<String>,
    /// Windows to open (by `Ui::set_window` name), until taken.
    open_windows: Vec<&'static str>,
    /// A new level's notices set (`notices::IP` ...), until taken.
    notices: Vec<usize>,
    /// The game server's id: the source of its messages (`Client_t`'s +0xac, the `X-Anarchy-ServerID` of the web pages).
    server_id: u32,
    /// A web page to open (the market terminal's), until taken.
    browser: Option<crate::browser::Request>,
    /// The template (`StaticInstance`, stat 23) of each vending machine the server announced: its prices' stats.
    vendor_templates: BTreeMap<u32, u32>,
    /// Each vending machine's name (its `NameTemplate` item's, stat 446).
    vendor_names: BTreeMap<u32, String>,
    /// A machine's outer texture (`OverrideTexture`, stat 336), put on its mesh's outer materials.
    prop_textures: BTreeMap<u32, u32>,
    /// How a machine's or thing's model is animated: its `AnimPlay` (stat 501) and `AnimPos` (500) and when they were
    /// told (see [`prop_anim_time`]). One without an entry stands still in its first pose.
    prop_anim: BTreeMap<u32, (u32, u32, Instant)>,
    /// The statels' moving parts (`crate::AnimatedPart`), drawn each frame.
    animated_statels: Arc<Vec<crate::AnimatedPart>>,
    /// The doors that open as the character comes up to them (by number): those that are not locked.
    approach_doors: std::collections::HashSet<u8>,
    /// What the locked door's question reads of each door (`door_may_pass`): the table's, an announced door's own,
    /// and the key the server's word on the door sets.
    door_stats: std::collections::HashMap<u8, crate::DoorStats>,
    /// Whether the playfield is an owned building's inside (its playfield message says so, `Message::owned_building`).
    owned_inside: bool,
    /// Whether the playfield is a generated building (a mission or Shadowlands dungeon: `Message::generated`), whose doors
    /// no table numbers ([`World::door_number`]).
    in_generated: bool,
    /// The keys the character holds (stat 195 of each item's template), and what they were read for: the items' count
    /// and ids added up, so that they are read again when the items change.
    held_keys: (u64, Vec<u32>),
    /// When the resurrection shock was last counted down (`tick_shock`).
    shock_at: Option<Instant>,
    /// The playfield's own door props (`static_props`' keys) and their numbers: a door the server announces takes the
    /// number's slot with its own id, and the table's prop still swings and goes with that door.
    door_props: BTreeMap<u32, u8>,
    /// Each door's last change: opening (true) or closing, and when (its animation runs from then).
    door_motion: BTreeMap<u8, (bool, Instant)>,
    /// Each door's sounds, opening and closing (`door_sound_pair`; 0: none), and the ones due to be played, with
    /// their doors' places.
    door_sounds: BTreeMap<u8, (u32, u32)>,
    door_sounds_due: Vec<(u32, [f32; 3])>,
}

/// A fighting character turning to face its target, as its state machine does: `CharFight_t` (FUN_1007bd5f, its step
/// FUN_1007bdd3) looks every 0.67 s (0x101627e4) while the character stands, and when its facing is more than 0.26 rad
/// (0x101627e0) off the line to the target it becomes `CharTurn_t` (FUN_1007c9b0, the angle from FUN_1007c793), which turns at
/// 9 (0x101629a4) × 100/125 rad a second (FUN_1007c8af) until less than 0.005 rad (0x10162988) is left, then fights on.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Facing {
    /// The time since the last look (CharFight_t +0xc).
    timer: f32,
    /// A turn under way: the angle left and its direction (CharTurn_t +0x10, +0x18).
    turn: Option<(f32, f32)>,
}

impl Facing {
    /// One frame: the new heading (`atan2(dx, dz)` of the facing) of a character at `at` fighting one at `target`.
    fn step(&mut self, heading: f32, at: [f32; 3], target: [f32; 3], moving: bool, dt: f32) -> f32 {
        if let Some((left, dir)) = self.turn {
            let step = (9.0 * 100.0 / 125.0 * dt).min(left);
            let left = left - step;
            // (a fresh CharFight_t starts its timer at 0)
            self.turn = if left < 0.005 { None } else { Some((left, dir)) };
            if self.turn.is_none() {
                self.timer = 0.0;
            }
            return heading + dir * step;
        }
        self.timer += dt;
        if moving {
            self.timer = 0.0;
            return heading;
        }
        if self.timer <= 0.67 {
            return heading;
        }
        self.timer = 0.0;
        let (dx, dz) = (target[0] - at[0], target[2] - at[2]);
        if dx == 0.0 && dz == 0.0 {
            return heading;
        }
        // (the signed angle from the facing to the target, flat on the ground)
        let off = (dx.atan2(dz) - heading + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
        if off.abs() > 0.26 {
            self.turn = Some((off.abs(), off.signum()));
        }
        heading
    }
}

/// The game's resources, for the item names and stats the fight lines need (set when play starts).
static ITEM_DB: std::sync::OnceLock<Arc<ResourceDatabase>> = std::sync::OnceLock::new();

/// The database for the item and nano lookups, once the game or a test has set it.
pub(crate) fn item_db() -> Option<Arc<ResourceDatabase>> {
    ITEM_DB.get().cloned()
}

/// The database for the item and nano lookups, where the game's own start has not set it (a test, a picture of the
/// interface).
pub(crate) fn set_item_db(db: Arc<ResourceDatabase>) {
    let _ = ITEM_DB.set(db);
}

/// The skills an item's use (`kind` the item templates') or a nano program's run (0xfde85) locks: its spells of
/// function 53033, whose value 0 is the skill's stat and 39 the seconds. The starter's Health and Nano Stim:
/// `(0, 123), (39, 40)`, First Aid for 40 seconds, and the server refuses the stim for as long. Kept once read.
pub(crate) fn lock_skills(kind: u32, template: u32) -> Vec<u32> {
    static KEPT: std::sync::Mutex<BTreeMap<(u32, u32), Vec<u32>>> = std::sync::Mutex::new(BTreeMap::new());
    if let Some(known) = KEPT.lock().unwrap_or_else(|e| e.into_inner()).get(&(kind, template)) {
        return known.clone();
    }
    let Some(db) = ITEM_DB.get() else { return Vec::new() };
    let mut skills: Vec<u32> = db
        .get(mao_formats::resource::Id { kind, instance: template })
        .ok()
        .flatten()
        .map(|data| mao_formats::spell::lists(&data).into_iter().flat_map(|(_, spells)| spells).filter(|s| s.kind == 53033).filter_map(|s| s.stats.iter().find(|v| v.0 == 0).map(|v| v.1 as u32)).filter(|s| *s != 0).collect())
        .unwrap_or_default();
    skills.sort_unstable();
    skills.dedup();
    KEPT.lock().unwrap_or_else(|e| e.into_inner()).insert((kind, template), skills.clone());
    skills
}

/// A stat of an item template, kept once read: what hangs on a weapon's hand is asked for every armed character with each
/// update, and the pointer asks the `Can` of every table dynel.
fn template_stat(template: u32, stat: u32) -> Option<i64> {
    static KEPT: std::sync::Mutex<BTreeMap<(u32, u32), Option<i64>>> = std::sync::Mutex::new(BTreeMap::new());
    // (nothing is kept before the database is there: a test, the first moments)
    let db = ITEM_DB.get()?;
    if let Some(&value) = KEPT.lock().unwrap_or_else(|e| e.into_inner()).get(&(template, stat)) {
        return value;
    }
    let data = db.get(mao_formats::resource::Id { kind: mao_formats::item::TEMPLATE, instance: template }).ok().flatten();
    let value = data.and_then(|d| mao_formats::item::Item::parse(&d)?.stat(stat)).map(|v| v as i64);
    KEPT.lock().unwrap_or_else(|e| e.into_inner()).insert((template, stat), value);
    value
}

/// The colour a weapon template's blade glows in when it is a melee energy weapon's (`blade::tint`), kept once read: it
/// is asked for every armed character with each update.
fn blade_tint(template: u32) -> Option<[u8; 3]> {
    static KEPT: std::sync::Mutex<BTreeMap<u32, Option<[u8; 3]>>> = std::sync::Mutex::new(BTreeMap::new());
    let db = ITEM_DB.get()?;
    if let Some(&value) = KEPT.lock().unwrap_or_else(|e| e.into_inner()).get(&template) {
        return value;
    }
    let data = db.get(mao_formats::resource::Id { kind: mao_formats::item::TEMPLATE, instance: template }).ok().flatten();
    let value = data.and_then(|d| crate::blade::tint(&d));
    KEPT.lock().unwrap_or_else(|e| e.into_inner()).insert(template, value);
    value
}

/// An item template's `Can` stat (30).
fn template_can(template: u32) -> Option<i64> {
    (template != 0).then(|| template_stat(template, 30)).flatten()
}

/// The kinds of weapon an item template is ([`mao_formats::item::weapon_flags`]), kept once read.
fn template_weapon_flags(template: u32) -> u32 {
    static KEPT: std::sync::Mutex<BTreeMap<u32, u32>> = std::sync::Mutex::new(BTreeMap::new());
    if let Some(&flags) = KEPT.lock().unwrap_or_else(|e| e.into_inner()).get(&template) {
        return flags;
    }
    let Some(db) = ITEM_DB.get() else { return 0 };
    let flags = db.get(mao_formats::resource::Id { kind: mao_formats::item::TEMPLATE, instance: template }).ok().flatten().map_or(0, |d| mao_formats::item::weapon_flags(&d));
    KEPT.lock().unwrap_or_else(|e| e.into_inner()).insert(template, flags);
    flags
}

/// A stat of a nano program (type 0xfde85).
/// Whether a cast of a nano with this attack time (its stat 294, hundredths of a second) shows the casting stance.
/// The original stands a character in it only while its list of casts under way has one (FUN_1007c8af), and a cast
/// whose time comes to nothing is run at once and never waits in the list (FUN_1005141d: the time from the nano, less
/// the caster's skill; nothing for a nano the function at its +0x14 answers for). So the nanos with no attack time show
/// no casting: the ones the items cast (a recharger's regeneration), the auras' and the playfields' own (seen by the
/// user 2026-11-11, who named the rechargers and the keepers' auras). The caster's skill can bring a time down to
/// nothing too: [`cast_seconds`], used for one's own casts, whose skill is known.
fn takes_time_to_cast(attack_time: Option<i64>) -> bool {
    attack_time.is_some_and(|t| t > 0)
}

/// How long a cast takes (Gamecode FUN_1005141d, 0x100514c0 on): the nano's attack time (stat 294, hundredths of a
/// second) less what the caster's nano initiative takes off (stat 149: half of it up to 1200, a sixth of what is above
/// and 600) less the caster's aggression setting (stat 51, -100 defensive to 100 aggressive: a second either way), not
/// under nothing and not under the nano's own least (stat 523, where it has one: 1234567890 is none). Nothing: the cast
/// is run at once and the caster never takes its casting stance. (The nano's flag 0x80000, which makes the time nothing
/// whatever the stats, is taken before: `timers::instant_cast`.)
fn cast_seconds(attack_time: i64, least: Option<i64>, initiative: i64, aggression: i64) -> f32 {
    let off = if initiative <= 1200 { initiative as f32 * 0.5 } else { (initiative - 1200) as f32 / 6.0 + 600.0 };
    let mut seconds = (attack_time as f32 / 100.0 - off / 100.0 - aggression as f32 / 100.0).max(0.0);
    if let Some(least) = least.filter(|l| *l != 1_234_567_890) {
        seconds = seconds.max(least as f32 / 100.0);
    }
    seconds
}

fn nano_stat(nano: u32, stat: u32) -> Option<i64> {
    let data = ITEM_DB.get()?.get(mao_formats::resource::Id { kind: 0xfde85, instance: nano }).ok().flatten()?;
    mao_formats::item::Item::parse(&data)?.stat(stat).map(|v| v as i64)
}

/// What starting and ending a nano program on a character takes of its template (FUN_100517f3, FUN_10050b90): its line
/// (`combat::NanoLine`, for the programs it replaces) and its own spell lists as it starts and as it ends
/// (`spelllist::program_lists`).
struct Program {
    line: crate::combat::NanoLine,
    start: Vec<(Vec<mao_formats::spell::Spell>, bool)>,
    end: Vec<(Vec<mao_formats::spell::Spell>, bool)>,
}

/// A nano program's template (type 0xfde85), as the game's database holds it.
fn nano_template(nano: u32) -> Option<Vec<u8>> {
    ITEM_DB.get()?.get(mao_formats::resource::Id { kind: mao_formats::item::NANO_TEMPLATE, instance: nano }).ok().flatten()
}

/// The name of an item template.
fn template_name(template: u32) -> Option<String> {
    let data = ITEM_DB.get()?.get(mao_formats::resource::Id { kind: mao_formats::item::TEMPLATE, instance: template }).ok().flatten()?;
    Some(mao_formats::item::Item::parse(&data)?.name)
}

/// The line for an `Absorb` (the character's armour soaked up damage of a type) or a `ShieldAttack` (a damage shield struck the character).
/// What an `InventoryUpdate` lists for a container the character used.
struct Loot {
    identity: (u32, u32),
    handle: u32,
    entries: Vec<inventory::Entry>,
}

/// The weapon `creature_parts` is given for a swing of a natural weapon (`EntityInfo::natural_weapons`, CMB-016): no template of
/// its own to read, the body's own attack (action 0xb) is played.
const NATURAL_WEAPON: u32 = u32::MAX;

/// Entities spawned by the game (the backyard's monsters, which are dressed like players) have ids from here up;
/// characters have lower ones (seen in the captures and live).
const DYNAMIC_NPC: u32 = 0x7a00_0000;

/// The server's announcement of a usable object, and the identity type of those objects.
const OBJECT_ANNOUNCE: u32 = 0x4f474e05;
/// `InventoryUpdate` (a container's contents), `ContainerAddItem` (an item moved) and the despawn of an object.
const INVENTORY_UPDATE: u32 = 0x4e536976;
const CONTAINER_ADD_ITEM: u32 = 0x47537a24;
/// `SpecialAttackWeapon`: a character's special attacks.
const SPECIAL_ATTACK_WEAPON: u32 = 0x1d3c0f1c;
/// `TeamMember` and `TeamMemberInfo`: a team member and their health and nano.
const TEAM_MEMBER: u32 = 0x46312d2e;
const TEAM_MEMBER_INFO: u32 = 0x28784248;
/// `Skill`: skills raised with IP (both ways).
const SKILL: u32 = 0x3e205660;
/// `MechInfoIIR_t` (`n3InfoItemRemote_t::MapToKey("MechInfoIIR_t")`), see [`World::mech_info`].
const MECH_INFO: u32 = 0x58574239;
/// The value `StatHolder_t` keeps for a stat it does not hold (FUN_10009d97 fills its 1200 places with it, FUN_1002e519
/// passes it over when one set is taken into another).
const STAT_UNSET: i64 = 1_234_567_890;
/// The stat holding the number of the mech a character sits in (0x296; FUN_10075646 sets it, `N3Msg_MovementChanged`
/// sends no jump while it is set).
const MECH_STAT: u32 = 662;

/// A `MechInfoIIR_t` as its reader FUN_10075557 takes it: after the lead byte a word, and when it is not 0 the mech's
/// stats (FUN_10009dad: a count and (stat, value) pairs), then an identity (the weapon, `weapon`) and the mech's
/// number; when it is 0 only the identity, and the number stays 0.
#[derive(Debug, PartialEq)]
struct MechInfo {
    stats: Option<Vec<(u32, i64)>>,
    weapon: (u32, u32),
    number: u32,
}

fn read_mech_info(data: &[u8]) -> Option<MechInfo> {
    let word = |at: usize| data.get(at..at + 4).map(|b| u32::from_be_bytes(b.try_into().unwrap()));
    let has_stats = word(1)? != 0;
    let mut at = 5;
    let mut stats = None;
    if has_stats {
        let count = word(at)? as usize;
        at += 4;
        let mut list = Vec::with_capacity(count.min(data.len() / 8));
        for _ in 0..count {
            list.push((word(at)?, word(at + 4)? as i32 as i64));
            at += 8;
        }
        stats = Some(list);
    }
    let weapon = (word(at)?, word(at + 4)?);
    let number = if has_stats { word(at + 8)? } else { 0 };
    Some(MechInfo { stats, weapon, number })
}

/// Whether a character in a mech keeps a stat as its own: FUN_10057c60's list, which the stat getter FUN_10059399 and
/// setter FUN_1005a3b1 ask before they turn to the mech's stats (every other stat is the mech's).
fn mech_keeps(stat: u32) -> bool {
    matches!(
        stat,
        0xd7 | 0x15d | 0xfb | 0x1c7 | 9 | 0x8c | 0x1d6 | 0x1d7 | 0x1d8 | 0x249 | 0x24a | 0xc4 | 0x21 | 0xb3 | 0x296 | 4 | 0x3c
            | 0x25 | 0x185 | 0x34 | 0xa9 | 0x28 | 0xb2 | 0x3d | 0x35 | 0x36 | 0x39 | 0x15e | 0xb6 | 0x14d | 0x251 | 0x250 | 0x14e
            | 0x44 | 0x45 | 0x267 | 0x298 | 0x241 | 0x29b | 0x29a | 0x299 | 0x268 | 0x29d | 0x3b | 0xb5 | 0xb4 | 0x170 | 0x29c
            | 0x29e | 0x33 | 0xc2 | 0x40 | 6 | 0xd5 | 5 | 0x144 | 0x210 | 0x183 | 0x24b | 0x252 | 0xf8 | 0x237..=0x23d | 0x2a0
            | 0x7d | 0x7e | 0x9d..=0xa3 | 0x8d | 0xf7 | 0x2a2..=0x2ac | 0x230..=0x236 | 0x240 | 0x2b7..=0x2b9
    )
}
/// `AddTemplate`: an item added to the inventory.
const ADD_TEMPLATE: u32 = 0x052e2f0c;
/// `TemplateAction`: an item template named to a place (into the overflow window: the next item to come in).
const TEMPLATE_ACTION: u32 = 0x35505644;
/// A backpack's own announcement (its identity is the container's, type 0xc749): who owns it, where it is, and its
/// stats, the item's template among them.
const BACKPACK_ANNOUNCE: u32 = 0x465a5d73;

/// A backpack announced as given to `own` and not yet put anywhere: the item it is (low id, high id, quality).
///
/// The message, as the captures have it: a byte, a word 0xb, the owner's identity, the playfield, two words, then
/// two bytes that are 0x71 0x6f for a backpack on its way into the inventory (a new character's survival pack on
/// its first arrival; the same pack reads 0x0e 0x33 at every later login, when the character's own list has it),
/// two words, a word, and pairs of a stat and its value: 23 and 702 the low template, 703 the high one, 701 the
/// quality.
fn backpack_given(data: &[u8], own: u32) -> Option<(u32, u32, u32)> {
    backpack_told(data, own).filter(|_| data.get(25..27) == Some(&[0x71, 0x6f]))
}

/// A backpack of `own`'s, wherever it is: the item it is (low id, high id, quality).
fn backpack_told(data: &[u8], own: u32) -> Option<(u32, u32, u32)> {
    backpack_item(data).filter(|b| b.0 == own).map(|b| b.1)
}

/// An announced backpack's owner (a character) and the item it is (low id, high id, quality).
fn backpack_item(data: &[u8]) -> Option<(u32, (u32, u32, u32))> {
    let word = |at: usize| data.get(at..at + 4).map(|w| u32::from_be_bytes(w.try_into().unwrap()));
    if word(5)? != 0xc350 {
        return None;
    }
    let stat = |wanted: u32| (39..data.len().saturating_sub(7)).step_by(8).find(|&at| word(at) == Some(wanted)).and_then(|at| word(at + 4));
    let low = stat(702).or_else(|| stat(23))?;
    Some((word(9)?, (low, stat(703).unwrap_or(low), stat(701).unwrap_or(1))))
}

/// The items of a parsed `InventoryUpdate`'s `Items` list.
fn inventory_from_schema_items(list: Option<&mao_net::schema::Value>) -> Vec<inventory::Entry> {
    inventory_from_schema(list)
}

/// The playfields' names, for the texts that name one (the game loop sets it when it has read them).
static PLAYFIELD_NAMES: std::sync::OnceLock<std::collections::HashMap<u32, String>> = std::sync::OnceLock::new();

/// The playfields' names, once the game's files were read at login (for the search bar's places).
pub fn playfield_names() -> Option<&'static std::collections::HashMap<u32, String>> {
    PLAYFIELD_NAMES.get()
}

/// A number in Roman numerals, as Gamecode's FUN_10126bcd writes a controlled area's type (its table at 0x102c6f68:
/// M, CM, D, CD, C, XC, L, XL, X, IX, V, IV, I); a number over 3999 or under 1 as it is.
fn roman(mut n: u32) -> String {
    if !(1..=3999).contains(&n) {
        return n.to_string();
    }
    let mut out = String::new();
    for (value, letters) in [(1000, "M"), (900, "CM"), (500, "D"), (400, "CD"), (100, "C"), (90, "XC"), (50, "L"), (40, "XL"), (10, "X"), (9, "IX"), (5, "V"), (4, "IV"), (1, "I")] {
        while n >= value {
            out.push_str(letters);
            n -= value;
        }
    }
    out
}

/// The info view's page for an organization (Gamecode FUN_10126f5a on `OrgServer` type 2): text.mdb 508's `OrgInfo`
/// fed the name, the leader, the governing form, the description, the objective and the history; `OrgInfoRank` with
/// the character's rank when it has one; and for an organization that controls areas `OrgInfoLC` fed their count
/// and 5, and `LC_AreaInfo` for each fed its playfield's name, its own name, its type in Roman numerals and its
/// level. The texts are the game's where it is at hand, else this client's own words.
pub(crate) fn org_info_page(info: &n3::OrgInfo) -> String {
    use mao_formats::ldb::{Arg, format};
    let text = |name: &str, own: &str| crate::feedback::texts().and_then(|t| t.named(508, name)).unwrap_or(own).to_string();
    let mut page = format(
        &text("OrgInfo", "<font color=CCInfoHeadline>Organization</font>\r\n<font color=CCInfoHeader>Name: </font><font color=CCInfoText>%s</font>\r\n<font color=CCInfoHeader>Leader: </font><font color=CCInfoText>%s</font>\r\n<font color=CCInfoHeader>Governing form: </font><font color=CCInfoText>%s</font>\r\n<font color=CCInfoHeader>Description: </font><font color=CCInfoText>%s</font>\r\n<font color=CCInfoHeader>Objective: </font><font color=CCInfoText>%s</font>\r\n<font color=CCInfoHeader>History: </font><font color=CCInfoText>%s</font>\r\n"),
        &[Arg::Text(&info.name), Arg::Text(&info.leader), Arg::Text(&info.governing_form), Arg::Text(&info.description), Arg::Text(&info.objective), Arg::Text(&info.history)],
    );
    if !info.rank.is_empty() {
        page += &format(&text("OrgInfoRank", "<font color=CCInfoHeader>Your rank: </font><font color=CCInfoText>%s</font>\r\n"), &[Arg::Text(&info.rank)]);
    }
    if !info.areas.is_empty() {
        page += &format(&text("OrgInfoLC", "\r\n<font color=CCInfoHeader>Controlled areas: </font><font color=CCInfoText>%u of at most %u.</font>\r\n"), &[Arg::Int(info.areas.len() as i64), Arg::Int(5)]);
        for area in &info.areas {
            let playfield = PLAYFIELD_NAMES.get().and_then(|n| n.get(&area.playfield)).map_or("ERROR: Unnamed playfield", String::as_str);
            page += &format(
                &text("LC_AreaInfo", "<font color=CCInfoHeader>In: </font><font color=CCInfoText>\"%s\"</font>\r\n<font color=CCInfoHeader>Area: </font><font color=CCInfoText>%s</font>\r\n<font color=CCInfoHeader>Type: </font><font color=CCInfoText>%s</font>\r\n<font color=CCInfoHeader>Level: </font><font color=CCInfoText>%d</font>"),
                &[Arg::Text(playfield), Arg::Text(&area.name), Arg::Text(&roman(area.kind)), Arg::Int(area.level as i64)],
            );
        }
    }
    page.replace("\r\n", "<br>")
}

/// `DoorStatusUpdate` and the identity type of doors.
const DOOR_STATUS: u32 = 0x4c7d403b;
/// `Bank` (`BankMessage`): the bank's items.
const BANK_MESSAGE: u32 = 0x343c287f;
const DOOR_TYPE: u32 = 0xc748;
/// `DoorFullUpdate`: a door announced with its place.
const DOOR_FULL_UPDATE: u32 = 0x365a5071;
/// How long a door that was used stays open.
const DOOR_OPEN: Duration = Duration::from_secs(5);

/// How long a take into the inventory holds a free place when the server does not answer it (a refusal, or an answer
/// that comes another way): the answers seen come within a second.
const PLACE_HELD_FOR: Duration = Duration::from_secs(3);
/// A door's or the character's body sphere where no mesh gives one (height of its centre, radius): `VisualCATMesh_t`'s
/// radius without a mesh, and `n3VisualDynel_t::UpdateCollision`'s start for the centre.
const NO_MESH_SPHERE: (f32, f32) = (0.5, 1.0);
/// A door the server opened, until it says closed.
const SERVER_OPEN: Duration = Duration::from_secs(24 * 3600);

/// Whether an item of class `class` (stat 76) with the placement mask `placement` (stat 298) may go to the wear place
/// `to`, as Gamecode's FUN_100498ed and FUN_10080659 decide for `N3Msg_IsItemPossibleToWear`: the place's page (1 the
/// weapons' places 0-15, 2 the clothes' 16-31, 3 the implants' 32-47, 6 the social ones 48-63) takes its own class, the
/// implant page also class 5 (spirits) and the social page also classes 1 and 2; the place within the page (1 to 15)
/// must be a bit of the mask, which on the social page loses bits 13 and 15, and for a weapon there is made of its
/// bit 8 (to 15) and bit 6 (to 13).
fn fits_wear_place(class: u32, to: u32, placement: u32) -> bool {
    let page = match to / 16 {
        0 => 1,
        1 => 2,
        2 => 3,
        3 => 6,
        _ => return false,
    };
    if class != page && !(page == 3 && class == 5) && !(page == 6 && matches!(class, 1 | 2)) {
        return false;
    }
    let slot = to % 16;
    let mut mask = placement;
    if page == 6 {
        mask &= !0xa000;
        if class == 1 {
            mask = if placement & 0x100 != 0 { 0x8000 } else { 0 } | if placement & 0x40 != 0 { 0x2000 } else { 0 };
        }
    }
    slot != 0 && mask & (1 << slot) != 0
}

/// Why `N3Msg_DeleteItem` (Gamecode 0x1001c864) refuses to destroy the item at an inventory place, by the feedback's
/// name: a worn item (a place below the backpack's: the wear inventories 0x65-0x67 and 0x73, FUN_100474a9), or a bag
/// that still holds something. (An implant in the implant inventory asks for a surgery clinic, but a worn item is
/// refused first.)
fn delete_refusal(place: u32, full_bag: bool) -> Option<&'static str> {
    if place < inventory::BACKPACK_FIRST {
        Some("Feedback_ItemsMustBeUnequippedToBeDeleted")
    } else if full_bag {
        Some("Todeleteabagyoumustremoveallcontents")
    } else {
        None
    }
}

/// Whether a trade may start with a character (Gamecode FUN_1005a1e7, asked by `N3Msg_TradeStart` 0x10019148): the
/// distance between the two body spheres' centres, less both radii, no more than 5 m (DAT_101584fc). Spheres are
/// (height of the centre above the feet, radius). Its dungeon part (two rooms apart need the door between them open,
/// `n3Playfield_t::IsDoorOpenBetweenRooms`) is `interior::RoomState::rooms_reach`.
fn trade_in_reach(own: [f32; 3], own_sphere: (f32, f32), at: [f32; 3], sphere: (f32, f32)) -> bool {
    let (dx, dy, dz) = (at[0] - own[0], (at[1] + sphere.0) - (own[1] + own_sphere.0), at[2] - own[2]);
    (dx * dx + dy * dy + dz * dz).sqrt() - own_sphere.1 - sphere.1 <= 5.0
}

/// Whether a character's full update is told to the server (Gamecode FUN_1006610b): the character is in the own team,
/// or, in a raid, in one of the raid's teams (FUN_10065d65, FUN_10065dab); none without a team.
fn team_mate(team: &crate::team::Team, id: u32) -> bool {
    !team.members.is_empty() && (team.members.iter().any(|m| m.id == id) || (team.raid.is_some() && team.others.iter().any(|l| l.iter().any(|m| m.id == id))))
}

/// Whether the bank stays open (Gamecode FUN_1005a367, asked by FUN_1003f8fc): the distance from the character's body
/// sphere's centre to where it stood when the bank came, less the sphere's radius, no more than 5 m (DAT_101584fc).
/// The sphere is (height of the centre above the feet, radius).
fn bank_in_reach(own: [f32; 3], own_sphere: (f32, f32), anchor: [f32; 3]) -> bool {
    let (dx, dy, dz) = (anchor[0] - own[0], anchor[1] - (own[1] + own_sphere.0), anchor[2] - own[2]);
    (dx * dx + dy * dy + dz * dz).sqrt() - own_sphere.1 <= 5.0
}

/// A door's body sphere from its mesh (`hazards::body_sphere`, the mesh's packed word): height of the centre, radius.
fn door_sphere(mesh: u32) -> Option<(f32, f32)> {
    let object = ITEM_DB.get()?.get(mao_formats::resource::Id { kind: 0xf6951, instance: mesh }).ok()??;
    Some(crate::hazards::body_sphere(mao_formats::mesh::parse(&object).ok()?.colour, 1.0))
}

/// Whether the character's body touches a door (N3's `n3Dynel_t::CheckBodyCollision` 0x1000483b, for the client's own
/// character alone): within 10 m on x and on z, and the two spheres meet. Spheres are (height of the centre above the
/// feet, radius): a door's is about three metres round, so this is no touch of a leaf.
fn door_touched(own: [f32; 3], own_sphere: (f32, f32), at: [f32; 3], door: (f32, f32)) -> bool {
    let (dx, dz) = (at[0] - own[0], at[2] - own[2]);
    let dy = (at[1] + door.0) - (own[1] + own_sphere.0);
    let reach = own_sphere.1 + door.1;
    dx.abs() <= 10.0 && dz.abs() <= 10.0 && dx * dx + dy * dy + dz * dz <= reach * reach
}

/// A `DoorStatusUpdate`'s third flag (FUN_100a0330 reads it after the key; FUN_100a015a keeps it at the door's +0x1d5): the
/// door stays open when nobody touches it. Every captured message has 0.
fn door_stays(data: &[u8]) -> bool {
    door_open(data).is_some() && data.get(11).is_some_and(|&b| b != 0)
}

/// Whether a `DoorStatusUpdate` says the door is open: its `DoorStatusUpdateIIR_t` (read by FUN_100a0330) after a byte: the
/// version (2), the locked flag, the open flag, stat 195 (`int`), a flag byte and a list (`000003f1` empty); none when the
/// version is another.
fn door_open(data: &[u8]) -> Option<bool> {
    (data.get(1..5)? == [0, 0, 0, 2]).then(|| data.get(6).map(|&b| b != 0)).flatten()
}

/// The rest of a `DoorStatusUpdate`'s word ([`door_open`]): whether the door is locked, and its key. The message's
/// apply (FUN_100a015a) unlocks the door when the locked flag is 0 and locks it otherwise (which also shuts an open
/// one), then opens or closes it, then sets the door's stat 195 to the key.
fn door_lock(data: &[u8]) -> Option<(bool, u32)> {
    door_open(data)?;
    Some((*data.get(5)? != 0, u32::from_be_bytes(data.get(7..11)?.try_into().ok()?)))
}

/// Whether a character may pass a locked door: `Door_t`'s question at its touch (Gamecode FUN_1007fad8), which
/// opens the door for the one it lets through (FUN_1007fccc) and tells the server nothing. In its order: a door with
/// an exit (stat 189) lets everybody through; so does one that is not locked; one whose flags have 0x10 lets nobody;
/// one whose flags have 0x20 lets through who holds an item whose stat 195 is the door's (FUN_1004777e: any item of
/// the inventory, and of the bags in it); then the door's own access (FUN_100857ac: its requirements when its flags
/// have 1, and its list of identities and of access cards); then everybody inside an owned building
/// (`PlayfieldAnarchy_t::IsOwnedBuilding`, which does not look at the character).
///
/// The door's own access is not asked here: neither its requirements nor its list are kept, so a door only they
/// would open stays shut until the server opens it. An item's key is its template's stat (an item's own stats are
/// not kept either). The line the original says when the door's card cannot be given for a full inventory
/// (`Feedback_YouNeedFreeEntryInInventory`) hangs on that list too and is not said.
fn door_may_pass(door: crate::DoorStats, locked: bool, holds_key: &dyn Fn(u32) -> bool, owned_building: bool) -> bool {
    if door.exit != 0 || !locked {
        return true;
    }
    if door.flags & 0x10 != 0 {
        return false;
    }
    if door.flags & 0x20 != 0 && holds_key(door.key) {
        return true;
    }
    owned_building
}
const OBJECT_TYPE: u32 = 0xc76a;

/// The items of a parsed world-entry message's `InventorySlots` list.
fn inventory_from_schema(list: Option<&mao_net::schema::Value>) -> Vec<inventory::Entry> {
    let Some(mao_net::schema::Value::List(items)) = list else { return Vec::new() };
    let int = |item: &mao_net::schema::Value, name: &str| item.get(name).and_then(mao_net::schema::Value::as_int).unwrap_or(0);
    items
        .iter()
        .map(|i| {
            let identity = i.get("Identity");
            let part = |name: &str| identity.and_then(|v| v.get(name)).and_then(mao_net::schema::Value::as_int).unwrap_or(0) as u32;
            inventory::Entry {
                slot: int(i, "Placement") as u32,
                flags: int(i, "Flags") as u16,
                count: int(i, "Count") as u16,
                container: (part("Type"), part("Instance")),
                low_id: int(i, "ItemLowId") as u32,
                high_id: int(i, "ItemHighId") as u32,
                quality: int(i, "Quality") as u32,
                extra: int(i, "Unknown") as u32,
            }
        })
        .filter(|e| e.low_id != 0)
        .collect()
}

/// The perk ids of a parsed world-entry message's `Perks` list: perks and research ranks the character owns. The entry of a
/// research goal still in progress carries a time in its last field (`Unknown3`) and does not count yet.
fn perk_ids(list: Option<&mao_net::schema::Value>) -> Vec<u32> {
    let Some(mao_net::schema::Value::List(items)) = list else { return Vec::new() };
    items
        .iter()
        .filter(|i| i.get("Unknown3").and_then(mao_net::schema::Value::as_int).unwrap_or(0) == 0)
        .filter_map(|i| i.get("SkillId").and_then(mao_net::schema::Value::as_int))
        .map(|v| v as u32)
        .collect()
}

/// Every entry of a parsed world-entry message's `Perks` list with its last field: for a research rank, what is left of it
/// (0 once finished), the research window's personal research.
fn perk_entries(list: Option<&mao_net::schema::Value>) -> Vec<(u32, i64)> {
    let Some(mao_net::schema::Value::List(items)) = list else { return Vec::new() };
    items.iter().filter_map(|i| Some((i.get("SkillId")?.as_int()? as u32, i.get("Unknown3").and_then(mao_net::schema::Value::as_int).unwrap_or(0)))).collect()
}

/// The chat connection is opened once per run; the lines it receives wait here for the world loop, and what the chat window sends goes
/// out through the sender set when it opens.
static CHAT_STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static CHAT_LINES: std::sync::Mutex<Vec<crate::chatwindow::Line>> = std::sync::Mutex::new(Vec::new());
static CHAT_OUT: std::sync::OnceLock<std::sync::Mutex<std::sync::mpsc::Sender<crate::chatwindow::Out>>> = std::sync::OnceLock::new();

/// The friends list as the chat server tells it: a version that steps with each change, and id -> (name, online).
static BUDDIES: std::sync::Mutex<(u64, BTreeMap<u32, (String, bool, bool)>)> = std::sync::Mutex::new((0, BTreeMap::new()));

/// One a tell goes to or comes from who is not on the list becomes a temporary buddy, the friends window's "Recent
/// Messages" (GUI.dll FUN_100a6487: the node of kind 2 and the buddy add of kind 0).
fn recent_message(chat: &mut mao_net::chat::Chat, id: u32, name: &str) -> Result<(), mao_net::chat::Error> {
    let mut buddies = BUDDIES.lock().unwrap_or_else(|e| e.into_inner());
    if let std::collections::btree_map::Entry::Vacant(e) = buddies.1.entry(id) {
        chat.send(&mao_net::chat::buddy_add_packet(id, true))?;
        e.insert((name.to_string(), false, true));
        buddies.0 += 1;
    }
    Ok(())
}


/// Sends what the chat window typed (a tell or a line for the organization channel).
/// Vicinity speech to send on the game connection: (kind: 0 say, 1 whisper, 2 shout; text; voice record).
static SPEECH: std::sync::Mutex<Vec<(u8, String, Vec<u8>)>> = std::sync::Mutex::new(Vec::new());

/// Commands for the server (`/stuck` and the like), sent by the game loop.
static SERVER_COMMANDS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// A numbered line of the chat server's with its fill-ins fed in (`S2C_SYS_MESSAGE_LOCAL_FMT`, GUI.dll FUN_1016d6f4:
/// `LDBface::GetText(20000, number)` into an `LDBformat`, each fill-in fed in its order, a text's number among them
/// looked up in the same category first). `get` gives a text of that category. `None` when the game has no such text.
fn chat_system_text(get: &dyn Fn(i32) -> Option<String>, message: u32, fills: &[mao_net::chat::Fill]) -> Option<String> {
    use mao_net::chat::Fill;
    let text = get(message as i32)?;
    let texts: Vec<String> = fills
        .iter()
        .map(|f| match f {
            Fill::Text(t) => t.clone(),
            Fill::Message(n) => get(*n as i32).unwrap_or_default(),
            Fill::Number(_) => String::new(),
        })
        .collect();
    let fed: Vec<mao_formats::ldb::Arg> = fills
        .iter()
        .zip(&texts)
        .map(|(f, t)| match f {
            Fill::Number(n) => mao_formats::ldb::Arg::Int(i64::from(*n as i32)),
            _ => mao_formats::ldb::Arg::Text(t),
        })
        .collect();
    Some(mao_formats::ldb::format(&text, &fed))
}

/// A chat line with its packed texts unpacked (`~&`, a text.mdb text's category and number and its arguments, up to a
/// `~`): GUI.dll's `HandleGroupMessage` 0x1008692a, `HandleVicinityMessage` 0x10086c53 and `HandlePrivateMessage`
/// 0x10087e59 each pass the text through LDB.dll's `RemoteFormat::ParseString` before it is laid out. The line that tells
/// who looted what from which remains comes so.
fn unpacked(text: String) -> String {
    match crate::feedback::texts() {
        Some(texts) if text.contains("~&") => mao_formats::ldb::parse_string(texts, &text),
        _ => text,
    }
}

/// The universal effects a mesh carries: its connectors named `eff_universal_<id>` (DisplaySystem's
/// `GenericMeshObject_t`, `fxgmo.rs` `light_attractors`: each puts its number and its place on the environment's
/// attractor stack, which Gamecode's `_EffectHandler_t::RunFunction` 0x100d2423 takes off and makes with `CreateEffect2`).
/// The orbital strike is such a mesh: an unseen box whose connector names effect 71015.
fn universal_effects(db: &ResourceDatabase, index: &mao_formats::instances::Instances, mesh: &str) -> Vec<i32> {
    let Some(instance) = index.find(0xf6951, mesh).or_else(|| index.find(0xf6951, &mesh.to_lowercase())) else { return Vec::new() };
    let Some(object) = db.get(mao_formats::resource::Id { kind: 0xf6951, instance }).ok().flatten() else { return Vec::new() };
    let Ok(parsed) = mao_formats::mesh::parse(&object) else { return Vec::new() };
    let a = &parsed.archive;
    let mut out = Vec::new();
    for (i, o) in a.objects.iter().enumerate() {
        if a.class(i) != Some("RRefFrameConnector") {
            continue;
        }
        let name = o.field("1", "name").or_else(|| o.field("", "name")).and_then(|f| f.values.first()).map(|v| String::from_utf8_lossy(v).trim_end_matches('\0').to_string()).unwrap_or_default();
        // (`sscanf("%i")` of what follows the prefix)
        if let Some(id) = name.strip_prefix("eff_universal_").and_then(|rest| rest.trim().parse::<i32>().ok()) {
            out.push(id);
        }
    }
    out
}

/// `/fxscript` lines for the effect scripts' engine, which lives on the game loop's thread.
static FXS_COMMANDS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// A `/fxscript` line, run by the game loop before the scripts' next frame.
pub fn fxs_command(line: String) {
    FXS_COMMANDS.lock().unwrap_or_else(|e| e.into_inner()).push(line);
}

/// The claims asked of the server (`n3::claims`; true: the check for what is waiting), sent by the game loop.
static CLAIM_REQUESTS: std::sync::Mutex<Vec<bool>> = std::sync::Mutex::new(Vec::new());

/// `/assist` asked for: the name given, if any.
static ASSISTS: std::sync::Mutex<Vec<Option<String>>> = std::sync::Mutex::new(Vec::new());

/// `/assist [name]` (GUI.dll FUN_100b81b4): the network thread fights whomever the target, or the character named,
/// is fighting.
pub fn assist(name: Option<String>) {
    ASSISTS.lock().unwrap_or_else(|e| e.into_inner()).push(name);
}

pub fn request_claims(check: bool) {
    CLAIM_REQUESTS.lock().unwrap_or_else(|e| e.into_inner()).push(check);
}

/// The bank's window shut, how many times: the game loop tells the server each (`CharacterAction` 0x6a).
static BANK_CLOSES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// The bank's window was shut by the player: the window's close uses the bank again (GUI.dll FUN_100ca891 calls
/// `N3Msg_UseItem(0xdead)`), whose bank branch (Gamecode 0x10028883) sends `CharacterAction` 0x6a with no identity
/// and no parameters.
pub fn close_bank() {
    BANK_CLOSES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

/// Gamecode's text commands waiting to be sent (`n3::text_command`): the action and its number.
static TEXT_COMMANDS: std::sync::Mutex<Vec<(u8, u32)>> = std::sync::Mutex::new(Vec::new());

/// One of Gamecode's text commands (`/played`, `/born`, `/team loot`, `/bank info`), sent by the game loop.
pub fn text_command(action: u8, value: u32) {
    TEXT_COMMANDS.lock().unwrap_or_else(|e| e.into_inner()).push((action, value));
}

/// The organization's commands waiting to be sent (`n3::org_command`): the number, whether the target goes with it,
/// the text.
static ORG_COMMANDS: std::sync::Mutex<Vec<(u8, crate::orgboxes::At, String, bool)>> = std::sync::Mutex::new(Vec::new());

/// The `/pet` lines typed (`chat_commands::pet_line`), for the game loop (which knows the pets and the target).
static PET_LINES: std::sync::Mutex<Vec<crate::chat_commands::PetLine>> = std::sync::Mutex::new(Vec::new());

pub fn pet_line(line: crate::chat_commands::PetLine) {
    PET_LINES.lock().unwrap_or_else(|e| e.into_inner()).push(line);
}

/// How long a new tower's build effect is kept (the last of its timed parts, a highlight from 3 s for 4.5 s, ends at
/// 7.5 s).
const TOWER_BUILD_SECONDS: f32 = 8.0;
/// The tower sites' lightning (Gamecode FUN_10129d6f): the effect (DAT_102c7218), the attach point on both towers
/// (DAT_102c721c), how far apart the two may stand (DAT_102c7220), which seconds of the clock roll (DAT_102c7228: each
/// fifth) and what a roll from 1 to 100 has to stay under (DAT_102c7224).
const TOWER_BOLT_EFFECT: i32 = 70002;
const TOWER_BOLT_ATTACH: i32 = 2013;
const TOWER_BOLT_REACH: f32 = 50.0;
const TOWER_BOLT_EVERY: i32 = 5;
const TOWER_BOLT_UNDER: f64 = 10.0;
/// The rounds of rolls a second: the original makes one each frame it draws; this client's own figure, whatever the pace
/// of its loop.
const TOWER_BOLT_ROUNDS: f32 = 60.0;
/// A tower site's stand-in is hidden within this of one's own character (Gamecode DAT_10171910).
const STAND_IN_NEAR: f32 = 35.0;
/// No stand-in is drawn farther than this (this client's own bound).
const STAND_IN_REACH: f32 = 600.0;

/// The feedback text of the server's reason for refusing an attack (`CharacterAction` 0x76's second parameter;
/// Gamecode FUN_1005d61f at 0x1005de72, the table at 0x1005f62e). Three are the towers': the defence shield, the
/// tower's level and the gas.
pub fn attack_refusal(reason: u32) -> Option<&'static str> {
    Some(match reason {
        1 => "Feedback_CombatIsNotPossibleInThisDistrict",
        2 => "Feedback_AttackNotAllowedSinceYouAreOnSameSide",
        3 => "Feedback_YouCannotAttackThisPlayerTooFarAwayInLevel",
        4 => "Feedback_YouCannotAttackYourPet",
        5 => "Feedback_NotAllowedToAttackTeamMembers",
        6 => "Feedback_PvpNotAllowedInThisDistrict",
        7 => "Feedback_PvpNotAllowedSinceYouAreNeutral",
        8 => "Feedback_PvpNotAllowedSinceYourTeamIsNeutral",
        9 => "Feedback_CantAttackTargetIsInPvpGrace",
        10 => "Feedback_DefenseShieldEnabled",
        11 => "Feedback_YouCannotAttackThisTowerTooFarAwayInLevel",
        12 => "Feedback_CantAttackTargetYouAreInMixedTeam",
        13 => "Feedback_TowersCanOnlyBeAttackedWhenGaslevelBelow75",
        14 => "Feedback_CantAttackTargetYouAreInMixedTeamBattlestation",
        _ => return None,
    })
}

/// The `/tower` lines typed (their rest), for the game loop.
static TOWER_LINES: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

pub fn tower_line(rest: String) {
    TOWER_LINES.lock().unwrap_or_else(|e| e.into_inner()).push(rest);
}

/// What a `/tower` line does (GUI.dll FUN_100b375a, then Gamecode's text interpreter FUN_1003fe10 at 0x1004205e).
#[derive(Clone, Debug, PartialEq)]
pub enum TowerStep {
    /// `create`, and `terminate` with a tower selected: the server's own command (`FanaticIIR_t`), the line
    /// without its slash.
    Server(&'static str),
    /// A feedback text's name: no service tower, or not a tower command.
    Say(&'static str),
    /// The interpreter's `tower` word: `/pet`'s commands with the tower word set, for the service towers.
    Command(crate::chat_commands::PetLine),
}

/// `rest`: the line after `/tower `; `tower_selected`: `N3Msg_IsTower` of the target; `pets`: whether the
/// character has any pet (a service tower is one, of pet type 15).
pub fn tower_step(rest: &str, tower_selected: bool, pets: bool) -> TowerStep {
    // (`String::CompareNoCase` with the whole rest of the line)
    if rest.eq_ignore_ascii_case("create") {
        TowerStep::Server("tower create")
    } else if tower_selected && rest.eq_ignore_ascii_case("terminate") {
        TowerStep::Server("tower terminate")
    } else if !pets {
        TowerStep::Say("Feedback_YouHaveNoServiceTower")
    } else {
        crate::chat_commands::pet_line(rest).map_or(TowerStep::Say("Feedback_InvalidTowerCommand"), TowerStep::Command)
    }
}

/// The raid's commands asked for by `/raid` (`n3::raid_command`), sent by the game loop.
static RAID_COMMANDS: std::sync::Mutex<Vec<(u32, [(u32, u32); 3])>> = std::sync::Mutex::new(Vec::new());

pub fn raid_command(command: u32, ids: [(u32, u32); 3]) {
    RAID_COMMANDS.lock().unwrap_or_else(|e| e.into_inner()).push((command, ids));
}

pub fn org_command(command: u8, targeted: bool, text: String) {
    let at = if targeted { crate::orgboxes::At::Target } else { crate::orgboxes::At::Nobody };
    ORG_COMMANDS.lock().unwrap_or_else(|e| e.into_inner()).push((command, at, text, false));
}

/// The player's own character is dead: no input is taken until it is alive again. The original's death state turns
/// the input off as it begins (`CharDie_t`'s constructor, Gamecode FUN_1007b803 -> FUN_1003eb6f ->
/// `DisableUserInputMessage`, GUI.dll 0x100286e2: `InputConfig_t`'s flag, by which its frame drops every key, mouse
/// button, wheel step and typed character, 0x1001b253; and the pointer is switched off) and nothing gives it back but
/// the character being in play again after the server has moved it (`AliveMessage`) or a resurrection
/// (FUN_1003ec1f). There is no timer in it: in the original's capture of a death the client sends nothing for the
/// 7.8 seconds until its own `0x98`.
pub static INPUT_STOPPED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// A weapon's rounds after an attack has told how many are left (Gamecode FUN_1006ae3c for a plain attack,
/// FUN_10068869 for a special one): taken only while the stored number is above -1. A weapon that takes no
/// ammunition, -1, keeps that.
fn rounds_after(stored: i64, told: i64) -> i64 {
    if stored > -1 { told } else { stored }
}

/// The original's `LockEquipment` value (a character's preference, false in the game's `CharPrefs.xml`), which the
/// interface keeps up to date: while it is on nothing is put on or taken off (`equipment_locked`).
pub static LOCK_EQUIPMENT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether a move between the places `from` and `to` is stopped by the equipment's lock, the first thing Gamecode's
/// `N3Msg_IsItemPossibleToWear` (0x10026c57) and `N3Msg_IsItemPossibleToUnWear` (0x100268df) ask (FUN_100266c9): a
/// move onto a wear place or off one while `LockEquipment` is on. The original then says
/// `Feedback_EquipmentLocked` and sends nothing. Its other lock is the list of single places `EquipmentLocks`, which
/// a worn item's menu fills (`gear::equipment_locked`, here `place`): the place an item is to be worn on is asked,
/// and the place an item is taken off.
fn equipment_locked(locked: bool, place: &dyn Fn(u32) -> bool, from: u32, to: u32) -> bool {
    let wear = |p: u32| p < inventory::BACKPACK_FIRST;
    (locked && (wear(from) || wear(to))) || (wear(to) && place(to)) || (wear(from) && place(from))
}

/// A stat of an item's template (None when the template has none or the database is not set).
pub(crate) fn item_template_stat(template: u32, stat: u32) -> Option<u32> {
    let db = ITEM_DB.get()?;
    db.get(mao_formats::resource::Id { kind: mao_formats::item::TEMPLATE, instance: template }).ok().flatten().and_then(|d| mao_formats::item::Item::parse(&d)).and_then(|t| t.stat(stat))
}

/// `/rp` typed, how many times: the game loop turns the mark over for each (`n3::ROLE_PLAY`).
static ROLE_PLAYS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub fn role_play() {
    ROLE_PLAYS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

/// An organization box's answer (`orgboxes::Ask::answer`), sent by the game loop.
pub fn org_answer(command: u8, at: crate::orgboxes::At, flag: bool) {
    ORG_COMMANDS.lock().unwrap_or_else(|e| e.into_inner()).push((command, at, String::new(), flag));
}

/// A command for the server (`n3::server_command`), sent by the game loop.
pub fn server_command(text: String) {
    SERVER_COMMANDS.lock().unwrap_or_else(|e| e.into_inner()).push(text);
}

/// Vicinity speech (`/say`, `/shout`, `/whisper`, plain text, `/voice`), sent by the game loop.
pub fn speak(kind: u8, text: String, record: Vec<u8>) {
    SPEECH.lock().unwrap_or_else(|e| e.into_inner()).push((kind, text, record));
}

pub fn send_chat(out: crate::chatwindow::Out) {
    match CHAT_OUT.get() {
        Some(tx) => {
            let _ = tx.lock().unwrap_or_else(|e| e.into_inner()).send(out);
        }
        None => CHAT_LINES.lock().unwrap_or_else(|e| e.into_inner()).push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, "The chat server is not connected.")),
    }
}

/// The spell runner's view of the world (`spelllist::Scene`): the client's own character's stats and perks, the characters in
/// the playfield, whom they fight. Others' stats are not kept (their below / above criteria pass, as in the original).
impl crate::requirements::Context for World {
    fn stat(&self, holder: crate::requirements::Holder, stat: u32) -> Option<i64> {
        // (the value the windows show, not the stored one: `derived::judged_one`. Until 2026-11-18 the stored value
        // was judged, without what the worn items, the perks and the attributes add.)
        (holder == (crate::requirements::CHARACTER, self.own)).then(|| self.kept_stat(stat).unwrap_or_else(|| crate::derived::judged_one(&self.stats, &self.item_mods, stat)))
    }
    fn is_own(&self, holder: crate::requirements::Holder) -> bool {
        holder == (crate::requirements::CHARACTER, self.own)
    }
    fn has_perk(&self, character: crate::requirements::Holder, perk: u32) -> Option<bool> {
        self.is_own(character).then(|| self.perks.contains(&perk))
    }
    fn pick(&self, holder: crate::requirements::Holder, which: i32) -> Option<Option<crate::requirements::Holder>> {
        world_pick(self.own, self.selected_identity(), holder, which)
    }
    fn flying(&self, character: crate::requirements::Holder) -> Option<bool> {
        Some(if character.1 == self.own { self.own_flying } else { self.flying.contains(&character.1) })
    }
    fn flying_forbidden(&self, _: crate::requirements::Holder) -> Option<bool> {
        Some(self.no_flying)
    }
    fn land_control(&self, character: crate::requirements::Holder) -> Option<bool> {
        // (one's own district as the map's land-control view has it; where another character stands is not judged)
        self.is_own(character).then(|| self.lc_district.as_ref().is_some_and(|d| d.2 > 0))
    }
    fn shield_result(&self, character: crate::requirements::Holder) -> Option<u32> {
        self.is_own(character).then_some(match self.own_fight_mode {
            None => 0x28,
            Some(1) => 8,
            Some(_) => 0,
        })
    }
    fn server_time(&self) -> Option<u32> {
        Some(self.game_clock.server_time() as u32)
    }
    fn wears(&self, character: crate::requirements::Holder, template: u32, page: u32) -> Option<bool> {
        // (FUN_10046fb7: a wear place's page; the place's item key begins with its low template. Another character's
        // worn items are not kept.)
        let page_of = |slot: u32| match slot {
            0..=15 => 7,
            16..=31 => 3,
            32..=47 => 8,
            _ => 14,
        };
        self.is_own(character).then(|| self.worn.iter().any(|e| e.slot < inventory::BACKPACK_FIRST && page_of(e.slot) == page && e.low_id == template))
    }
    fn knows_nano(&self, character: crate::requirements::Holder, nano: u32) -> Option<bool> {
        // (the server lists only one's own character's programs: anyone else's list is empty, as in the original)
        Some(self.is_own(character) && self.program_ids.contains(&nano))
    }
    fn runs_nano(&self, character: crate::requirements::Holder, nano: u32) -> Option<bool> {
        Some(self.running_nanos(character.1).any(|n| n == nano))
    }
    fn runs_strain(&self, character: crate::requirements::Holder, strain: u32) -> Option<bool> {
        let strain = strain as i64;
        Some(self.running_nanos(character.1).any(|n| [75, 546, 547, 548, 549, 550].iter().any(|&k| nano_stat(n, k) == Some(strain))))
    }
    fn perk_locked(&self, character: crate::requirements::Holder, lock: u32) -> Option<bool> {
        // (the locks `PerkUnavailable` starts until `PerkAvailable` ends them, by the lock's number; the server tells only
        // one's own character's)
        Some(self.is_own(character) && self.perk_locks.contains_key(&lock))
    }
    fn free_places(&self, character: crate::requirements::Holder) -> Option<i64> {
        // (another character's inventory is not kept)
        self.is_own(character).then(|| crate::gear::PACK_SLOTS as i64 - self.worn.iter().filter(|e| e.slot >= inventory::BACKPACK_FIRST).count() as i64)
    }
}

impl World {
    /// Reads the models of the announced objects the mouse has not met before (`prop_pick_meshes`).
    fn read_prop_pick_meshes(&mut self, db: &ResourceDatabase) {
        let new: Vec<u32> = self.props.range(..0xfe00_0000).map(|(_, p)| p.0).filter(|m| !self.prop_pick_meshes.contains_key(m)).collect();
        for mesh in new {
            self.prop_pick_meshes.insert(mesh, crate::pick_mesh(db, mesh));
        }
    }

    /// The shape the mouse meets of something the server announced: the model it is drawn with, where it stands and turned as
    /// it is drawn (`n3VisualDynel_t::FineCollisionCheck` casts the line against the dynel's own mesh). None for what has no
    /// model here (or whose model is not read yet). The Shadowlands missions' lifts are two such things at one place: the
    /// "Platform 1" pad on the floor (0 to 0.34 m up) and the "Button (up)" or "(down)" floating 1.5 to 2.7 m above it.
    /// As upright posts of one size, both from the floor, the pad was always met first, and the button could hardly be
    /// clicked (2026-12-05).
    fn prop_pick_shape(&self, id: u32) -> Option<crate::picking::Shape> {
        let &(mesh, position, rotation) = self.props.get(&id).filter(|_| id < 0xfe00_0000)?;
        let mesh = self.prop_pick_meshes.get(&mesh)?.clone()?;
        Some(crate::picking::Shape::Mesh { mesh, to_mesh: crate::pick_to_mesh(position, rotation) })
    }

    /// The nano programs running on a character: one's own (`nanos`) or another's as the client has heard of them
    /// (`others_nanos`).
    fn running_nanos(&self, character: u32) -> Box<dyn Iterator<Item = u32> + '_> {
        if character == self.own {
            Box::new(self.nanos.iter().copied())
        } else {
            Box::new(self.others_nanos.get(&character).into_iter().flat_map(|m| m.keys().copied()))
        }
    }
}

/// A door's sounds, opening and closing, from its template's sound set (the item's +0x88 map, chunk 0x14): Gamecode
/// FUN_10080319 opens with the set's class 0x83, else 0x64; FUN_100803b4 closes with 0x84, else 0x66 (FUN_10045976
/// picks one of a class's values; every door template has one). 0 where the set has neither: a quarter of the door
/// templates are silent.
fn door_sound_pair(db: &ResourceDatabase, template: u32) -> (u32, u32) {
    let Some(data) = db.get(mao_formats::resource::Id { kind: mao_formats::item::TEMPLATE, instance: template }).ok().flatten() else { return (0, 0) };
    let sets = mao_formats::item::class_sets(&data, 0x14);
    let of = |class: u32| sets.iter().find(|s| s.0 == class).and_then(|s| s.1.first().copied()).filter(|&id| id != 0);
    (of(0x83).or_else(|| of(0x64)).unwrap_or(0), of(0x84).or_else(|| of(0x66)).unwrap_or(0))
}

/// The sounds of a playfield's own doors (its dynel table's), by the door's number.
pub(crate) fn table_door_sounds(db: &ResourceDatabase, playfield: u32) -> BTreeMap<u8, (u32, u32)> {
    let Some(object) = db.get(mao_formats::resource::Id { kind: mao_formats::dynels::KIND, instance: playfield }).ok().flatten() else { return Default::default() };
    let mut pairs: std::collections::HashMap<u32, (u32, u32)> = std::collections::HashMap::new();
    mao_formats::dynels::parse(&object).into_iter().filter(|d| d.kind == 0xc748).map(|d| ((d.instance >> 16) as u8, *pairs.entry(d.template).or_insert_with(|| door_sound_pair(db, d.template)))).collect()
}

/// Whether a playfield's record says flying is not allowed there (`playfield::flag_words`).
fn playfield_forbids_flying(db: &ResourceDatabase, playfield: u32) -> bool {
    let record = db.get(mao_formats::resource::Id { kind: mao_formats::playfield::KIND, instance: playfield }).ok().flatten();
    record.as_deref().and_then(mao_formats::playfield::flag_words).is_some_and(|w| w[2] & 0x80000 != 0)
}

/// FUN_10001fba, the requirements' holder picker, as far as the world knows it: `which` 1 ("On Self", and 0x25 with 1)
/// is the holder itself; 2 the holder's user (`Beholder_t` +0x3c) is not kept here: unknown. On a character, 3 is its
/// target, the +0x1d0 object's +0x5c identity (FUN_10058d5d), which only `N3Msg_SelectedTarget` (0x10017790, through
/// FUN_1003fd9f) sets, for the client's own character: its selected target, nothing for anyone else. (The branch for
/// the character's +0x21c flag, +0x44 instead, is dead: Gamecode only ever clears that byte, 0x10058969 and the
/// constructor 0x1005d25e.) 4 its secondary item (the identity in its stats 0x52 and 0x53, which Gamecode sets on an
/// item used on another, FUN_100807e7) is not kept: unknown. An item (a holder not a character) has only 1 and 2.
/// Anything else, or outside 1 to 22, finds nothing. The picked one must be in the holder's playfield and not gone
/// (0x100020c3): the selection is dropped when it leaves the world, so it always is.
fn world_pick(own: u32, selected: Option<crate::requirements::Holder>, holder: crate::requirements::Holder, which: i32) -> Option<Option<crate::requirements::Holder>> {
    let character = holder.0 == crate::requirements::CHARACTER;
    match which {
        1 => Some(Some(holder)),
        2 => None,
        3 if character => Some(if holder.1 == own { selected } else { None }),
        4 if character => None,
        _ => Some(None),
    }
}

impl World {
    /// The selected target as an identity (the type it was first heard of with; a character's when not known).
    fn selected_identity(&self) -> Option<crate::requirements::Holder> {
        self.selected.filter(|&t| t != 0).map(|t| (self.types.get(&t).copied().unwrap_or(crate::requirements::CHARACTER), t))
    }
}

/// The world judged with another modifier map: the character as it will be with a worn item taken off
/// (`derived::modifiers_without`).
struct Stripped<'a> {
    world: &'a World,
    modifiers: std::collections::BTreeMap<u32, i64>,
}

impl crate::requirements::Context for Stripped<'_> {
    fn stat(&self, holder: crate::requirements::Holder, stat: u32) -> Option<i64> {
        (holder == (crate::requirements::CHARACTER, self.world.own)).then(|| self.world.kept_stat(stat).unwrap_or_else(|| crate::derived::judged_one(&self.world.stats, &self.modifiers, stat)))
    }
    fn is_own(&self, holder: crate::requirements::Holder) -> bool {
        self.world.is_own(holder)
    }
    fn has_perk(&self, character: crate::requirements::Holder, perk: u32) -> Option<bool> {
        self.world.has_perk(character, perk)
    }
    fn pick(&self, holder: crate::requirements::Holder, which: i32) -> Option<Option<crate::requirements::Holder>> {
        world_pick(self.world.own, self.world.selected_identity(), holder, which)
    }
    fn flying(&self, character: crate::requirements::Holder) -> Option<bool> {
        self.world.flying(character)
    }
    fn flying_forbidden(&self, character: crate::requirements::Holder) -> Option<bool> {
        self.world.flying_forbidden(character)
    }
    fn land_control(&self, character: crate::requirements::Holder) -> Option<bool> {
        self.world.land_control(character)
    }
    fn shield_result(&self, character: crate::requirements::Holder) -> Option<u32> {
        self.world.shield_result(character)
    }
    fn server_time(&self) -> Option<u32> {
        self.world.server_time()
    }
    fn wears(&self, character: crate::requirements::Holder, template: u32, page: u32) -> Option<bool> {
        self.world.wears(character, template, page)
    }
    fn knows_nano(&self, character: crate::requirements::Holder, nano: u32) -> Option<bool> {
        self.world.knows_nano(character, nano)
    }
    fn runs_nano(&self, character: crate::requirements::Holder, nano: u32) -> Option<bool> {
        self.world.runs_nano(character, nano)
    }
    fn runs_strain(&self, character: crate::requirements::Holder, strain: u32) -> Option<bool> {
        self.world.runs_strain(character, strain)
    }
    fn perk_locked(&self, character: crate::requirements::Holder, lock: u32) -> Option<bool> {
        self.world.perk_locked(character, lock)
    }
    fn free_places(&self, character: crate::requirements::Holder) -> Option<i64> {
        self.world.free_places(character)
    }
}

/// A line a refused move of an item says: a feedback text by its name, or what the criteria evaluator tells of a
/// comparison that failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Say {
    Named(&'static str),
    Told(crate::requirements::Told),
}

impl Say {
    fn line(&self) -> crate::chatwindow::Line {
        let text = match self {
            Say::Named(name) => crate::feedback::plain(name),
            Say::Told(told) => crate::feedback::requirement(told),
        };
        crate::chatwindow::Line::new(crate::chatwindow::Kind::System, text)
    }
}

impl crate::spelllist::Scene for World {
    fn exists(&self, id: crate::requirements::Holder) -> bool {
        id.1 != 0 && (id.1 == self.own || self.entities.contains_key(&id.1))
    }
    fn is_npc(&self, id: crate::requirements::Holder) -> Option<bool> {
        if id.1 == self.own {
            return Some(false);
        }
        self.names.get(&id.1).map(|n| !n.1)
    }
    fn fight_target(&self, id: crate::requirements::Holder) -> Option<crate::requirements::Holder> {
        self.fighting.get(&id.1).filter(|&&t| t != 0).map(|&t| (crate::requirements::CHARACTER, t))
    }
    fn use_target(&self, _: crate::requirements::Holder) -> Option<crate::requirements::Holder> {
        // (the +0x1e4 object's target: not kept here)
        None
    }
}

impl World {
    /// Whether a click on `who`'s target's target, `of`, selects it: Gamecode's `N3Msg_CanClickTargetTarget` (0x100164b9,
    /// called by `TargetTargetButton_c`'s press, GUI.dll 0x10073b8e, with the bar's character first). Each is "a player's
    /// side" when it is not an NPC (byte +0x21c, the NPC byte) or it is a pet (stat 196 `PetMaster`); when both are, it
    /// is never clickable (one player cannot pick another's target that way); else it is, unless `who` is a tower (stat
    /// 388 not 0). Here an NPC is a name not marked a player's (`names`), a pet one of one's own (`pets`): the client
    /// keeps no other character's stat 196 (another player's pet counts as an NPC). Until 2026-12-13 every character
    /// with a full update counted as a player's, which left nothing clickable but what had none.
    pub(crate) fn can_click_target_target(&self, who: u32, of: u32) -> bool {
        !(self.players_side(who) && self.players_side(of)) && !self.is_tower(who)
    }

    /// "A player's side" as `N3Msg_CanClickTargetTarget` and `N3Msg_AssistFight` ask it: not an NPC (byte +0x21c), or
    /// a pet (stat 196); here one's own character, a name marked a player's, or a pet of one's own.
    fn players_side(&self, id: u32) -> bool {
        id == self.own || self.names.get(&id).is_some_and(|n| n.1) || self.pets.values().any(|p| p.1 == id)
    }

    /// Whether a character is a tower (`N3Msg_IsTower`, Gamecode 0x10016cef: its `TowerType`, stat 388, above 0, which
    /// the full update sets, FUN_1007835c).
    pub(crate) fn is_tower(&self, id: u32) -> bool {
        self.infos.get(&id).and_then(|i| i.tower_type).unwrap_or(0) > 0
    }

    /// The tower sites drawn as their stand-in (`LandControlClient_t`'s update each frame, Gamecode FUN_10129d6f): a
    /// site whose tower is no character here (FUN_1012b79c makes and shows its mesh; with the tower here FUN_1012b74b
    /// hides it), and not within 35 m of one's own character (DAT_10171910, all three directions). Each is (a number
    /// for its pose, the animation record, the place, the scale). This client's own bound: none past [`STAND_IN_REACH`],
    /// where the original leaves it to the view's far plane.
    fn tower_stand_ins(&self) -> Vec<(u32, u32, [f32; 3], f32)> {
        let Some(own) = self.position_of(self.own) else { return Vec::new() };
        let away = |p: [f32; 3]| ((p[0] - own[0]).powi(2) + (p[1] - own[1]).powi(2) + (p[2] - own[2]).powi(2)).sqrt();
        let Some(towers) = self.towers.get(&self.tower_playfield).filter(|_| self.tower_playfield == self.playfield) else { return Vec::new() };
        towers
            .iter()
            .filter(|t| t.record != 0 && !self.entities.contains_key(&t.tower.1))
            .filter(|t| (STAND_IN_NEAR..=STAND_IN_REACH).contains(&away(t.position)))
            .map(|t| (t.tower.1 | 0x8000_0000, t.record, t.position, t.scale))
            .collect()
    }

    /// The lightning between towers (`LandControlClient_t`'s update each frame, Gamecode FUN_10129d6f): its clock runs
    /// on, and all through each fifth second of it (`ftol(clock) % 5 == 0`) every site whose tower is a character here
    /// rolls, and under the bound rolls again for each other such site; with that roll under the bound too and the two
    /// towers less than 50 m apart, effect 70002 is made from the one's attach point 2013 to the other's
    /// (`NewHitLocation`, then `CreateEffect2` in the tracers' category). A roll is `rand() / 32767 × 99 + 1 < 10`. The
    /// original makes a round of rolls each frame of that second, this client [`TOWER_BOLT_ROUNDS`] a second; the pairs
    /// go to `tower_bolts_made`.
    fn tower_lightning(&mut self, dt: f32) {
        self.tower_clock += dt;
        self.tower_roll_due += dt;
        let step = 1.0 / TOWER_BOLT_ROUNDS;
        if self.tower_roll_due < step {
            return;
        }
        // (one round however long the pass took)
        self.tower_roll_due = (self.tower_roll_due - step).min(step);
        if self.tower_clock as i32 % TOWER_BOLT_EVERY != 0 {
            return;
        }
        let Some(towers) = self.towers.get(&self.tower_playfield).filter(|_| self.tower_playfield == self.playfield) else { return };
        let here: Vec<(u32, [f32; 3])> = towers.iter().filter_map(|t| Some((t.tower.1, self.entities.get(&t.tower.1)?.0))).collect();
        let rand = &mut self.tower_rand;
        let mut roll = || f64::from(rand.next()) / 32767.0 * 99.0 + 1.0 < TOWER_BOLT_UNDER;
        for &(a, at) in &here {
            if !roll() {
                continue;
            }
            for &(b, other) in &here {
                if b == a || !roll() {
                    continue;
                }
                let d = [0, 1, 2].map(|k| other[k] - at[k]);
                if (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() < TOWER_BOLT_REACH {
                    self.tower_bolts_made.push((a, b));
                }
            }
        }
    }

    /// Whether `/assist` on `who`, who fights `opponent`, does nothing and says nothing (`N3Msg_AssistFight`,
    /// Gamecode 0x100274f0, once the opponent is a character here): both on a player's side, or `who` a tower.
    fn assist_is_nothing(&self, who: u32, opponent: u32) -> bool {
        (opponent == self.own || self.infos.contains_key(&opponent)) && (self.players_side(who) && self.players_side(opponent) || self.is_tower(who))
    }

    /// An item for a friend (its `Can`, stat 30, has 0x200000 and not 0x800000, oneself only) used with a tower
    /// selected is not used: `Feedback_MolecularStructurePreventsUse` (Gamecode FUN_10081767, the branch at
    /// "NeedTargetForItem": the target's stat 388 at 1 or more). The rest of that branch is not here (`use_refusal`).
    fn use_on_tower(&self, entry: &inventory::Entry, db: &ResourceDatabase, target: Option<u32>) -> bool {
        let can = db.get(mao_formats::resource::Id { kind: mao_formats::item::TEMPLATE, instance: entry.low_id }).ok().flatten().as_deref().and_then(mao_formats::item::Item::parse).and_then(|i| i.stat(30)).unwrap_or(0);
        can & 0x80_0000 == 0 && can & 0x20_0000 != 0 && target.is_some_and(|t| self.is_tower(t))
    }

    /// Why an item cannot go to a wear place, as Gamecode's `N3Msg_IsItemPossibleToWear` (0x10026c57) decides before
    /// anything is sent or moved: `None` when it can; `Some` with nothing to say when it cannot and nothing is said
    /// (not a weapon, armour, implant or spirit by its class, stat 76; a place its placement mask, stat 298, does
    /// not have, FUN_10080659); `Some` with the lines when its requirements are not met.
    ///
    /// An item in an inventory (identity types 0x65 to 0xf9) is judged by FUN_100498ed, on the inventory's own item
    /// object (`DummyItemBase_t`, vtable 0x10163a64), by its class:
    /// * class 1, the weapons' page (weapons, the belt, its units, the utilities, the HUDs): the **wield** check,
    ///   vtable +0x64, FUN_10081ed7: the requirements of action 8; an item without that action or with none in it
    ///   passes. What fails is told by the criteria evaluator alone ("Your Computer Literacy is required to be at
    ///   least 76!"). The wear action, 6, is not asked of these.
    /// * the others: the wear check, vtable +0x5c, FUN_10081d5f: the requirements of action 6, told by the evaluator
    ///   and then `Feedback_UnableToWear`.
    /// (**Corrected 2026-11-18.** The note of 2026-11-16 read the other branch, for an item that lies in the world,
    /// where `WeaponItem_t`'s FUN_10087a42 asks action 6, and concluded that wield requirements are left to the
    /// server. They are not: the user's mission belt, refused by the server after the old belt had come off. So the
    /// Ganimedes jetpack is refused here too, as the original refuses it.)
    ///
    /// The requirements are judged on the values the windows show (`derived::judged_one`). `off` is what the move
    /// will first take off the place (a swap by use): the character is then judged as it will be without that
    /// item's effects, **this client's own addition** at the user's wish ("we should be checking requirements before
    /// starting equipment swaps that could cause problems later"): the original judges the character as it stands,
    /// takes the old item off, and the server may then refuse the new one for want of what the old one gave. The
    /// equipment's lock is asked before this (`equipment_locked`).
    /// Not here from FUN_10081ed7 and FUN_10081d5f: the refusal while fighting (`Feedback_CantDoThisWhileFighting`,
    /// only with the page 6, which `N3Msg_UseItem` does not pass) and the wear bit of the "can" flags that the wear
    /// check wants first (a move the server will not have comes back as it was).
    /// Not here, read on 2026-11-16 and left to the server, since each needs something of the character the client
    /// does not keep and a wrong no would stop the player: an implant needs bit 0x10 of the character's stat 224
    /// (FUN_10044dd8, else `Feedback_AccessingImplants`; the bit is raised by a spell the client does not run); social armour against other armour (FUN_10081d5f's
    /// `Feedback_SocialArmorAndOtherArmor`, by a flag of the character's at +0x138, and FUN_10080aff's
    /// `Feedback_SocialArmorNoOtherArmor`, by the item's flag 0x100 and the worn pieces' stat 702); an item that is
    /// not one's own (`Feedback_ItemNotOwnedByYou`).
    fn wear_refusal(&self, entry: &inventory::Entry, to: u32, db: &ResourceDatabase, off: Option<&inventory::Entry>) -> Option<Vec<Say>> {
        // (nothing is put on while the overflow's first place holds something: Gamecode FUN_1004bd28, 0x1004cab6)
        if self.overflow.iter().any(|e| e.slot == 0) {
            return Some(vec![Say::Named("Feedback_WearingDisabledWhenItemsInOverflow")]);
        }
        let stat = |k: u32| template_stat(entry.low_id, k).unwrap_or(0) as u32;
        // (not by the `Can` flags' wear bit, 4: a garden key has only 1, carry, and is worn all the same; a move the server
        // will not have comes back as it was)
        if !fits_wear_place(stat(76), to, stat(298)) {
            return Some(Vec::new());
        }
        let slot = to % 16;
        let wield = stat(76) == 1;
        let actions = crate::derived::actions(db, entry);
        let own = (crate::requirements::CHARACTER, self.own);
        let level = self.stats.get(&0x36).copied().unwrap_or(1);
        let without = off.map(|off| crate::derived::modifiers_without_by(db, &self.item_mods, off, level, self, own));
        // (an item put on the social page, places 48 to 63, is judged by its body's and side's criteria only: FUN_100498ed
        // passes the page down to the evaluator, `requirements::evaluate_told_on`)
        let social = (0x30..0x40).contains(&to);
        if let Some(action) = actions.iter().find(|a| a.kind == if wield { 8 } else { 6 }) {
            let (met, told) = match &without {
                Some(modifiers) => crate::requirements::evaluate_told_on(&action.criteria, own, &Stripped { world: self, modifiers: modifiers.clone() }, social),
                None => crate::requirements::evaluate_told_on(&action.criteria, own, self, social),
            };
            if met == Ok(false) {
                let mut says: Vec<Say> = told.into_iter().map(Say::Told).collect();
                if !wield {
                    says.push(Say::Named("Feedback_UnableToWear"));
                }
                return Some(says);
            }
        }
        // (the last thing FUN_100498ed asks, FUN_10047ece: an item of the weapons' page on one of the deck's six
        // places, 9 to 14, needs that many deck places, stat 45 as the windows show it (FUN_10046f26: the place less 9
        // has to be below it). The server stores none; the belt's effect gives them.)
        if wield && to < 0x30 && (9..=14).contains(&slot) {
            let places = crate::derived::judged_one(&self.stats, without.as_ref().unwrap_or(&self.item_mods), 45);
            if i64::from(slot - 9) >= places {
                return Some(vec![Say::Named("Feedback_ThisItemRequiresComputerDeck")]);
            }
        }
        // (the move's own check, FUN_1004bd28 at 0x1004cc08: nothing goes onto the belt's place, 7, while one of
        // the deck's places holds something)
        if wield && to == 7 && self.deck_holds_something() {
            return Some(vec![Say::Named("Feedback_DeckMustBeEmptyBeforeUnequipped")]);
        }
        None
    }

    /// Why a use of one's own item is not sent, if it is not: the item's own check before a use (Gamecode FUN_10081767,
    /// which `DummyItemBase_t`'s use asks before the use command goes out). An item that can be used (`Can` & 8) has
    /// its use action's requirements, action 3, judged of the character (FUN_100816f6(3, ...)); short of them the
    /// character's own client says `Feedback_UnableToPerformThisAction` and, below level 2 (stat 0x36),
    /// `Feedback_IncreaseTheNecessarySkills`, and nothing is used. The user's Shiny Sword of 2026-11-24 (297289: a
    /// mission is given by its use, once: MissionBits15, stat 686, must lack 0x1000) was sent and refused by the
    /// server seventeen times without a word.
    ///
    /// The check asks the evaluator to tell (the 1 of FUN_100816f6(3, character, 0, 1, 0) is its feedback flag), so
    /// what failed is said first: "Your First Aid is required to be at least 11!", `Feedback_TargetMustBeSitting`
    /// for a recharger used standing, `Feedback_NeedToSelectATarget` for one that asks something of the target with
    /// nothing selected. Until 2026-12-20 only the two lines after them were said, which name no reason.
    ///
    /// Not here from FUN_10081767: whom the item goes on by its `Can` flags (0x800000 oneself, else
    /// `Feedback_ItemMustBeAppliedOnSelf`; 0x200000 a friend, 0x400000 a foe, the sign bit the one fought, each with
    /// its own lines), `Feedback_YouCantFightAtTheMoment`, `Feedback_NotInVehicle`, `Feedback_AlreadyUsingItem` while
    /// the item timer runs, `Feedback_NoMoreCharges` (stat 0x1a at 0), `Feedback_YouCantDoThisWhileFalling` and
    /// `Feedback_TargetIsOutsideRange` (stat 0x11f).
    fn use_refusal(&self, entry: &inventory::Entry, db: &ResourceDatabase) -> Option<Vec<Say>> {
        let actions = crate::derived::actions(db, entry);
        let action = actions.iter().find(|a| a.kind == 3)?;
        // (the item is the one in use while its check runs: the land control operators, 0x50 and 0x53, ask for it)
        let (met, told) = crate::requirements::evaluate_told(&action.criteria, (crate::requirements::CHARACTER, self.own), &crate::requirements::InUse(self));
        if met != Ok(false) {
            return None;
        }
        let mut says: Vec<Say> = told.into_iter().map(Say::Told).collect();
        says.push(Say::Named("Feedback_UnableToPerformThisAction"));
        if self.stats.get(&0x36).copied().unwrap_or(1) < 2 {
            says.push(Say::Named("Feedback_IncreaseTheNecessarySkills"));
        }
        Some(says)
    }

    /// The stats an item's use requirements ask that the server has told nothing of: [`World::use_refusal`] judges
    /// those as 0, where the original knows them.
    fn use_untold(&self, entry: &inventory::Entry, db: &ResourceDatabase) -> Vec<u32> {
        let actions = crate::derived::actions(db, entry);
        let mut untold: Vec<u32> = actions.iter().filter(|a| a.kind == 3).flat_map(|a| a.criteria.iter().map(|c| c.0)).filter(|&s| s != 0 && !self.stats.contains_key(&s)).collect();
        untold.sort_unstable();
        untold.dedup();
        untold
    }

    /// Why the item at `from` is not moved to `to` by the client itself, if it is not: the equipment is locked, it may
    /// not come off, or it may not be worn there (the window's move, `N3Msg_IsItemPossibleToWear` before
    /// `N3Msg_MoveItemToInventory`, GUI.dll FUN_100e220f).
    fn move_refusal(&self, from: u32, to: u32, db: &ResourceDatabase) -> Option<Vec<Say>> {
        if equipment_locked(LOCK_EQUIPMENT.load(std::sync::atomic::Ordering::Relaxed), &crate::gear::equipment_locked, from, to) {
            Some(vec![Say::Named("Feedback_EquipmentLocked")])
        } else {
            self.unwear_refusal(from, to).or_else(|| self.worn.iter().find(|e| e.slot == from).filter(|_| to < inventory::BACKPACK_FIRST).and_then(|e| self.wear_refusal(e, to, db, None)))
        }
    }

    /// The wear places the item at `from` would be refused at ([`World::move_refusal`]), for the wear window to ask while
    /// the item is in hand (`crate::gear::wear_refused`).
    fn refused_wear_places(&self, from: u32, db: &ResourceDatabase) -> Vec<u32> {
        (0..inventory::BACKPACK_FIRST).filter(|&to| to != from && self.move_refusal(from, to, db).is_some()).collect()
    }

    /// Something is worn on one of the deck's places, 9 to 14 of the weapons' page (the belt's units).
    fn deck_holds_something(&self) -> bool {
        self.worn.iter().any(|w| (9..=14).contains(&w.slot))
    }

    /// Why what is worn at `from` cannot come off: the belt, place 7, while the deck holds something (FUN_1004bd28 at
    /// 0x1004c354, for any move of it: `Feedback_DeckMustBeEmptyBeforeUnequipped`).
    fn unwear_refusal(&self, from: u32, to: u32) -> Option<Vec<Say>> {
        (from == 7 && to != 7 && self.deck_holds_something()).then(|| vec![Say::Named("Feedback_DeckMustBeEmptyBeforeUnequipped")])
    }

    /// The numbers of the special actions the character has (`None` until the server has listed its special attacks):
    /// the server's list, then what each weapon in a hand gives (Gamecode FUN_1009e84b, `WeaponItem_t`'s part of being
    /// put on: its attacks by its "can" flags, stat 30, and Reload when its ammunition stat, 26, is not -1). The weapons
    /// are the items in the two hands, places 6 and 8: taking one off (FUN_1009d39a) keeps what the weapon in the other
    /// hand still gives. The ammunition stat is the one the server tells of the weapon in the hand (`weapon_energy`),
    /// else the template's, where few weapons have one (some melee weapons and shields say -1); a weapon with neither
    /// gives Reload, as a stat that is not there is not -1 in the original either.
    fn special_numbers(&mut self) -> Option<Vec<u32>> {
        let mut list = self.specials.clone()?;
        let worn: Vec<(u32, u32, Option<i64>)> = self.worn.iter().filter(|e| e.slot == 6 || e.slot == 8).map(|e| (e.slot, e.low_id, self.weapon_energy.get(&(self.own, e.slot as u8)).copied())).collect();
        if worn != self.weapon_specials.0 {
            let mut numbers = Vec::new();
            let mut reload = false;
            for &(slot, template, energy) in &worn {
                let stat = |k| template_stat(template, k).map(|v| v as u32);
                let energy = energy.or(stat(26).map(|v| v as i32 as i64));
                for number in crate::actions::weapon_numbers(stat(30).unwrap_or(0)) {
                    if !numbers.contains(&number) {
                        numbers.push(number);
                    }
                }
                reload |= energy != Some(-1);
                if std::env::var_os("MAO_COMBAT_LOG").is_some() {
                    eprintln!("combat: weapon {template:x} in hand {slot}: can {:x?}, ammunition {energy:?}", stat(30));
                }
            }
            if reload {
                numbers.push(crate::actions::RELOAD);
            }
            self.weapon_specials = (worn, numbers);
        }
        for &number in &self.weapon_specials.1 {
            if !list.contains(&number) {
                list.push(number);
            }
            // (backstab beside a weapon's sneak attack, for a character the server has allowed it: FUN_1009e84b when the
            // weapon is put on, FUN_1009c5c8 when the server's word comes with the weapon already held)
            if number == crate::actions::SNEAK_ATTACK && self.backstab && !list.contains(&crate::actions::BACKSTAB) {
                list.push(crate::actions::BACKSTAB);
            }
        }
        Some(list)
    }

    /// A weapon's or special attack's hit told: the victim's health held goes down by the damage, as the original's hit
    /// handlers set its stat 27 (FUN_1009b6b7's FUN_1006288f, FUN_1006af0e), so that the `Stat` the server sends after
    /// it with the new health finds no change to tell a second time.
    fn hit_taken(&mut self, victim: u32, amount: i64) {
        if let Some(hp) = self.last_hp.get_mut(&victim) {
            *hp -= amount;
            if let Some(entry) = self.health.get_mut(&victim) {
                entry.0 = *hp;
            }
        }
        if victim == self.own {
            if let Some(hp) = self.stats.get_mut(&27) {
                *hp -= amount;
            }
        }
    }

    /// The nanos known to run on a character, for its NCU window: the nano, the time it had left (milliseconds) when
    /// that was told, and since when. The own character's are its list; another's are `others_nanos` (while their
    /// time lasts).
    fn nanos_on(&self, id: u32) -> Vec<(u32, Option<u32>, Instant)> {
        if id == self.own {
            let at = self.nano_times_at.unwrap_or_else(Instant::now);
            return self.nano_times.iter().map(|&(nano, ms)| (nano, Some(ms), at)).collect();
        }
        self.others_nanos.get(&id).into_iter().flatten().filter(|(_, (ms, at))| at.elapsed().as_millis() < u128::from(*ms)).map(|(&nano, &(ms, at))| (nano, Some(ms), at)).collect()
    }

    /// A program starts on a character, or is given a new time: the server's `CharacterAction` 0x62 for that
    /// character, naming the nano as its target, the caster in its first parameter and the time in the second
    /// (FUN_1005d61f's case at 0x1005dd25: `FUN_100517f3(nano, time, 1, 1, (0xc350, parameter 1), ...)` on the
    /// message's character). The time is in hundredths of a second (the captures: 500 is taken off 4.95 s later,
    /// 1500 after 15.07 s). Until 2026-11-18 the client read this for its own character only, and only when its own
    /// character was the caster (it took the first parameter for the character the nano is on), so a program
    /// another player cast on it never joined its list; and it took the time for milliseconds.
    ///
    /// With a time and the program's template (FUN_100517f3 does nothing without either), the programs of its line
    /// running on the character are ended first (0x1005182a..0x1005189b: FUN_1004e9cc, the running one's order at most
    /// the new one's and the same line, `combat::same_line` replacing, each ended by FUN_10051041 as a `Buff` ends it):
    /// the same program among them, started again. Then the program's own spell lists run on the character
    /// (`spelllist::program_lists`, [`World::run_program_lists`]). Until 2026-12-06 the client ran none of them: ordering a
    /// vehicle starts "Order Mech Stun" (266721), whose stun the server holds the character to for 17 seconds, and the
    /// client walked on and was put back at the stun's place by the server after each step (the user's log of
    /// 2026-12-06: 39 times).
    fn program_started(&mut self, on: u32, nano: u32, caster: u32, hundredths: u32) {
        let program = if hundredths > 0 { self.program(nano) } else { None };
        if let Some(new) = &program {
            let running: Vec<u32> = if on == self.own { self.nanos.clone() } else { self.others_nanos.get(&on).map(|m| m.keys().copied().collect()).unwrap_or_default() };
            for r in running {
                if self.program(r).is_some_and(|old| crate::combat::same_line(&new.line, &old.line, true)) {
                    self.program_ended(on, r);
                }
            }
        }
        let ms = hundredths.saturating_mul(10);
        if on == self.own {
            self.nano_duration(nano, ms);
        } else {
            self.others_nanos.entry(on).or_default().insert(nano, (ms, Instant::now()));
        }
        if let Some(program) = program {
            self.run_program_lists(on, caster, &program.start);
        }
    }

    /// A nano program as starting and ending it needs it ([`Program`]), read once from the database (none while the
    /// database is not open or has no such program, which is asked again next time).
    fn program(&mut self, nano: u32) -> Option<Arc<Program>> {
        if let Some(p) = self.programs.get(&nano) {
            return Some(p.clone());
        }
        let template = nano_template(nano)?;
        let item = mao_formats::item::Item::parse(&template);
        let line = crate::combat::NanoLine::of(nano, |s| item.as_ref()?.stat(s).map(|v| v as i64));
        let program = Arc::new(Program { line, start: crate::spelllist::program_lists(&template, true), end: crate::spelllist::program_lists(&template, false) });
        self.programs.insert(nano, program.clone());
        Some(program)
    }

    /// A program's own spell lists (`spelllist::program_lists`) run on the character `on`, each as FUN_1004ecb4 hands it to the
    /// character's `Beholder_t` +0x30 ([`crate::spelllist::run`]): the character the list's caster (+0x1c), `caster` its +0x28
    /// identity, then the waiting runs' turn in the same moment, as for the server's `SpellList`.
    fn run_program_lists(&mut self, on: u32, caster: u32, lists: &[(Vec<mao_formats::spell::Spell>, bool)]) {
        let character = (crate::requirements::CHARACTER, on);
        for (spells, ending) in lists {
            let list = crate::spelllist::SpellList { spells: spells.clone(), caster: character, target: (crate::requirements::CHARACTER, caster), ending: *ending, ..Default::default() };
            let now = self.spell_now();
            let mut queue = std::mem::take(&mut self.spell_queue);
            let mut out = crate::spelllist::run(&list, character, &*self, &mut queue, now);
            out.extend(queue.tick(&*self, now));
            self.spell_queue = queue;
            self.spell_outcomes(out);
        }
    }

    /// The server takes a program off a character: `Buff` (see `others_nanos`). One's own leaves the running list
    /// (and what it added to the stats); another's leaves that character's. A polymorph's body goes with its
    /// program, when the body is still that program's (FUN_100a7aa2 ending: only while `MonsterData` is the spell's
    /// template). A program that was running has its lists run ending (FUN_10051041 → FUN_10050b90, only for one on the
    /// character's running list, FUN_1004f34f): a stun's ends and the character may move again.
    fn program_ended(&mut self, on: u32, nano: u32) {
        let was_running = if on == self.own { self.nanos.contains(&nano) } else { self.others_nanos.get(&on).is_some_and(|m| m.contains_key(&nano)) };
        if was_running {
            if let Some(program) = self.program(nano) {
                self.run_program_lists(on, on, &program.end);
            }
        } else if on == self.own && self.program(nano).is_some_and(|p| !p.end.is_empty()) {
            // (for the log: a program's end that undoes nothing, because the program was not on the running list)
            eprintln!("program {nano} taken off, but it was not running here: its ending lists are not run");
        }
        if on == self.own {
            if was_running {
                self.nano_times.retain(|t| t.0 != nano);
                self.nanos.retain(|n| *n != nano);
                self.nano_list_changed = true;
                self.mods_dirty = true;
            }
            return;
        }
        if let Some(nanos) = self.others_nanos.get_mut(&on) {
            nanos.remove(&nano);
            if nanos.is_empty() {
                self.others_nanos.remove(&on);
            }
        }
        let body = ITEM_DB.get().and_then(|db| db.get(mao_formats::resource::Id { kind: 0xfde85, instance: nano }).ok().flatten()).and_then(|data| mao_formats::item::polymorph_template(&data));
        if body.is_some() && self.crafts.get(&on).map(|c| c.0) == body {
            self.person_again(on);
        }
    }

    /// The identity `N3Msg_DeleteItem` names an item of a container window by, when the container of that handle
    /// still has the item of these templates at that place: `(0x6b, handle << 16 | place)` in an own backpack, a
    /// chest or a corpse (`Chest_t`'s FUN_1007e3e3), `(0x69, place)` in the bank, `(0x6e, place)` in the overflow.
    /// None for the organization's contract (its items' identities were not read) and for an item that is gone or
    /// another by now: a delete cannot be taken back, and a backpack opened again has another handle.
    fn delete_target(&self, handle: u32, place: u32, low: u32, high: u32) -> Option<(u32, u32)> {
        let there = |entries: &[inventory::Entry]| entries.iter().any(|e| e.slot == place && e.low_id == low && e.high_id == high);
        if self.bags.values().any(|b| b.handle == handle && there(&b.entries)) {
            return Some((0x6b, handle << 16 | (place & 0xffff)));
        }
        let loot = self.loots.iter().find(|l| l.handle == handle && there(&l.entries))?;
        match loot.identity.0 {
            crate::loot::ORGANIZATION => None,
            crate::loot::BANK => Some((0x69, place)),
            crate::loot::OVERFLOW => Some((0x6e, place)),
            _ => Some((0x6b, handle << 16 | (place & 0xffff))),
        }
    }

    /// The server's `DeleteItem` (`CharacterAction` 0x70) for an item of a container (FUN_1005d61f's case 33 →
    /// FUN_1004a5e9: the bag by the identity's high word, the place its low one; the container is signalled as
    /// changed): the answer to one's own delete, and an item of a bag used up by a combine. The whole item goes (the
    /// first parameter is zero in every one the captures have; with one, the original takes one off a stack). Until
    /// 2026-11-18 only the inventory's was read, and a piece used up inside a backpack stayed in its window.
    fn container_item_gone(&mut self, item: (u32, u32)) {
        match item.0 {
            0x6b => {
                let (handle, place) = (item.1 >> 16, item.1 & 0xffff);
                if let Some(bag) = self.bags.values_mut().find(|b| b.handle == handle) {
                    let before = bag.entries.len();
                    bag.entries.retain(|e| e.slot != place);
                    self.bags_changed |= bag.entries.len() != before;
                }
                if let Some(loot) = self.loots.iter_mut().find(|l| l.handle == handle && !matches!(l.identity.0, crate::loot::BANK | crate::loot::OVERFLOW)) {
                    let before = loot.entries.len();
                    loot.entries.retain(|e| e.slot != place);
                    self.loot_changed |= loot.entries.len() != before;
                }
            }
            kind => {
                let of = if kind == 0x69 { crate::loot::BANK } else { crate::loot::OVERFLOW };
                if let Some(loot) = self.loots.iter_mut().find(|l| l.identity.0 == of) {
                    let before = loot.entries.len();
                    loot.entries.retain(|e| e.slot != item.1);
                    self.loot_changed |= loot.entries.len() != before;
                }
            }
        }
    }

    /// The character's own count of its pets, stat 458 `NPCNumPets`: Gamecode's `NpcHolder_t` sets it itself, to nothing
    /// when it is made (FUN_10052181) and to its pet list's size when a pet is added (FUN_1005299c) or taken away
    /// (FUN_10052932). The control center's Pets menu is shown by it (`CommandMenu.xml`: `s:npcnumpets!=0`).
    fn count_pets(&mut self) {
        let count = self.pets.len() as i64;
        if self.stats.insert(458, count) != Some(count) {
            self.stats_changed = true;
        }
    }

    /// Each pet's nano pool as the server's `Stat` messages told it (stat 214, which it sends of another character
    /// when it changes; the 2026-10-31 capture's two robots never had one): now, and the most it had, by stat 221
    /// if that was ever told (no capture has it of another character), else the largest number seen. The pet
    /// window's nano bar, this client's own.
    fn pet_nanos(&mut self) -> BTreeMap<u32, (i64, i64)> {
        let mut out = BTreeMap::new();
        for pet in self.pets.values() {
            let Some(stats) = self.others_stats.get(&pet.1) else { continue };
            let Some(&now) = stats.get(&214) else { continue };
            let seen = self.pet_nano_most.entry(pet.1).or_insert((now, i64::MIN));
            seen.0 = seen.0.max(now);
            // (`MAO_PET_NANO_LOG=1`: each change told, for the log; what the server tells of a pet's nano was in no capture)
            if seen.1 != now && std::env::var_os("MAO_PET_NANO_LOG").is_some() {
                eprintln!("pet nano: {} {:x} has {now} (most seen {}, stat 221 {:?})", self.names.get(&pet.1).map_or("?", |n| n.0.as_str()), pet.1, seen.0, stats.get(&221));
            }
            seen.1 = now;
            out.insert(pet.1, (now, stats.get(&221).copied().filter(|m| *m > 0).unwrap_or(seen.0)));
        }
        out
    }

    /// The place a pet has by its kind (`pets::place`: `PetTypeToLocation`), 0 for none or for one not announced.
    fn pet_place(&self, pet: u32) -> u32 {
        self.infos.get(&pet).map_or(0, |i| crate::pets::place(i.family, i.pet_type))
    }

    /// A pet came (`PetWindowModule_c::AddPet` 0x1007f0f9): with "Remember Pet Names" on, a place, a name kept for
    /// that place and another name of its own, it is renamed to the kept one (`N3Msg_SendPetCommand(0, pet, 15, 0,
    /// name)`, sent by the game loop).
    fn rename_remembered(&self, pet: (u32, u32)) {
        let place = self.pet_place(pet.1);
        if place == 0 || !crate::pets::remembering() {
            return;
        }
        let Some(name) = crate::pets::remembered(self.own, place).filter(|n| !n.is_empty()) else { return };
        if self.names.get(&pet.1).is_none_or(|n| n.0 != name) {
            crate::pets::send_rename(pet, name);
        }
    }

    /// The pets a `/pet ... rename` is for: each name's pet (without regard to case), `all` none at all (the
    /// server takes every pet), and with none named the selected target. Nothing when a name is no pet's.
    /// The pets a `/pet` line names (Gamecode FUN_100542ad): none named, the empty list (every pet), but for a rename the
    /// selected target; `all` first, the empty list; else every pet whose name is one of them, without regard to case, and
    /// nothing (the command is dropped) when none is.
    fn pets_named(&self, named: &[String], target: Option<u32>, command: u32) -> Option<Vec<(u32, u32)>> {
        if named.is_empty() {
            return Some(if command == 15 { target.map(|t| (self.types.get(&t).copied().unwrap_or(n3::CHARACTER), t)).into_iter().collect() } else { Vec::new() });
        }
        if named[0].eq_ignore_ascii_case("all") {
            return Some(Vec::new());
        }
        let pets: Vec<(u32, u32)> = self.pets.values().copied().filter(|p| self.names.get(&p.1).is_some_and(|name| named.iter().any(|n| name.0.eq_ignore_ascii_case(n)))).collect();
        (!pets.is_empty()).then_some(pets)
    }

    /// Whether a pet is a service tower (`N3Msg_IsPetTower`, Gamecode 0x10016d1e: its `PetType`, stat 512, is 15).
    fn pet_is_tower(&self, pet: u32) -> bool {
        self.infos.get(&pet).and_then(|i| i.pet_type) == Some(15)
    }

    /// Another character's body in place of its own is put away (a craft taken off, a polymorph ended): one that had
    /// been announced with it is a person again, at the scale its update kept for it where it kept one (a craft's
    /// temporary set; a polymorph sets none, and the scale was the person's all along).
    fn person_again(&mut self, id: u32) {
        self.crafts.remove(&id);
        if let Some(info) = self.infos.get_mut(&id).filter(|i| i.monster.unwrap_or(0) != 0) {
            info.monster = Some(0);
            if let Some(kept) = info.kept_scale {
                info.scale = Some(kept as u16);
            }
        }
    }

    /// The spell runner's clock: seconds since its first use.
    fn spell_now(&mut self) -> f64 {
        self.spell_epoch.get_or_insert_with(Instant::now).elapsed().as_secs_f64()
    }

    /// What the spell runs did (`spelllist::Outcome`): effects to start, stuns on the state flags, stats set on one's own
    /// character (the client keeps no stats of others), fly mode switched on or off.
    fn spell_outcomes(&mut self, out: Vec<(crate::requirements::Holder, crate::spelllist::Outcome)>) {
        for (on, outcome) in out {
            match outcome {
                // (FUN_100a8107: the movement's 0x1d or 0x27; the game loop does the rest for one's own character)
                crate::spelllist::Outcome::Fly { begin } => {
                    // (before anything else the spell has one who sits, sleeps or lounges get up: the movement's
                    // 0x25 after 0x29 / 0x2a, by the mode read once; nothing is told the server. A crawler's 0x28: no
                    // crawling is kept here.)
                    self.stand_up(on.1);
                    if begin {
                        self.flying.insert(on.1);
                    } else {
                        self.flying.remove(&on.1);
                    }
                }
                crate::spelllist::Outcome::Effect { effect, seconds, colours } => {
                    self.spell_effects_made.push((on.1, effect, seconds));
                    // (a 0xcfd4's colours go with the effect it makes; one made again without them has its own)
                    match colours {
                        Some(c) => self.spell_colours.insert((on.1, effect), c),
                        None => self.spell_colours.remove(&(on.1, effect)),
                    };
                }
                crate::spelllist::Outcome::Flags { mask, add } => {
                    let mut flags = self.take_flags(on.1);
                    let came_on = if add {
                        flags.add(mask)
                    } else {
                        flags.remove(mask);
                        0
                    };
                    self.put_flags(on.1, flags);
                    if came_on & 0x2000000 != 0 {
                        // (FUN_10044aac: the flag 0x2000000 coming on takes a character in fly mode out of it, the 0x27)
                        self.end_flight(on.1);
                    }
                }
                crate::spelllist::Outcome::FlagsLater { mask, add, seconds } => {
                    let due = self.spell_now() + seconds as f64;
                    self.flag_events.push((on.1, mask, add, due));
                }
                crate::spelllist::Outcome::Stun { begin, npc } => {
                    let mut flags = self.take_flags(on.1);
                    flags.stun(begin, npc);
                    self.put_flags(on.1, flags);
                    // (its beginning also stops the one stunned, FUN_1005a02c(1): the movement's own check (+0x9c, FUN_1006f52a)
                    // then +0x98, for a creature `NPCVehicle_t`'s FUN_100713de, the full stop (0x15), its path cleared
                    // (FUN_10070df1) and no target followed (FUN_1007034b with 0): the walk the server set it on ends. The
                    // check is taken as passing. One's own, a `PlayerVehicle_t` (FUN_100718f0: the full stop alone), is held by
                    // the state flags, above.)
                    if begin && on.1 != self.own {
                        self.paths.remove(&on.1);
                        // (and a character moving by its movement messages stops: the full stop's transition)
                        if let Some(m) = self.others_move.get_mut(&on.1) {
                            m.transition(mao_net::n3::movement::FULL_STOP);
                        }
                    }
                }
                crate::spelllist::Outcome::Control { state, begin, told } => {
                    let npc = on.1 != self.own && self.names.get(&on.1).is_some_and(|n| !n.1);
                    let mut flags = self.take_flags(on.1);
                    let control = self.control.entry(on.1).or_default();
                    if begin {
                        control.enter(state, npc, &mut flags);
                    } else {
                        control.leave(state, npc, &mut flags);
                    }
                    self.put_flags(on.1, flags);
                    if told {
                        self.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, crate::feedback::plain("Feedback_FearActivated")));
                    }
                }
                // (FUN_100a4f8a sets it on any character: another's goes with the stats its `Stat` messages set)
                crate::spelllist::Outcome::SetStat { stat, value } => {
                    if on.1 == self.own {
                        self.stats.insert(stat, value as i64);
                        self.stats_changed = true;
                    } else {
                        self.others_stats.entry(on.1).or_default().insert(stat, value as i64);
                    }
                }
                crate::spelllist::Outcome::TempStat { stat, value, begin } => {
                    if on.1 == self.own {
                        self.temp_stat(stat, begin.then_some(value as i64));
                    }
                }
                // (another's `Scale` alone is kept, the one modifier of another that is seen: one's own modifiers are
                // worked out from its programs and items, `derived`)
                crate::spelllist::Outcome::Modify { stat, amount, begin } => {
                    if on.1 != self.own && stat == 360 {
                        self.scale_modified(on.1, if begin { amount as i64 } else { -(amount as i64) });
                    }
                }
                crate::spelllist::Outcome::Text { spell } => {
                    let distance = self.position_of(on.1).zip(self.position_of(self.own)).map(|(a, b)| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt());
                    if let Some(line) = crate::notifications::spell_line(&spell, false, on.1 == self.own, distance) {
                        crate::notifications::add(&line);
                    }
                }
                // (FUN_100a83d8: an item, nothing; anything not a character, "need a target"; a character that is not an
                // NPC, nothing; an NPC the caster may attack (its weapon holder's FUN_10069a9f, no lines of its own),
                // nothing, else "not allowed". Told only when the caster is the client's own character, FUN_10059047.)
                // (FUN_100a879c: an item is passed over; on anything else the client's own caster is told)
                crate::spelllist::Outcome::StunNoTarget { caster } => {
                    if caster == (crate::requirements::CHARACTER, self.own) && !self.item_dynels.contains_key(&on.1) {
                        self.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, crate::feedback::plain("Feedback_YouNeedToSelectATargetForProgram")));
                    }
                }
                crate::spelllist::Outcome::AttackCheck { caster } => {
                    if caster != (crate::requirements::CHARACTER, self.own) || self.item_dynels.contains_key(&on.1) {
                        continue;
                    }
                    let line = if on.0 != crate::requirements::CHARACTER {
                        Some("Feedback_NeedTargetForItem")
                    } else if on.1 != self.own && self.names.get(&on.1).is_some_and(|n| !n.1) && crate::combat::can_attack(self.attacker(), self.attack_target(Some(on.1))).is_err() {
                        Some("Feedback_NotAllowedToAttackTarget")
                    } else {
                        None
                    };
                    if let Some(name) = line {
                        self.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, crate::feedback::plain(name)));
                    }
                }
            }
        }
    }

    /// The waiting spell runs' turn (FUN_10002fc7), each frame.
    fn tick_spells(&mut self) {
        // (the queued flag changes that are due, each as FUN_10059e90 makes it: 0x80 FUN_10044c71, 0x40 FUN_10044aac)
        if !self.flag_events.is_empty() {
            let now = self.spell_now();
            let (due, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut self.flag_events).into_iter().partition(|e| e.3 <= now);
            self.flag_events = waiting;
            self.spell_outcomes(due.into_iter().map(|(id, mask, add, _)| ((crate::requirements::CHARACTER, id), crate::spelllist::Outcome::Flags { mask, add })).collect());
        }
        if self.spell_queue.runs.is_empty() {
            return;
        }
        let now = self.spell_now();
        let mut queue = std::mem::take(&mut self.spell_queue);
        let out = queue.tick(&*self, now);
        self.spell_queue = queue;
        self.spell_outcomes(out);
    }

    /// A character is in fly mode: one's own as the game loop has it (`own_flying`); another only when the server's spell
    /// list said so (`flying`).
    fn flies(&self, id: u32) -> bool {
        if id == self.own { self.own_flying } else { self.flying.contains(&id) }
    }

    /// FUN_10045020 (and FUN_10044aac's own 0x27): a character in fly mode leaves it. One's own leaves the server's list's
    /// flight and the one the client reads from its programs and worn items alike (`flight_cut`).
    fn end_flight(&mut self, id: u32) {
        if !self.flies(id) {
            return;
        }
        self.flying.remove(&id);
        if id == self.own {
            self.flight_cut = true;
        }
    }

    /// FUN_1004507e: a character in the sneak mode (6) is given the movement that leaves it (0x24, the vehicle's
    /// transition FUN_1006e4ca); one in another mode is left alone. One's own vehicle tells the server of the movement:
    /// the play loop sends it (`sneak_left`), as the 16:55 capture has the original send it from this same function
    /// when an item is used while sneaking.
    fn leave_sneak(&mut self, id: u32) {
        if self.sneaking.remove(&id) && id == self.own {
            self.sneak_left = true;
        }
    }

    /// FUN_100450c0, on each player character's game tick (FUN_1005b55d, not for an NPC; here each pass): one in fly mode
    /// with a class-5 tower site among the four sites nearest it within 40 m leaves fly mode (FUN_10045020). One's own is
    /// taken at `own_at`, the game loop's place.
    fn tower_flight_ends(&mut self, own_at: [f32; 3]) {
        let Some(towers) = self.towers.get(&self.tower_playfield) else { return };
        let mut ended = Vec::new();
        if self.own_flying && mao_net::landcontrol::class_near(towers, own_at, 5) {
            ended.push(self.own);
        }
        for &id in &self.flying {
            if id != self.own && self.names.get(&id).is_some_and(|n| n.1) && self.position_of(id).is_some_and(|p| mao_net::landcontrol::class_near(towers, p, 5)) {
                ended.push(id);
            }
        }
        for id in ended {
            self.end_flight(id);
        }
    }

    /// One's own character cannot move: a stun took both of its state flags 2 and 4 (`N3Msg_MouseMovement`, FUN_1006bd94).
    /// The flags are the stat 224 as it stands, the server's `Stat` included ([`World::take_flags`]); the stat is asked only
    /// once a spell list has changed the character's flags (this client's safety: a stat the server alone left without
    /// them holds nobody).
    fn own_stunned(&self) -> bool {
        self.state_flags.contains_key(&self.own) && self.stats.get(&224).is_some_and(|&v| v as u32 & 6 == 0)
    }

    /// A character's state flags, taken for a change and put back by [`World::put_flags`]. One's own are its stat 224 as it
    /// stands now, which the server's `Stat` writes too (FUN_10044aac and FUN_10044c71 read the stat, FUN_10059218, change
    /// it by their counts and write it, FUN_100591ef); only the counts are kept here, started from the stat as the
    /// character was made (FUN_1004496c in its constructor: `own_born_flags`, the world entry's; the stat as it is when
    /// no world entry was seen, and 6, free to move, when the server sent none: a safety of this client's). Until
    /// 2026-12-23 one's own flags were a copy started from the stat when a list first changed them, and the server's `Stat`
    /// never reached the copy: a stun the server had already told by the stat started the counts at 0, its end brought
    /// them back to 0 and not above, and the character stood still until the next zoning (the user's save in a garden,
    /// "Stunned with Pleasure", 224391).
    fn take_flags(&mut self, id: u32) -> crate::spelllist::StateFlags {
        if id != self.own {
            return self.state_flags.remove(&id).unwrap_or_else(|| crate::spelllist::StateFlags::new(0));
        }
        let live = self.stats.get(&224).map_or(6, |&v| v as u32);
        let mut flags = self.state_flags.remove(&id).unwrap_or_else(|| crate::spelllist::StateFlags::new(self.own_born_flags.unwrap_or(live)));
        flags.bits = live;
        flags
    }

    /// The flags [`World::take_flags`] gave, changed: one's own written to its stat 224.
    fn put_flags(&mut self, id: u32, flags: crate::spelllist::StateFlags) {
        if id == self.own {
            let before = self.stats.insert(224, flags.bits as i64).map_or(6, |v| v as u32);
            if (before & 6 != 0) != flags.can_move() {
                eprintln!("own state flags {before:#x} -> {:#x}: {}", flags.bits, if flags.can_move() { "free to move" } else { "held still" });
            }
        }
        self.state_flags.insert(id, flags);
    }

    /// The item a swing of this class is made with in place of the weapon: Brawl's and Dimach's own (Gamecode
    /// FUN_1003c7a6 takes the special's item by FUN_10068c19 and plays its animation, `specials`). One's own character's
    /// as the server listed it (`SpecialAttackWeapon`), anyone else's the item every character has for it; none for
    /// any other swing.
    fn swing_item(&self, id: u32, class: u32) -> Option<u32> {
        let (stat, every) = crate::specials::Special::of_class(class)?.own_item()?;
        Some(self.special_items.get(&stat).copied().filter(|_| id == self.own).unwrap_or(every))
    }

    /// Which round of its swing this attack note of a character's is, counted from 0: a burst's animation has a note
    /// for each of its rounds. `began` is when the swing began.
    fn swing_round(&mut self, id: u32, began: Instant) -> u8 {
        let e = self.swing_rounds.entry(id).or_insert((began, 0));
        if e.0 != began {
            *e = (began, 0);
        }
        let round = e.1;
        e.1 = e.1.saturating_add(1);
        round
    }

    /// The blow of the melee special told of a character, to be shown now (an attack note of its swing came): the
    /// special, the weapon's place, the target and the damage; none when it has shown all its blows.
    fn special_blow(&mut self, id: u32) -> Option<(crate::specials::Special, u32, u32, i64)> {
        let e = self.special_blows.get_mut(&id)?;
        if e.5 >= e.0.strikes() {
            return None;
        }
        e.5 += 1;
        Some((e.0, e.1, e.2, e.3))
    }

    /// The melee specials whose swing brought no attack note in time (`specials::LATEST`; Dimach's blow lands a second
    /// and a half into its swing: [`specials::LATEST_DIMACH`]): their blows are shown now, as [`special_blow`] gives
    /// them, each with the one who made it. The two-handed weapons' Sneak Attack (`blade2h-downcut`) has no note at
    /// all. The ones told three seconds ago are forgotten.
    fn late_special_blows(&mut self) -> Vec<(u32, crate::specials::Special, u32, u32, i64)> {
        let late: Vec<u32> = self
            .special_blows
            .iter()
            .filter(|(_, e)| e.5 == 0 && e.4.elapsed().as_secs_f32() >= if e.0 == crate::specials::Special::Dimach { crate::specials::LATEST_DIMACH } else { crate::specials::LATEST })
            .map(|(id, _)| *id)
            .collect();
        let out = late.into_iter().filter_map(|id| self.special_blow(id).map(|(special, slot, target, amount)| (id, special, slot, target, amount))).collect();
        self.special_blows.retain(|_, e| e.4.elapsed().as_secs_f32() < 3.0);
        out
    }

    /// The weapon template a character holds in a place: the server's `WeaponItemFullUpdate`, or the client's own inventory.
    fn weapon_of(&self, id: u32, slot: u32) -> Option<u32> {
        self.weapons.get(&(id, slot as u8)).copied().or_else(|| (id == self.own).then(|| self.inventory.as_ref()?.iter().find(|e| e.slot == slot).map(|e| e.low_id)).flatten())
    }

    /// The weapons' attack timers when the character starts fighting (FUN_1006a1b1 → FUN_1006872e): for each of the 16 weapon
    /// places with a weapon (FUN_100685bb), FUN_10068331 with the weapon's attack and recharge times (FUN_10067c74,
    /// FUN_10067d92, truncated): started again (FUN_1003d8c3, its time left then moved by `50 − rand() × first × 0.5 / 32767`)
    /// when forced — no attack entry is unheld (FUN_1003d0cb) — or when its entry is held, else only given the new times; then
    /// flag 2. The attack part is fighting again (+0x44 = 2) and every attack bar is shown again (FUN_1003d29b).
    fn start_attack_timers(&mut self) {
        use crate::timers::{ATTACK, HELD, TAKES_TURNS};
        let force = !self.timers.has_unheld(ATTACK);
        for slot in 0..16u32 {
            let Some(template) = self.weapon_of(self.own, slot) else { continue };
            let stats = &self.stats;
            let player = |k: u32| stats.get(&k).copied().unwrap_or(0);
            let item = |k: u32| template_stat(template, k).map(|v| v as i32);
            let first = crate::gui::iteminfo::swing_time(&item, &player, false) as i32;
            let second = crate::gui::iteminfo::swing_time(&item, &player, true) as i32;
            let (place, started) = match self.timers.find(ATTACK, slot) {
                Some(p) if !force && self.timers.get(p).is_some_and(|e| e.flags & HELD == 0) => {
                    let e = self.timers.entries[p].as_mut().unwrap();
                    (e.first, e.second) = (first, second);
                    (p, false)
                }
                Some(p) => {
                    self.timers.restart(p, first, second);
                    (self.timers.find(ATTACK, slot).unwrap(), true)
                }
                None => (self.timers.add(first, second, ATTACK, slot), true),
            };
            if started {
                let r = self.timer_rand.next();
                let jitter = 50 - (r as f64 * first as f64 * 0.5 / 32767.0) as i32;
                self.timers.entries[place].as_mut().unwrap().left += jitter as f32;
            }
            self.timers.entries[place].as_mut().unwrap().flags |= TAKES_TURNS;
        }
        self.timers.attacks_stopped = false;
        self.timers.signal_attacks();
    }

    /// The client's own nano cast (the server's `CastNanoSpell`: FUN_1007284f → FUN_10051c98 → FUN_1005141d): with no cast
    /// under way, its cast time ([`crate::timers::cast_seconds`]) as a kind-3 entry over that many hundredths, its second
    /// phase the nano's RechargeDelay (210), made the running entry, its bar shown (the one signal a nano entry gets). A cast
    /// of no time lands at once and has none. The entry goes when the cast lands (FUN_1004ebd0).
    fn start_cast_timer(&mut self, nano: u32) {
        if self.own_cast.is_some() {
            return;
        }
        let stats = &self.stats;
        let seconds = crate::timers::cast_seconds(&|k| nano_stat(nano, k), &|k| stats.get(&k).copied().unwrap_or(0));
        // (no program runs while one is cast, nor for its recharge after: the windows fade the programs for that time,
        // this client's own showing of it)
        let busy = seconds.max(0.0) + nano_stat(nano, 210).unwrap_or(0).max(0) as f32 / 100.0;
        if busy > 0.0 {
            crate::actions::set_nano_lock(busy);
        }
        if seconds <= 0.0 {
            return;
        }
        let recharge = nano_stat(nano, 210).unwrap_or(0) as i32;
        let place = self.timers.add((seconds * 100.0) as i32, recharge, crate::timers::NANO, nano);
        self.timers.run(place);
        self.timers.events.push(crate::timers::Event::Start(place));
        self.own_cast = Some((place, Instant::now() + Duration::from_secs_f32(seconds)));
    }

    /// The timer list moved on (FUN_1003d517 each frame) and the bars made to follow it (`TimerSystemModule_t`), for the
    /// interface: the client's nano cast taken off when it lands (FUN_1004ebd0), an item's entry once its first phase is over
    /// (FUN_1003badb).
    fn tick_timers(&mut self) {
        let now = Instant::now();
        if self.own_cast.is_some_and(|(_, at)| now >= at) {
            let (place, _) = self.own_cast.take().unwrap();
            self.timers.remove(place);
        }
        let seconds = self.timers_moved.map_or(0.0, |t| now.duration_since(t).as_secs_f32());
        self.timers_moved = Some(now);
        // (Features, stat 224, bit 2: a character without the stat is taken to have it, as the captured player did)
        let features = self.stats.get(&224).is_none_or(|f| f & 2 != 0);
        self.timers.tick(seconds, features);
        while let Some(place) = self.timers.entries.iter().position(|e| e.as_ref().is_some_and(|e| e.kind == crate::timers::ITEM && e.flags & crate::timers::HELD != 0)) {
            self.timers.remove(place);
        }
        self.timer_bars.update(&mut self.timers);
        *crate::ui::TIMERS.lock().unwrap_or_else(|e| e.into_inner()) = self.timer_bars.shown(&self.timers);
    }

    /// A character's `Fatness` stat (47), the build of the body it is drawn with (0 thin, 1 medium, 2 fat: Gamecode
    /// FUN_100585bf): one's own as its stats have it, another's as its full update said (the packed word's two bits at
    /// 3, `EntityInfo::fatness`) or a `Stat` message changed it since; 1 for one not announced.
    fn fatness(&self, id: u32) -> i32 {
        let announced = self.infos.get(&id).map_or(1, |i| i.fatness as i32);
        let stats = if id == self.own { Some(&self.stats) } else { self.others_stats.get(&id) };
        stats.and_then(|s| s.get(&47)).map_or(announced, |&v| v as i32)
    }

    /// Another character's own body's scale in percent: the `Scale` stat its full update set (`EntityInfo::scale`: a
    /// player's too since 2026-11-18, before which every other player and humanoid NPC was drawn at 100), not below
    /// 20, which is where `SimpleChar_t`'s SetStat (FUN_1005a3b1) holds stat 360; 100 for one not announced. A player
    /// with a monster body (`MonsterData`: a polymorph, a Yalmaha at 20) has that scale for that body (`crafts`), and
    /// 100 here, for the person drawn where the body's template is not to be had. With it goes what a program's own
    /// list added to the stat's modifier (`scale_modified`: a 0xcf35, which the original applies at once, FUN_10064a0e).
    /// Not followed: a `Stat` message that sets another's `Scale` (none in the captures' 30,000).
    fn others_scale(&self, id: u32) -> f32 {
        match self.infos.get(&id).filter(|i| i.monster.unwrap_or(0) == 0).and_then(|i| i.scale) {
            Some(s) => ((s as f32).max(20.0) + self.scale_mods.get(&id).map_or(0, |m| m.1) as f32).max(1.0),
            None => 100.0,
        }
    }

    /// The body scale of a creature or NPC in percent, as the original sizes it: its `Scale` stat from the full update
    /// (`EntityInfo::scale`, 100 for none or 0) with the modifier map's part the body was last sized with
    /// ([`World::scale_modified`]), not under 1 (FUN_10044eb0).
    fn body_scale(&self, id: u32) -> u32 {
        let own = self.infos.get(&id).and_then(|i| i.scale).filter(|&s| s != 0).map_or(100, i64::from);
        (own + self.scale_mods.get(&id).map_or(0, |m| m.1)).max(1) as u32
    }

    /// Another character's `Scale` gains (or loses) a modifier: `AddModifier` (FUN_10064a0e) and its undoing
    /// (FUN_10064be1) change the stat's part of the modifier map and, for stat 360, size the body anew at once
    /// (FUN_10044eb0: the stat in mode 3, the stored value and the map's part).
    fn scale_modified(&mut self, id: u32, by: i64) {
        let m = self.scale_mods.entry(id).or_default();
        m.0 += by;
        m.1 = m.0;
    }

    /// Another character put an item on (`on`) or took it off: the server's `TemplateAction` 6 or 7 for it, which
    /// the original answers by running the item's wear list on that character itself (`TemplateActionIIR_t`'s exec
    /// FUN_1007aa44 → FUN_1004d68c → FUN_1004bc13 / FUN_1004bca8, with no test for one's own character; the server
    /// sends no list and no stat for it: in the capture of a player putting a Yalmaha XL on in view there is this
    /// message and then only his moves, climbing). Of the lists' spells the two the onlooker sees are taken: the body
    /// (0xcf44 with its scale, `mao_formats::item::craft`: FUN_100a7aa2 begins only on a character that has no monster
    /// body and ends only while the body is still this spell's) and the fly mode (0xcf92, `worn_grants_flight`:
    /// begun, the character stands up and flies; ended, it does not). The item is the one of the pair whose quality
    /// is nearer the message's (FUN_1007d26c). Taking a craft off is in no capture: that half is the code's alone.
    fn others_wear(&mut self, id: u32, low: u32, high: u32, quality: u32, on: bool) {
        let Some(db) = ITEM_DB.get() else { return };
        let level = |template: u32| template_stat(template, 54).map_or(i64::MAX, |q| (q - quality as i64).abs());
        let template = if level(high) < level(low) { high } else { low };
        let Some(data) = db.get(mao_formats::resource::Id { kind: mao_formats::item::TEMPLATE, instance: template }).ok().flatten() else { return };
        let craft = mao_formats::item::craft(&data, mao_formats::item::WEAR_EVENT);
        let flies = mao_formats::item::worn_grants_flight(&data);
        if on {
            if let Some(craft) = craft
                && !self.crafts.contains_key(&id)
            {
                self.crafts.insert(id, craft);
            }
            if flies {
                self.stand_up(id);
                self.flying.insert(id);
            }
        } else {
            if let Some(craft) = craft
                && self.crafts.get(&id).is_some_and(|c| c.0 == craft.0)
            {
                self.person_again(id);
            }
            if flies {
                self.flying.remove(&id);
            }
        }
    }

    /// A stack of a bag of one's own split in the client's own list, as the original splits it before it tells the
    /// server (Gamecode FUN_1004a2bf for an item `(0x6b, handle << 16 | place)`: the bag by the handle, `count` off
    /// the stack, and a stack of `count` at the bag's first free place, counted from 0; the bag is signalled as
    /// changed). The new stack's place; nothing when the bag or the stack is not there, the stack has no more than
    /// `count`, or the bag is full.
    fn split_in_bag(&mut self, handle: u32, place: u32, count: u32) -> Option<u32> {
        let bag = self.bags.values_mut().find(|b| b.handle == handle)?;
        let free = crate::places::split_entry(&mut bag.entries, place, count, 0, crate::loot::BAG_PLACES as u32)?;
        self.bags_changed = true;
        Some(free)
    }

    /// The server allowed a use of an item of the backpack (`(0x68, place)`; action 3 a plain use, 5 on something, 0x20
    /// on a character): the use command's answer in state 1, FUN_1007ccb3 → FUN_1003bcdc → FUN_1003bb5a, which, unless
    /// an item timer runs, makes the item's ItemDelay (294) and RechargeDelay (210) a kind-4 entry and the running one
    /// (flag 2) — except a plain use of a bag or of an item whose two times are under 31 hundredths, which is used at
    /// once (FUN_1003b8f3).
    ///
    /// The use itself goes to the server at the click, in the original as here (`N3Msg_UseItem` queues the command and
    /// the engine sends it that frame, once FUN_1007ce00 let it through). It is the server that waits the ItemDelay
    /// before the item works: in the captures a one-second stim's answer comes 0.38 s after the use and its effect
    /// 1.1 s after, a recall beacon's five seconds after. The timer only shows that wait: when its first phase ends
    /// the original takes the entry away and does its own, local, part of the use (FUN_1003badb: one off the stack),
    /// and sends nothing. So the bar starts with the server's answer (until 2026-11-18 it started at the click, a
    /// round trip early, and for a use the server refused too). The notes that said the original holds the use back
    /// until the timer's first phase is over were a misreading.
    ///
    /// Not ported: the original refuses a new use silently while an item timer runs, before anything is sent
    /// (FUN_1003b5b5's first test; here the use goes out and no second bar starts); and it does not end this timer on
    /// the server's `CharacterAction` 0x92, which ends the equip timer (kind 6), where this client's 0x92 takes the
    /// item timer away at every start of a move. Left together on purpose: with the 0x92 mistake mended alone, the
    /// timer of an item without an ItemDelay used on something (a first phase of 1234567890 as read) would never go.
    fn start_item_timer(&mut self, place: u32, action: u32) {
        use crate::timers::{ITEM, TAKES_TURNS};
        if self.timers.has(ITEM) {
            return;
        }
        let Some(e) = self.worn.iter().find(|e| e.slot == place) else { return };
        let (template, bag) = (e.low_id, e.is_bag());
        let recharge = template_stat(template, 210).unwrap_or(1234567890) as i32;
        let delay = template_stat(template, 294).unwrap_or(1234567890) as i32;
        if (delay.wrapping_add(recharge) < 31 || bag) && action == 3 {
            return;
        }
        let at = self.timers.add(delay, recharge, ITEM, place);
        self.timers.entries[at].as_mut().unwrap().flags |= TAKES_TURNS;
        self.timers.run(at);
    }

    /// The lines due by now: the end of a reload.
    fn tick_lines(&mut self) {
        if self.reload_done.is_some_and(|t| Instant::now() >= t) {
            self.reload_done = None;
            self.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, crate::feedback::plain("Feedback_ReloadingCompleted")));
        }
    }

    /// Who a character is in a fight line: the client's own, one it knows by name, or one it doesn't.
    /// Someone as the damage meter counts them (`damage.rs`): by the name the client has for them; none for a stranger.
    fn fighter(&self, id: u32) -> Option<crate::damage::Actor> {
        match self.names.get(&id) {
            Some((name, player)) => Some(crate::damage::Actor { id, name: name.clone(), player: *player || id == self.own }),
            None if id == self.own => Some(crate::damage::Actor { id, name: "You".to_string(), player: true }),
            None => None,
        }
    }

    /// A blow, a miss or a heal for the damage meter.
    fn metered(&self, attacker: u32, victim: u32, amount: i64, heal: bool, hit: crate::damage::Hit, source: &str) {
        let Some(victim) = self.fighter(victim) else { return };
        crate::damage::record(crate::damage::Event { attacker: self.fighter(attacker), victim, amount: amount.abs(), heal, hit, source: source.to_string() });
    }

    /// Whether a character is one of the client's own pets (FUN_10052907: in the client character's pet list).
    fn is_own_pet(&self, id: u32) -> bool {
        self.pets.values().any(|p| p.1 == id)
    }

    fn who(&self, id: u32) -> crate::feedback::Who<'_> {
        if id == self.own {
            crate::feedback::Who::You
        } else {
            self.died_as.get(&id).or_else(|| self.names.get(&id)).map_or(crate::feedback::Who::Unknown, |n| crate::feedback::Who::Named(&n.0, n.1))
        }
    }

    /// A nano landed on the character (or its duration changed): it joins the running list with that time, the others' times first
    /// brought up to now.
    fn nano_duration(&mut self, nano: u32, ms: u32) {
        let elapsed = self.nano_times_at.map_or(0, |t| t.elapsed().as_millis().min(u32::MAX as u128) as u32);
        for entry in &mut self.nano_times {
            entry.1 = entry.1.saturating_sub(elapsed);
        }
        match self.nano_times.iter_mut().find(|e| e.0 == nano) {
            Some(entry) => entry.1 = ms,
            None => {
                self.nano_times.push((nano, ms));
                self.nanos.push(nano);
                self.mods_dirty = true;
            }
        }
        self.nano_times_at = Some(Instant::now());
        self.nano_list_changed = true;
    }

    /// Takes the nanos whose time has run out off the running list.
    fn prune_nanos(&mut self) {
        let Some(at) = self.nano_times_at else { return };
        let elapsed = at.elapsed().as_millis().min(u32::MAX as u128) as u32;
        let before = self.nano_times.len();
        let ended: Vec<u32> = self.nano_times.iter().filter(|e| e.1 <= elapsed).map(|e| e.0).collect();
        if !ended.is_empty() {
            self.nano_times.retain(|e| e.1 > elapsed);
            self.nanos.retain(|n| !ended.contains(n));
            self.nano_list_changed = true;
            self.mods_dirty = true;
        }
        let _ = before;
    }

    /// A stat of one's own set for as long as a list lasts (spell 0xcf76, FUN_100a95c7), or the list's end (`None`).
    /// Beginning (FUN_10064d77): the stored value is kept, unless one is kept for the stat already, and the stat is set.
    /// Ending (FUN_1006420f): the kept value is put back and forgotten; with none kept nothing is done. A Yalmaha's wear
    /// list sets `Scale` (360) to 20 so, and taking it off gives the body its size back. (The kept values live as long as
    /// the session: a character that logs in on its craft has the 20 as its stored value, and what the original has kept
    /// for it then is not known.)
    fn temp_stat(&mut self, stat: u32, value: Option<i64>) {
        match value {
            Some(value) => {
                let stored = self.stats.get(&stat).copied();
                self.saved_stats.entry(stat).or_insert(stored);
                self.stats.insert(stat, value);
            }
            None => match self.saved_stats.remove(&stat) {
                Some(Some(kept)) => {
                    self.stats.insert(stat, kept);
                }
                Some(None) => {
                    self.stats.remove(&stat);
                }
                None => return,
            },
        }
        // (the skills window refuses a stat held so, FUN_100656fb)
        *crate::skillwindow::TEMPORARY.lock().unwrap_or_else(|e| e.into_inner()) = self.saved_stats.keys().copied().collect();
        self.stats_changed = true;
    }

    /// Works out the bonuses to the stored stats again when the worn items, perks or active nanos changed.
    fn refresh_mods(&mut self, db: &ResourceDatabase) {
        if std::mem::take(&mut self.mods_dirty) {
            let level = self.stats.get(&0x36).copied().unwrap_or(1);
            // (a wear spell's criteria read the stats as they show: twice round, for one that needs what another item gives)
            let own = (crate::requirements::CHARACTER, self.own);
            for _ in 0..2 {
                self.item_mods = crate::derived::modifiers_by(db, &self.worn, &self.perks, &self.nanos, &self.org_benefits, level, &*self, own);
            }
            self.mods_by_source = [crate::derived::worn_modifiers_by(db, &self.worn, level, &*self, own), crate::derived::perk_modifiers(db, &self.perks, level), crate::derived::nano_modifiers(db, &self.nanos, level), crate::derived::org_modifiers(db, &self.org_benefits, level)];
            self.stats_changed = true;
            // A running polymorph program turns the character into a creature.
            let id = |kind: u32, instance: u32| mao_formats::resource::Id { kind, instance };
            let morph = self.nanos.iter().find_map(|&n| {
                let data = db.get(id(0xfde85, n)).ok().flatten()?;
                let t = mao_formats::item::Item::parse(&data).filter(|t| t.stat(75) == Some(mao_formats::item::POLYMORPH_STRAIN))?;
                let _ = t;
                let creature = mao_formats::item::polymorph_template(&data)?;
                db.get(id(0xfde97, creature)).ok().flatten().map(|_| creature)
            });
            match morph {
                Some(creature) => self.morphs.insert(self.own, creature),
                None => self.morphs.remove(&self.own),
            };
            // A running vehicle program puts the character on its hoverboard or hoverbike.
            let vehicle = self.nanos.iter().copied().find(|&n| db.get(id(0xfde85, n)).ok().flatten().is_some_and(|d| mao_formats::item::is_vehicle_program(&d)));
            match vehicle {
                Some(nano) => self.riding.insert(self.own, nano),
                None => self.riding.remove(&self.own),
            };
            // (a running program with the fly spell 0xcf92, a hoverbike's: the client's own reading, beside the server's list)
            self.nano_flying = self.nanos.iter().any(|&n| db.get(id(0xfde85, n)).ok().flatten().is_some_and(|d| mao_formats::item::grants_flight(&d)));
            // A worn Yalmaha (or its program) turns the character into the craft, at the scale its list sets (the worn places
            // are those under the backpack's first, 64).
            let craft = self
                .worn
                .iter()
                .filter(|e| e.slot < 64)
                .find_map(|e| mao_formats::item::craft(&db.get(id(mao_formats::item::TEMPLATE, e.low_id)).ok().flatten()?, mao_formats::item::WEAR_EVENT))
                .or_else(|| self.nanos.iter().find_map(|&n| mao_formats::item::craft(&db.get(id(0xfde85, n)).ok().flatten()?, 0)));
            match craft {
                Some(craft) => self.crafts.insert(self.own, craft),
                None => self.crafts.remove(&self.own),
            };
            // The worn items' wear lists run on the client (the server sends no list for them): their temporary sets end
            // when the item comes off and begin when it goes on (`temp_stat`).
            let sets: BTreeMap<u32, i64> = self
                .worn
                .iter()
                .filter(|e| e.slot < 64)
                .filter_map(|e| db.get(id(mao_formats::item::TEMPLATE, e.low_id)).ok().flatten())
                .flat_map(|data| mao_formats::item::worn_sets(&data))
                .map(|(stat, value)| (stat, value as i64))
                .collect();
            let before = std::mem::replace(&mut self.worn_sets, sets.clone());
            for (&stat, value) in &before {
                if sets.get(&stat) != Some(value) {
                    self.temp_stat(stat, None);
                }
            }
            for (&stat, &value) in &sets {
                if before.get(&stat) != Some(&value) {
                    self.temp_stat(stat, Some(value));
                }
            }
        }
    }

    /// The number of a door from its id: `0xc0 | number << 16 | playfield` outdoors, and the ids of an instance's doors run on from
    /// the lowest one (the shop's seven are `0x10c1a5a5` to `0x10c1a5ab`, in the table's order).
    fn door_number(&self, id: u32) -> Option<u8> {
        if id >> 24 == 0xc0 {
            return Some((id >> 16) as u8);
        }
        // (a generated building has no table whose order the numbers must follow: its doors' ids are one block, which the
        // server announces in pieces as the character comes near, so a door is numbered by its id's last byte, the same
        // whichever others have come. Counted along the runs that had come, the Inferno dungeon of 2026-12-06 gave
        // 0x10cbb295 and 0x10cbb296 the numbers of 0x10cbb28b and 0x10cbb28c, the 293 and 294 between not yet told: the
        // way from the entry room into the hall had no door of its own, and could not be passed.)
        if self.in_generated {
            return self.door_ids.contains(&id).then_some(id as u8);
        }
        // (where the playfield message has the runs: the table record the id stands for, and that record's own number.
        // The org headquarters' four doors are the table's records 4, 7, 9 and 10 with the numbers 3, 2, 0 and 1: counted
        // along the run of ids, the server's word on the way out's door opened the auditorium's, 2026-11-15.)
        for &(kind, first, count, first_id) in &self.instance_runs {
            if kind == DOOR_TYPE && id >= first_id && id - first_id < count {
                if let Some(&n) = self.door_props.get(&(0xfe00_0000 | (first + (id - first_id)))) {
                    return Some(n);
                }
            }
        }
        // the run of consecutive ids this one is in
        let mut first = id;
        while first > 0 && self.door_ids.contains(&(first - 1)) {
            first -= 1;
        }
        self.door_ids.contains(&id).then(|| u8::try_from(id - first).ok()).flatten()
    }

    /// Makes each announced door a usable object at its place.
    fn register_doors(&mut self) {
        let ids: Vec<u32> = self.door_ids.iter().copied().collect();
        for id in ids {
            let Some((_, position)) = self.door_number(id).and_then(|n| self.door_slots.get(&n).copied()) else { continue };
            self.objects.insert(id, position);
            self.names.entry(id).or_insert_with(|| ("Door".to_string(), false));
        }
    }

    /// The server's word on a door (`DoorStatusUpdateIIR_t`'s apply, FUN_100a015a: open calls `DoorOpened`, closed
    /// `DoorClosed`): open stays open until the server says closed; closed ends what the server opened, not the few seconds
    /// a use of our own opened it for.
    fn door_status(&mut self, id: u32, open: bool, stays: bool) {
        let Some(n) = self.door_number(id) else { return };
        if stays {
            self.doors_stay.insert(n);
        }
        // (opened with nobody at it and not told to stay, the door's next frame shuts it again: FUN_1007ff44)
        if open && self.doors_stay.contains(&n) {
            self.doors_open.insert(n, Instant::now() + SERVER_OPEN);
        } else if !open && self.doors_open.get(&n).is_some_and(|until| *until > Instant::now() + DOOR_OPEN) {
            self.doors_open.remove(&n);
        }
    }

    /// A frame's doors: those the character's body touches are opened (FUN_1007fccc: the door's state machine,
    /// FUN_10080477 → FUN_10080319), a door held open so shuts on the first frame nobody touches it unless the server said it
    /// stays (`Door_t`'s frame FUN_1007ff44: there is no timer), and each door's change from shut to open or back noted for
    /// its animation (FUN_1008563d plays the mesh's animation forward from 0, FUN_10085684 back from its end; FUN_10088970
    /// steps it each frame). `own_sphere` is the character's body sphere.
    ///
    /// (FUN_10089f0a calls the touch only while its count of every other second divides by the door's stat 437. No door of
    /// the game has that stat, and read so a door would answer for its first two seconds alone: the test is left out.)
    fn tick_doors(&mut self, own: [f32; 3], own_sphere: (f32, f32)) {
        let now = Instant::now();
        let touching: Vec<u8> = self.door_slots.iter().filter(|(n, (_, at))| door_touched(own, own_sphere, *at, self.door_spheres.get(*n).copied().unwrap_or(NO_MESH_SPHERE))).map(|(n, _)| *n).collect();
        // (a locked door touched asks whether this character may pass, and opens for one who may: `door_may_pass`)
        let asked: Vec<u8> = touching.iter().copied().filter(|n| !self.approach_doors.contains(n)).collect();
        let mut passed: Vec<u8> = Vec::new();
        if !asked.is_empty() {
            let keys = self.keys_held();
            for n in asked {
                let door = self.door_stats.get(&n).copied().unwrap_or_default();
                if door_may_pass(door, true, &|key| keys.contains(&key), self.owned_inside) {
                    passed.push(n);
                }
            }
        }
        for &n in &touching {
            if self.approach_doors.contains(&n) || passed.contains(&n) {
                self.doors_open.insert(n, now + SERVER_OPEN);
                self.doors_touched.insert(n);
            }
        }
        let left: Vec<u8> = self.doors_touched.iter().copied().filter(|n| !touching.contains(n)).collect();
        for n in left {
            self.doors_touched.remove(&n);
            if !self.doors_stay.contains(&n) {
                self.doors_open.remove(&n);
            }
        }
        for &n in self.door_slots.keys() {
            let open = self.doors_open.get(&n).is_some_and(|until| *until > now);
            match self.door_motion.get(&n) {
                Some(&(was, _)) if was == open => {}
                None if !open => {}
                _ => {
                    self.door_motion.insert(n, (open, now));
                    // (for the log: a door that opens or shuts, which, and whether the character touched it; the tester's
                    // "dropped back to character select when a door opened" of 2026-11-21 left no trace of the door)
                    eprintln!("door {:#x} (number {n}) {} ({})", self.door_slots[&n].0, if open { "opens" } else { "shuts" }, if touching.contains(&n) { "touched" } else { "not touched" });
                    // (the door's sound at its place, before its animation: FUN_10080319, FUN_100803b4)
                    let id = self.door_sounds.get(&n).map_or(0, |pair| if open { pair.0 } else { pair.1 });
                    if id != 0 {
                        self.door_sounds_due.push((id, self.door_slots[&n].1));
                    }
                }
            }
        }
    }

    /// The resurrection shock counted down: every two seconds (the game clock's ping, by which the character's frame
    /// function FUN_1005b55d does it) 27 less, and at its end the line `Feedback_YouFeelOkAgain`.
    fn tick_shock(&mut self, now: Instant) {
        let shock = self.stats.get(&crate::derived::SHOCK).copied().unwrap_or(0);
        if shock <= 0 {
            self.shock_at = None;
            return;
        }
        let since = *self.shock_at.get_or_insert(now);
        if now.duration_since(since) < Duration::from_secs(2) {
            return;
        }
        self.shock_at = Some(since + Duration::from_secs(2));
        let left = crate::derived::shock_step(shock);
        self.stats.insert(crate::derived::SHOCK, left);
        self.stats_changed = true;
        if left == 0 {
            self.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, crate::feedback::plain("Feedback_YouFeelOkAgain")));
        }
    }

    /// The keys the character holds: stat 195 of every item of the inventory and of the bags whose contents are known
    /// (FUN_1004777e goes through the inventory and into the chests in it), each item's template's.
    fn keys_held(&mut self) -> Vec<u32> {
        let items = || self.worn.iter().chain(self.bags.values().flat_map(|b| b.entries.iter()));
        let print = items().fold(items().count() as u64, |sum, e| sum.wrapping_mul(31).wrapping_add(u64::from(e.low_id) << 8 | u64::from(e.slot & 0xff)));
        if self.held_keys.0 != print {
            let keys: Vec<u32> = items().filter_map(|e| item_template_stat(e.low_id, 195)).collect();
            self.held_keys = (print, keys);
        }
        self.held_keys.1.clone()
    }

    /// The doors among the drawn props, by the prop's key: the announced ones in their slots, and the table's own door
    /// props, whose slot an announced door may have taken (`door_props`).
    fn door_of(&self) -> BTreeMap<u32, u8> {
        let mut door_of: BTreeMap<u32, u8> = self.door_slots.iter().map(|(&n, s)| (s.0, n)).collect();
        for (&key, &n) in &self.door_props {
            door_of.entry(key).or_insert(n);
        }
        door_of
    }

    /// What `SimpleItem_t`'s `IsVisible` reads of a thing (`picking::item_visible`): the stats the server gave it over
    /// its template's. None of these has been seen in a capture; a thing without `OwnerInstance` is there for everyone.
    fn item_sight(&self, id: u32, template: Option<u32>) -> crate::picking::ItemSight {
        let stat = |s: u32| self.others_stats.get(&id).and_then(|m| m.get(&s)).copied().or_else(|| template.and_then(|t| template_stat(t, s)));
        // (no template has it: only the server's word is asked, and the templates are not read for the rest without it)
        let Some(owner) = self.others_stats.get(&id).and_then(|m| m.get(&433)).copied() else { return Default::default() };
        crate::picking::ItemSight { more_flags: stat(177), owner: Some(owner), clan: stat(5).unwrap_or(0), side: stat(33).unwrap_or(0), station_side: stat(668).unwrap_or(0) }
    }

    /// One's own side of that check. A battle station is a playfield from 0x111c to 0x1124 (`n3Playfield_t::
    /// IsBattleStation`, N3 0x1000c5fa).
    fn own_sight(&self) -> crate::picking::OwnSight {
        let stat = |s: u32| self.stats.get(&s).copied().unwrap_or(0);
        crate::picking::OwnSight { instance: i64::from(self.own), clan: stat(5), side: stat(33), station_side: stat(668), battle_station: (0x111c..0x1125).contains(&self.playfield) }
    }

    /// A door's animation time: from 0 shut to its length open, run on from its last change.
    fn door_time(&self, n: u8, length: f32) -> f32 {
        match self.door_motion.get(&n) {
            Some(&(true, since)) => since.elapsed().as_secs_f32().min(length),
            Some(&(false, since)) => (length - since.elapsed().as_secs_f32()).max(0.0),
            None => 0.0,
        }
    }

    /// Opens the door that was used, if the id is one.
    fn door_used(&mut self, id: u32) {
        if self.types.get(&id) == Some(&DOOR_TYPE) {
            if let Some(n) = self.door_number(id) {
                eprintln!("door {id:#x} ({n}) used");
                self.doors_open.insert(n, Instant::now() + DOOR_OPEN);
            }
        }
    }

    /// Takes the playfield's built-in props: the doors are also remembered by number.
    fn set_static_props(&mut self, props: Vec<(u32, (u32, [f32; 3], [f32; 4]), Option<u8>)>) {
        self.terminals.clear();
        self.item_dynels.clear();
        self.door_slots.clear();
        self.doors_open.clear();
        self.doors_touched.clear();
        self.doors_stay.clear();
        self.door_spheres.clear();
        self.door_motion.clear();
        self.door_props.clear();
        self.prop_textures.retain(|k, _| *k < 0xfe00_0000);
        self.prop_anim.retain(|k, _| *k < 0xfe00_0000);
        let mut spheres: std::collections::HashMap<u32, Option<(f32, f32)>> = Default::default();
        for (key, prop, door) in props {
            if let Some(n) = door {
                self.door_slots.insert(n, (key, prop.1));
                self.door_props.insert(key, n);
                if let Some(sphere) = *spheres.entry(prop.0).or_insert_with(|| door_sphere(prop.0)) {
                    self.door_spheres.insert(n, sphere);
                }
            }
            self.props.insert(key, prop);
        }
        self.register_doors();
    }

    /// What a use of `(kind, id)` opens on the client's side (`client_window`), for the playfield's own terminals: the market's
    /// page, the mail window.
    fn opened_by_use(&mut self, db: &ResourceDatabase, kind: u32, id: u32) {
        let Some(template) = self.table.iter().find(|d| d.0 == kind && d.1 == id).map(|d| d.3) else { return };
        match crate::client_window(db, template) {
            Some(0) => {
                let ticket = mao_net::session::last_ticket();
                let stats = &self.stats;
                let headers = crate::browser::headers(self.own, ticket.as_ref(), self.server_id, &|s| stats.get(&s).copied().unwrap_or(0));
                self.browser = Some(crate::browser::Request { mode: crate::browser::Mode::Market, headers });
            }
            Some(8) => self.open_windows.push("mail"),
            // (the battlestation's signup terminal: kind 3 has no test of the character in FUN_1002e2fe. Kinds 4, 5
            // and 7, the laser target, the airstrike and the vehicles, are for a character whose stat 389 has bit
            // 0x20.)
            Some(3) => self.open_windows.push("signup"),
            Some(4) if self.stats.get(&389).copied().unwrap_or(0) & 0x20 != 0 => self.open_windows.push("laser"),
            Some(5) if self.stats.get(&389).copied().unwrap_or(0) & 0x20 != 0 => self.open_windows.push("airstrike"),
            Some(7) if self.stats.get(&389).copied().unwrap_or(0) & 0x20 != 0 => self.open_windows.push("vehicles"),
            _ => {}
        }
    }

    /// Where an entity or usable object is.
    fn position_of(&self, id: u32) -> Option<[f32; 3]> {
        self.entities.get(&id).map(|e| e.0).or_else(|| self.objects.get(&id).copied())
    }

    /// Takes a list of (stat, value) pairs of a parsed message into the character's stats.
    fn read_stats(&mut self, list: Option<&mao_net::schema::Value>) {
        let Some(mao_net::schema::Value::List(items)) = list else { return };
        for item in items {
            if let (Some(s), Some(v)) = (item.get("Item1").and_then(mao_net::schema::Value::as_int), item.get("Item2").and_then(mao_net::schema::Value::as_int)) {
                if std::env::var_os("MAO_STATS").is_some() && matches!(s, 1 | 11 | 27 | 214 | 221) {
                    eprintln!("stat {s} = {v} (was {:?})", self.stats.get(&(s as u32)));
                }
                // (what the server says of the body's template and scale, for the log: a craft's list sets both on the client)
                if matches!(s, 359 | 360) && self.stats.get(&(s as u32)) != Some(&v) {
                    eprintln!("own stat {s} from the server: {v} (was {:?}, kept {:?})", self.stats.get(&(s as u32)), self.saved_stats.get(&(s as u32)));
                }
                // (in a mech, the setter FUN_1005a3b1 writes every stat but those the character keeps into the mech's
                // stats; stat 662 set to 0 drops them first)
                let (own, s) = (self.own, s as u32);
                if s == MECH_STAT && v == 0 && self.mechs.remove(&own).is_some() {
                    eprintln!("mech: left (stat 662 set to 0)");
                    self.sync_own_mech();
                }
                if let Some(mech) = self.mechs.get_mut(&own).filter(|_| !mech_keeps(s)) {
                    mech.insert(s, v);
                    self.mech_saved.entry(s).or_insert(self.stats.get(&s).copied());
                }
                if self.stats.insert(s, v) != Some(v) {
                    self.stats_changed = true;
                }
            }
        }
    }

    /// `MechInfoIIR_t` (0x58574239; reader FUN_10075557, handler FUN_10075646) for a player character (FUN_1005937d asks
    /// for type 50000): stat 662 (`MECH_STAT`) is set to the mech's number on the character itself (a number of 0 drops
    /// the mech's stats, the setter FUN_1005a3b1), the mech's stats are taken into those it has (FUN_100590b8, through
    /// `StatHolder_t` FUN_1002e519, which passes over unset values) or dropped when the message has none, and the body is
    /// then the mech's `MonsterData` (`mech_body`). Not ported: the weapon the message names, which FUN_10068ad0 puts in
    /// the right hand, and for one's own mech the action 0x12 it runs (FUN_10042fc9) and the skills window it closes.
    fn mech_info(&mut self, (kind, id): (u32, u32), info: MechInfo) {
        if kind != 50000 {
            return;
        }
        let number = info.number as i64;
        if id == self.own {
            if self.stats.insert(MECH_STAT, number) != Some(number) {
                self.stats_changed = true;
            }
        } else {
            self.others_stats.entry(id).or_default().insert(MECH_STAT, number);
        }
        if number == 0 {
            self.mechs.remove(&id);
        }
        match info.stats {
            Some(list) => {
                let set = self.mechs.entry(id).or_default();
                set.extend(list.into_iter().filter(|&(_, v)| v != STAT_UNSET));
            }
            None => {
                self.mechs.remove(&id);
            }
        }
        if id == self.own {
            self.sync_own_mech();
            self.mech_run |= number != 0;
        }
        let mech = self.mechs.get(&id);
        let shown = |s: u32| mech.and_then(|m| m.get(&s)).copied();
        eprintln!(
            "mech: {} {} number {} ({} stats; MonsterData {:?}, Scale {:?}, RunSpeed {:?}, health {:?} of {:?}; weapon {:x}:{:x})",
            if id == self.own { "own" } else { "character" },
            id,
            info.number,
            mech.map_or(0, BTreeMap::len),
            shown(359),
            shown(360),
            shown(156),
            shown(27),
            shown(1),
            info.weapon.0,
            info.weapon.1
        );
    }

    /// One's own stats after the mech changed: in a mech they show the mech's stats but for those the character keeps
    /// (one's own values put aside in `mech_saved` the first time), out of one they get their own values back.
    fn sync_own_mech(&mut self) {
        let own = self.own;
        match self.mechs.get(&own) {
            Some(mech) => {
                for (&s, &v) in mech.iter().filter(|(s, _)| !mech_keeps(**s)) {
                    let old = self.stats.insert(s, v);
                    self.mech_saved.entry(s).or_insert(old);
                }
            }
            None => {
                for (s, old) in std::mem::take(&mut self.mech_saved) {
                    match old {
                        Some(v) => self.stats.insert(s, v),
                        None => self.stats.remove(&s),
                    };
                }
            }
        }
        self.stats_changed = true;
    }

    /// The body a character in a mech is drawn as: the mech's `MonsterData` (359) at its `Scale` (360, at least 20 as the
    /// setter keeps it), as FUN_100590b8 takes it through the stat getter and FUN_10052686 sets it; none while the
    /// mech's `MonsterData` is 0.
    fn mech_body(&self, id: u32) -> Option<(u32, u32)> {
        let mech = self.mechs.get(&id)?;
        let template = mech.get(&359).copied().filter(|&t| t > 0)?;
        Some((template as u32, mech.get(&360).copied().unwrap_or(100).max(20) as u32))
    }

    /// The stats one's own movement is worked out from ([`moving_stats`]), with a mech's in their place while one sits in
    /// one: the getter FUN_10059399 hands `RunSpeed` (0x9c), the greatest health (1) and the health (0x1b) to the mech's
    /// stats, which have no modifiers to add (mode 3 is the plain value there). A stat the mech does not hold stays the
    /// character's (the original would read `STAT_UNSET`).
    fn own_moving_stats(&self) -> BTreeMap<u32, i64> {
        let mut stats = moving_stats(&self.stats, &self.item_mods);
        if let Some(mech) = self.mechs.get(&self.own) {
            for (stat, value) in stats.iter_mut() {
                if let Some(&v) = mech.get(stat) {
                    *value = v;
                }
            }
        }
        stats
    }

    fn add(&mut self, frame: &frame::Frame) {
        if frame.kind == frame::N3 {
            self.server_id = frame.source;
        }
        let Some(m) = Message::parse(frame) else { return };
        // (MAO_COMBAT_LOG: the fight's messages as they come)
        if std::env::var_os("MAO_COMBAT_LOG").is_some() && matches!(m.kind, 0x28494070 | 0x46002f16 | 0x4a41203e | 0x5c654b28 | 0x206b4b73 | 0x50544d19 | 0x1d3c0f1c | 0x754f1115 | 0x51492120) || (m.kind == 0x5e477770 && m.data.get(4) == Some(&0x63)) {
            if std::env::var_os("MAO_COMBAT_LOG").is_some() {
                let name = mao_net::schema::Schema::global().n3_name(m.kind).unwrap_or("?");
                eprintln!("combat: server {name} ({:#x}) from ({:x},{:x}) {} bytes", m.kind, m.identity.0, m.identity.1, m.data.len());
            }
        }
        *self.kinds.entry(m.kind).or_default() += 1;
        // (a message has one kind and each method called below takes the kinds it knows: the order of two methods is of
        // account only where both take the same kind, within a file or between two)
        self.add_arrival(&m);
        self.add_items(&m);
        self.add_things(&m);
        self.add_land(&m);
        self.add_fight(&m);
        self.add_nanos(&m);
        self.add_people(&m);
        self.add_character_actions(&m);
        self.add_said(&m);
        self.add_doors(&m);
        self.add_battlestation(&m);
        self.add_orders(&m);
        if m.identity.0 != 0 {
            self.types.entry(m.identity.1).or_insert(m.identity.0);
        }
        self.add_organizations(&m);
        self.add_entities(&m);
    }

    /// Whether another character's movement plays the run animations rather than the walk ones: by its movement mode
    /// where that is known (`walk_modes`, as FUN_1006c370 picks), else by its measured speed (over 2.2: walking is 1.5
    /// a second, running from 3 backwards or 5).
    fn runs(&self, id: u32, speed: f32) -> bool {
        match self.walk_modes.get(&id) {
            Some(&walking) => !walking,
            None => speed > 2.2,
        }
    }

    /// The casting animation a character plays now (`CastAnimation::at`), or its social action (`socials`), as the body's
    /// social: its name, when it began and whether it loops. (`move_others` forgets the finished casts.)
    fn social_now(&self, id: u32) -> Option<(&'static str, Instant, bool)> {
        self.casting.get(&id).and_then(|c| c.at(Instant::now())).or_else(|| self.socials.get(&id).map(|&(name, began)| (name, began, false)))
    }

    /// Moves the other characters on between their movement messages for `dt` seconds, as their vehicles do in the
    /// original (`OtherMove`): along their facing at their speed, turned at their turn rate during a key turn, the height
    /// following the tile-map's ground (`ground`, at x and z) where there is one; and eases where each is drawn towards
    /// its place (`reconcile`). The creatures the server walks (`paths`) and the dead are left to their own.
    fn move_others(&mut self, dt: f32, ground: &dyn Fn(f32, f32) -> Option<f32>) {
        let now = Instant::now();
        let own = self.own;
        let entities = &self.entities;
        self.others_move.retain(|id, _| *id != own && entities.contains_key(id));
        self.drawn.retain(|id, _| *id != own && entities.contains_key(id));
        // (and the casts whose animations are over)
        self.casting.retain(|_, c| c.at(now).is_some());
        let ids: Vec<u32> = self.others_move.keys().copied().collect();
        for id in ids {
            let m = self.others_move[&id];
            if self.dead.contains_key(&id) || self.paths.contains_key(&id) {
                continue;
            }
            let stats = self.others_stats.get(&id).cloned().unwrap_or_default();
            if m.turn != 0 {
                let q = self.rotations.get(&id).copied().unwrap_or([0.0, 0.0, 0.0, 1.0]);
                let heading = 2.0 * q[1].atan2(q[3]) + m.turn as f32 * turn_rate(&stats, m.moving()) * dt;
                self.rotations.insert(id, [0.0, (heading * 0.5).sin(), 0.0, (heading * 0.5).cos()]);
            }
            if !m.moving() {
                continue;
            }
            // (the speeds: walking 1.5; swimming the swim's; running by its `RunSpeed` as one's own, told by a `Stat` or the
            // announcement, else the speed its messages were apart at, else a `RunSpeed` of 0's 5 forward and 3 back)
            let told = stats.get(&156).copied().or_else(|| self.infos.get(&id).and_then(|i| i.run_speed).map(i64::from));
            let health = self.health.get(&id).copied();
            let speed_stats = BTreeMap::from([(156, told.unwrap_or(0)), (27, health.map_or(0, |h| h.0)), (1, health.map_or(0, |h| h.1))]);
            let (forward, back) = if self.walk_modes.get(&id).copied().unwrap_or(false) {
                (WALK_SPEED, WALK_SPEED)
            } else if self.swimming.contains(&id) {
                let s = swim_speed(&speed_stats);
                (s, s)
            } else {
                match (told, m.measured) {
                    (None, Some(v)) => (v.clamp(1.5, 13.0), v.clamp(1.05, 9.1)),
                    _ => movement_speeds(&speed_stats),
                }
            };
            let q = self.rotations.get(&id).copied().unwrap_or([0.0, 0.0, 0.0, 1.0]);
            let heading = 2.0 * q[1].atan2(q[3]);
            let [sx, sz] = m.step(heading, forward, back, dt);
            if let Some(e) = self.entities.get_mut(&id) {
                let at = e.0;
                let to = [at[0] + sx, at[1], at[2] + sz];
                let rise = match (ground(at[0], at[2]), ground(to[0], to[2])) {
                    (Some(a), Some(b)) => b - a,
                    _ => 0.0,
                };
                e.0 = [to[0], at[1] + rise, to[2]];
            }
            self.last_move.insert(id, now);
            self.speeds.insert(id, if m.walk < 0 { back } else { forward });
            self.backing.insert(id, m.walk < 0);
        }
        let drawn: Vec<(u32, [f32; 3])> = self.drawn.iter().map(|(&id, &d)| (id, d)).collect();
        for (id, d) in drawn {
            match self.entities.get(&id).and_then(|e| reconcile(d, e.0, dt)) {
                Some(next) => {
                    self.drawn.insert(id, next);
                }
                None => {
                    self.drawn.remove(&id);
                }
            }
        }
    }

    /// Whether another character shows its movement animations: by its movement messages once it has sent one (moving
    /// from a start to its stop), else (the creatures the server walks, a character not yet heard moving) while its place
    /// changed within the last `within`.
    fn shows_moving(&self, id: u32, within: Duration) -> bool {
        match self.others_move.get(&id) {
            Some(m) if !self.paths.contains_key(&id) => m.moving(),
            _ => self.last_move.get(&id).is_some_and(|t| t.elapsed() < within),
        }
    }

    /// Where another character is drawn: its place, or the reconcile point while it catches up with it (`reconcile`).
    fn drawn_place(&self, id: u32, at: [f32; 3]) -> [f32; 3] {
        self.drawn.get(&id).copied().unwrap_or(at)
    }

    /// Where what is drawn over a character goes (its name tag, its floating texts, the effects started on it): where its
    /// body is drawn ([`World::drawn_place`]), else an object's place. (The tags read the raw place while the body eased
    /// to it, so a pet that follows, its place told often, had its tag shaking about its body.)
    fn shown_place(&self, id: u32) -> Option<[f32; 3]> {
        self.position_of(id).map(|p| self.drawn_place(id, p))
    }

    /// Walks the characters the server set on a path or after a target (`paths`) for `dt` seconds; `own` is one's own
    /// place, `ground` the playfield's.
    ///
    /// A creature goes by its places in their order, each dropped once it is within [`WAYPOINT_NEAR`] of it on the flat,
    /// and stands when none is left (FUN_10070776(0)); its height is the ground's under it, as its vehicle's is
    /// (`Vehicle_t::Run` settles every step on the surface), not the places' own, which are about a metre over the
    /// ground. Where no ground is known the height stays. (The original's vehicle also falls through the air and is
    /// stopped by walls; here the creature is set straight on the surface under it and goes where it is sent.)
    fn walk_paths(&mut self, dt: f32, own: [f32; 3], ground: &Footing) {
        // (a path's first place: the creature on the ground under it, FUN_1007034b's `SetRelPosIgnoreCollision`)
        for id in std::mem::take(&mut self.to_ground) {
            if let Some(e) = self.entities.get_mut(&id)
                && let Some(h) = (ground.below)(e.0, PATH_DROP)
            {
                e.0[1] = h;
            }
        }
        let ids: Vec<u32> = self.paths.keys().copied().collect();
        for id in ids {
            if self.dead.contains_key(&id) {
                self.paths.remove(&id);
                continue;
            }
            let Some(at) = self.entities.get(&id).map(|e| e.0) else {
                self.paths.remove(&id);
                continue;
            };
            // (the places already reached go first: FUN_10070776's loop)
            if let Some(Route::Waypoints(points)) = self.paths.get_mut(&id) {
                let reached = points.iter().take_while(|p| (p[0] - at[0]).powi(2) + (p[2] - at[2]).powi(2) < WAYPOINT_NEAR * WAYPOINT_NEAR).count();
                points.drain(..reached);
            }
            let (goal, chased) = match &self.paths[&id] {
                Route::Waypoints(points) => match points.first() {
                    Some(p) => (*p, false),
                    None => {
                        self.paths.remove(&id);
                        continue;
                    }
                },
                Route::Chase(t) => match if *t == self.own { Some(own) } else { self.entities.get(t).map(|e| e.0) } {
                    // (FUN_100706ce: the goal is the target's place less [`CHASE_NEAR`] along the way to it, or its own place
                    // when nearer than that)
                    Some(p) => {
                        let d = [p[0] - at[0], p[1] - at[1], p[2] - at[2]];
                        let length = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
                        if length * length > CHASE_NEAR * CHASE_NEAR {
                            let k = (length - CHASE_NEAR) / length;
                            ([at[0] + d[0] * k, at[1] + d[1] * k, at[2] + d[2] * k], true)
                        } else {
                            (at, true)
                        }
                    }
                    None => {
                        self.paths.remove(&id);
                        continue;
                    }
                },
            };
            let (dx, dz) = (goal[0] - at[0], goal[2] - at[2]);
            let left = (dx * dx + dz * dz).sqrt();
            if left <= 0.0 {
                continue;
            }
            // (a walk is 1.5 a second. A run is the creature's own run speed by the characters' rule, FUN_1006f9eb:
            // `RunSpeed / 275 + 5` within 1.5 and 13: its `RunSpeed` as a `Stat` last set it, else as its announcement
            // gave it, else 0 (a message cut short; 5 a second). Until 2026-11-19 an unknown one took the speed two paths in
            // a row showed, the client's own.)
            // (the run's `RunSpeed` falls off below 15% health as a player's does, FUN_1006f2fc: the health as the
            // announcement and the info packets tell it)
            let speed = if self.path_runs.contains(&id) {
                let health = self.health.get(&id).copied();
                let told = self.others_stats.get(&id).and_then(|m| m.get(&156)).map(|&v| v.clamp(0, u16::MAX as i64) as u16);
                creature_run_speed(told.or_else(|| self.infos.get(&id).and_then(|i| i.run_speed)).unwrap_or(0), health)
            } else {
                PATH_SPEED
            };
            let step = (speed * dt).min(left);
            let (x, z) = (at[0] + dx / left * step, at[2] + dz / left * step);
            // (the height: the ground's; with none known a creature keeps its own, and a player after its target
            // comes to the target's by the way gone, as before)
            let y = (ground.under)([x, at[1], z]).unwrap_or(if chased { at[1] + (goal[1] - at[1]) * (step / left) } else { at[1] });
            let to = [x, y, z];
            if let Some(e) = self.entities.get_mut(&id) {
                e.0 = to;
            }
            self.last_move.insert(id, Instant::now());
            self.speeds.insert(id, speed);
            self.backing.insert(id, false);
            // (it faces the way it goes, fighting or not. Until 2026-11-24 a creature that was fighting kept the facing it
            // had: one sent after its target came up to it sideways or backwards, and with the server sending it on
            // again every little while it never stood long enough for the fight's own turn, `Facing`, which waits for
            // it to stand: the user's mini bulls that did not turn towards them. By this client's own reading; the
            // original's steering of a followed path was not read for it.)
            let heading = dx.atan2(dz);
            self.rotations.insert(id, [0.0, (heading * 0.5).sin(), 0.0, (heading * 0.5).cos()]);
        }
    }

    /// The swing of a character drawn as another body (a polymorph's creature, a mech): its attack's, with no weapon
    /// item named, so that the body swings as its kind does with none (`creature_parts`' template 0: 0x40a, the
    /// action the original's FUN_1006a782 takes when FUN_10067ee9 says the body has no weapon attachment points).
    /// Until 2026-12-22 such a character was given no swing: polymorphed, it hit and shot standing still, and no round
    /// left it, the round waiting on the swing's note.
    fn body_swing(&self, id: u32) -> Option<(u32, u32, Instant, u32, u32)> {
        self.swings.get(&id).map(|&(slot, began, pick, class)| (0, slot, began, pick, class))
    }

    /// The action a character's body holds: its death's, else lying down's while sleeping (0xed `sleep-ground`, FUN_1006ec48)
    /// or lounging (0xef `lounging`, FUN_1006edf2), else sitting down's (0xd5) while seated.
    fn held_action(&self, id: u32) -> Option<u32> {
        let resting = |w| match w {
            0xf => Some(0xed),
            0x10 => Some(0xef),
            _ => None,
        };
        self.dead.get(&id).map(|d| d.0).or_else(|| self.resting.get(&id).copied().and_then(resting)).or_else(|| self.seated.contains(&id).then_some(0xd5)).or_else(|| self.grounded.contains(&id).then_some(0xd7))
    }

    /// A character stands up: no longer seated, nor sleeping or lounging.
    fn stand_up(&mut self, id: u32) {
        self.seated.remove(&id);
        self.resting.remove(&id);
        self.grounded.remove(&id);
        if id == self.own {
            self.own_crawling = false;
            self.own_woke = false;
        }
    }

    /// An item the server moved out of a container to the character with no place named (0x6f), as Gamecode's
    /// FUN_1004ac4b takes it in: one that stacks (its `Can` flags, stat 30, have 0x200 and not 0x1000000) joins the stack
    /// of the same item in the backpack when there is one and the two together are no more than 50000; else it takes
    /// the backpack's first free place; and with none it is not taken in at all. The last cannot happen while the
    /// client's list is the server's (the server had room, or it would not have moved the item): it is said in the log
    /// with the list, to find the entry that is one too many (the user's loot of 2026-11-15 went missing this way).
    fn take_in(&mut self, entry: inventory::Entry) -> Option<u32> {
        // (the answer to a take: the place it held is the item's now, or not needed when it joined a stack)
        if !self.places_held.is_empty() {
            self.places_held.remove(0);
        }
        let can = template_stat(entry.low_id, 30).unwrap_or(0);
        if can & 0x200 != 0 && can & 0x100_0000 == 0 {
            let stack = self
                .worn
                .iter_mut()
                .filter(|e| e.slot >= inventory::BACKPACK_FIRST && (e.low_id, e.high_id, e.quality) == (entry.low_id, entry.high_id, entry.quality) && e.container == (0, 0))
                .min_by_key(|e| e.slot);
            if let Some(stack) = stack.filter(|s| s.count as u32 + entry.count as u32 <= 50000) {
                stack.count += entry.count;
                self.inventory = Some(self.worn.clone());
                return None;
            }
        }
        let room = (inventory::BACKPACK_FIRST..inventory::BACKPACK_FIRST + crate::gear::PACK_SLOTS).any(|s| !self.worn.iter().any(|e| e.slot == s));
        if !room {
            eprintln!("items: no free place for item {} (QL {}) the server moved in; the backpack as the client has it: {:?}", entry.low_id, entry.quality, self.worn.iter().filter(|e| e.slot >= inventory::BACKPACK_FIRST).map(|e| (e.slot, e.low_id, e.quality, e.count)).collect::<Vec<_>>());
        }
        self.add_to_backpack(entry)
    }

    /// The stats the client keeps of the weapons in hand, which the server never sends: EquippedWeapons (274) and, for
    /// the right hand, stat 690. Gamecode FUN_1006a61a sets both at every change of a weapons-page place: 1 when the
    /// page's place 0 holds something, with the kinds of weapon ([`template_weapon_flags`], each `WeaponItem_t`'s word at
    /// +0x1f0) of the right hand (place 6) and, for 274, the left hand (place 8). Until 2026-11-29 the client judged
    /// 274 as 0, and a Fixer's Cluster or Homing Permorpha Bullets (use: EquippedWeapons has 16, an SMG in hand) were
    /// refused with `Feedback_UnableToPerformThisAction`. The original's capture (`docs/stat_compare.json`) has it set
    /// with no server message for it.
    fn weapons_stat(&self, stat: u32) -> Option<i64> {
        if stat != 274 && stat != 690 {
            return None;
        }
        let at = |place: u32| self.worn.iter().find(|e| e.slot == place);
        let flags = |place: u32| at(place).map_or(0, |e| template_weapon_flags(e.low_id));
        let mut value = u32::from(at(0).is_some()) | flags(6);
        if stat == 274 {
            value |= flags(8);
        }
        Some(i64::from(value))
    }

    /// One's own character's `WaitState` (stat 430), which the original keeps on the client itself: its movement
    /// controller writes the stat at each change of posture and the server's value is only where it starts (0 in
    /// every world entry of the captures). 2 sitting on the ground (`SwitchToSit`, FUN_1006e807, and a full update
    /// in the sit mode 8, FUN_1006d6df), 0 again standing up (`LeaveSit`, FUN_1006e8bb); 0xe crawling (FUN_1006eb8f)
    /// and 0 leaving it (FUN_1006eb2c); 0xf sleeping (FUN_1006ec48) and 0x10 lounging (FUN_1006edf2). Sitting up from
    /// lounging gives 2 (`LeaveLoungeMode`, FUN_1006ee92) but sitting up from sleeping gives 0 (`LeaveSleepMode`,
    /// FUN_1006ece8), though both end sitting on the ground: kept as the original has it (`own_woke`;
    /// `docs/ORIGINAL_CODE_QUESTIONS.md`, 17).
    ///
    /// The requirements ask it: a Health and Nano Recharger's use wants the character sitting (430 is 2), and says
    /// `Feedback_TargetMustBeSitting` when it is not. Until 2026-12-20 the client judged the server's 0, and a
    /// recharger was refused whenever its list was judged to the end.
    fn own_wait_state(&self) -> i64 {
        if self.own_crawling {
            0xe
        } else if let Some(&rest) = self.resting.get(&self.own) {
            i64::from(rest)
        } else if !self.own_woke && (self.seated.contains(&self.own) || self.grounded.contains(&self.own)) {
            2
        } else {
            0
        }
    }

    /// A stat of one's own character the original keeps itself, whatever the server sent: the weapons in hand
    /// ([`World::weapons_stat`]) and the posture ([`World::own_wait_state`]).
    fn kept_stat(&self, stat: u32) -> Option<i64> {
        self.weapons_stat(stat).or_else(|| (stat == 430).then(|| self.own_wait_state()))
    }

    /// Whether one more item may be taken into the inventory, and if so a free place held for it until the server
    /// answers ([`World::take_in`]) or [`PLACE_HELD_FOR`] has gone by. `N3Msg_MoveItemToInventory` (Gamecode 0x10027bac)
    /// refuses with `Feedback_InventoryFull` when no place from 0x40 on is free (FUN_1002a371(0x40) is -1), and when it
    /// lets the take go it moves the item into the client's own inventory at once (FUN_100153b3) before telling the
    /// server, so the next click already finds that place taken. This client moves it only on the server's answer;
    /// until 2026-11-29 every click before that answer saw the same free place, and quick clicks (or auto loot) on a
    /// corpse took more items than there was room for.
    fn hold_place(&mut self) -> bool {
        self.places_held.retain(|at| at.elapsed() < PLACE_HELD_FOR);
        let free = (inventory::BACKPACK_FIRST..inventory::BACKPACK_FIRST + crate::gear::PACK_SLOTS).filter(|s| !self.worn.iter().any(|e| e.slot == *s)).count();
        if free <= self.places_held.len() {
            return false;
        }
        self.places_held.push(Instant::now());
        true
    }

    /// Whether the item at `place` of the own backpack of `handle` may be asked into the own backpack `into`: the item
    /// is there, and `into` is another backpack whose list is here (`N3Msg_ContainerAddItem`, Gamecode 0x10028433, does
    /// nothing for a container whose list it has not got). Whether the backpack has room is the server's to say.
    fn may_cross(&self, handle: u32, place: u32, into: (u32, u32)) -> bool {
        self.bags.iter().any(|(key, bag)| bag.handle == handle && *key != into && bag.entries.iter().any(|e| e.slot == place)) && self.bags.contains_key(&into)
    }

    /// Why a special attack, Reload or Search is not carried out, as the original refuses it before anything is sent:
    /// `Some(Some(line))` with the game's line, `Some(None)` silently, `None` when it may go.
    /// `N3Msg_PerformSpecialAction` (FUN_100427d6, FUN_10042fc9): an action that is not in the character's list says
    /// `Feedback_ActionIsNotAvailable`. Search (FUN_1003fc96) and the attacks (`N3Msg_SecondarySpecialAttack`,
    /// 0x100281fc) give the wait line while the server has their skill locked. An attack needs a target (none:
    /// nothing is said), which is not oneself, not dead, and the attacker not swimming (FUN_10069a9f).
    /// After the lock, the held weapons are asked (0x100281fc's sixth step): with a weapon in a hand (places 6 and
    /// 8), one of them has to have the special's "can" bit (`actions::weapon_lets`: Brawl and Dimach want a weapon
    /// that allows them, which a pistol does not), else `Feedback_SpecialAttackIsUnavailable`; with no weapon in
    /// either hand nothing is asked.
    /// Then the range (FUN_10068c44 and FUN_10067f0a): a weapon in a hand that has the bit must reach the target, else
    /// `Feedback_TargetIsOutsideSpecialAttackRange` (and with no weapon left that may, the line above as well); then the
    /// special's own item, the one the server listed it with (`special_items`: Brawl's reaches 3 m, Dimach's 10 m), must
    /// reach it too (`special_reaches`). Last the line of sight (FUN_10058e4f): from the attacker to the target, each
    /// 1.6 above its place (0x10158454), `n3Playfield_t::LineOfSight` must see (`sight`), else `Feedback_NoLineOfSight`; a
    /// target the client has no place for fails it too, as a target with no dynel does there. Before all of the attack's
    /// checks, the character's byte +0x21d (`spelllist::Control`: feared, or held by the spell 0xcff0) refuses silently.
    /// (The line of sight's skip, both dynels' byte +0x21c set outside a dungeon, never happens here: +0x21c is the NPC byte,
    /// FUN_10058932 and FUN_1007803b, and the attacker is one's own player character.)
    /// The "queue of specials not yet swung" the notes named was not found: the check there (FUN_1002a027 on the weapon
    /// holder's +0x84) is of something the reload sets, and refuses without a word.
    /// The lines a refusal says, in order: none for one that says nothing.
    /// What is left of a skill's lock, in seconds; none when it is not locked (the character's lock list, Gamecode
    /// FUN_1006414f).
    fn skill_lock_left(&self, stat: u32) -> Option<f32> {
        self.special_locks.get(&stat).map(|until| until.saturating_duration_since(Instant::now()).as_secs_f32()).filter(|left| *left > 0.0)
    }

    /// What is left of the lock a perk action's use started (`actions::perk_lock` names it), in seconds.
    fn perk_lock_left(&self, template: u32) -> Option<f32> {
        let lock = crate::actions::perk_lock(ITEM_DB.get()?, template)?;
        self.perk_locks.get(&lock).map(|l| l.0.saturating_duration_since(Instant::now()).as_secs_f32()).filter(|left| *left > 0.0)
    }

    /// The name of the perk action a lock is of: the first of the character's whose lock spell names it. (The
    /// original names the perk its perk table has for the lock's number, FUN_10053bb2; that table was not read.)
    fn perk_of_lock(&self, lock: u32) -> Option<String> {
        let db = ITEM_DB.get()?;
        let template = self.perk_actions.iter().map(|p| p.0).find(|&t| crate::actions::perk_lock(db, t) == Some(lock))?;
        template_name(template)
    }

    /// The daily rewards' claims are held back while the lock they start runs (`N3Msg_RequestClaims` 0x1001db10 and
    /// `N3Msg_RequestClaimsDBCheck` 0x1001dbd8: the lock of stat 0x8c, which the server starts at each claim, 60 s,
    /// and at each check, 120 s): the wait line that names nothing, and nothing is sent.
    fn claims_refusal(&self) -> Option<String> {
        self.skill_lock_left(0x8c).map(crate::feedback::unable_to_perform_plain)
    }

    /// Whether a character is in the own team's list (FUN_10065d65) or, in a raid, in any of the raid's lists
    /// (FUN_10065dab).
    fn team_mate(id: u32) -> bool {
        crate::team::with(|t| t.members.iter().any(|m| m.id == id) || (t.raid.is_some() && t.others.iter().flatten().any(|m| m.id == id)))
    }

    /// What the pointer over a thing shows it to be (`picking::Class`), from what GUI.dll's
    /// `InputConfig_t::CheckObjectUnderMouse` (0x1001a33f) reads: a character's stats 0, 224, 6 and 33 and whether it is an
    /// NPC; a thing's `Can` (stat 30), here its template's (`template`: a table dynel's, else an announced item's).
    fn pointer_class(&self, kind: u32, id: u32, template: Option<u32>) -> crate::picking::Class {
        use crate::picking::Class;
        if kind == 0 || kind == 0x9c52 || kind == 0x9c47 {
            return Class::Nothing;
        }
        if kind == n3::CHARACTER {
            if id == self.own {
                return Class::Own;
            }
            let stat = |s: u32| self.others_stats.get(&id).and_then(|m| m.get(&s)).copied();
            let state = stat(224).filter(|&v| v != 1_234_567_890);
            if self.names.get(&id).is_some_and(|n| !n.1) {
                return Class::Npc { friendly: state.is_some_and(|f| f & 0x2000_0000 != 0), talks: stat(0).is_some_and(|f| (f >> 22) & 3 == 2) };
            }
            // (`N3Msg_HasVulnerableFightMode`, Gamecode 0x10017052: one's own fight mode, 2 by side, 3 by organization (stat
            // 5, the other's not 0), 4 anyone)
            let side = stat(33).or_else(|| self.infos.get(&id).map(|i| i64::from(i.side)));
            let own_side = self.stats.get(&33).copied();
            let vulnerable = state.is_some_and(|f| f & 0x400_0001 != 0)
                || match self.fight_mode(self.own) {
                    2 => side.is_some() && own_side.is_some() && side != own_side,
                    3 => stat(5).is_some_and(|o| o != 0) && self.stats.get(&5).copied() != stat(5),
                    4 => true,
                    _ => false,
                };
            return Class::Player { mate: Self::team_mate(id), same_side: side.is_some() && side == own_side, vulnerable };
        }
        Class::Thing { can: template.or_else(|| self.item_dynels.get(&id).map(|d| d.1)).and_then(template_can) }
    }

    /// FUN_10069a9f's `SimpleItem_t` branch for an item standing in the world: whether its flags have 0x10000000 (else it
    /// cannot be attacked), and, with them, the lines its requirements for action 11 tell when they are not met
    /// (FUN_100816f6, told as the evaluator tells them). `None` when the target is no such item.
    fn item_attack(&self, t: u32) -> Option<(bool, Option<Vec<String>>)> {
        let &(flags, template) = self.item_dynels.get(&t)?;
        if flags & 0x1000_0000 == 0 {
            return Some((false, None));
        }
        let Some(db) = ITEM_DB.get() else { return Some((true, None)) };
        let quality = template_stat(template, 54).unwrap_or(1).max(1) as u32;
        let entry = inventory::Entry { slot: 0, flags: 0, count: 1, container: (0xc73d, t), low_id: template, high_id: template, quality, extra: 0 };
        let Some(action) = crate::derived::actions(db, &entry).into_iter().find(|a| a.kind == 11) else { return Some((true, None)) };
        let (met, told) = crate::requirements::evaluate_told(&action.criteria, (crate::requirements::CHARACTER, self.own), self);
        Some((true, (met == Ok(false)).then(|| told.iter().map(crate::feedback::requirement).collect())))
    }

    /// The lines an attack decision says: an item's requirement lines first when its requirements refused it (the
    /// evaluator tells them inside the check), then the decision's own.
    fn attack_lines(&self, target: Option<u32>, decision: &crate::combat::Attack) -> Vec<String> {
        let mut lines = Vec::new();
        if decision.requirements {
            lines.extend(target.and_then(|t| self.item_attack(t)).and_then(|i| i.1).unwrap_or_default());
        }
        lines.extend(decision.lines.iter().map(|name| crate::feedback::plain(name)));
        lines
    }

    /// What the attack key's target is for FUN_10069a9f.
    fn attack_target(&self, target: Option<u32>) -> crate::combat::Target {
        match target {
            None => crate::combat::Target::Nothing,
            Some(t) if t == self.own => crate::combat::Target::Yourself,
            Some(t) if self.item_dynels.contains_key(&t) => {
                let (attackable, told) = self.item_attack(t).unwrap_or((false, None));
                crate::combat::Target::Item { attackable, met: told.is_none() }
            }
            Some(t) if self.infos.contains_key(&t) => {
                let stat = |s: u32| self.others_stats.get(&t).and_then(|m| m.get(&s)).copied();
                crate::combat::Target::Character {
                    dead: self.dead.contains_key(&t),
                    fights_me: self.fighting.get(&t) == Some(&self.own),
                    mate: Self::team_mate(t),
                    facts: crate::combat::Facts {
                        fight_mode: self.fight_mode(t),
                        flags: stat(224).unwrap_or(0),
                        stat_215: stat(215).unwrap_or(0),
                        // (its stat 27: the last the client heard of it, from a hit, a `Stat`, an info packet or its announcement)
                        health: self.last_hp.get(&t).copied().or_else(|| self.health.get(&t).map(|h| h.0)).or_else(|| self.infos.get(&t)?.health.map(|h| h.0 as i64)).unwrap_or(0),
                        npc: self.names.get(&t).is_some_and(|n| !n.1),
                        surrendering: stat(449).unwrap_or(0),
                        surrender_to_me: stat(451) == Some(self.own as i64),
                    },
                }
            }
            Some(_) => crate::combat::Target::Other,
        }
    }

    /// What FUN_10069a9f asks of the own character.
    fn attacker(&self) -> crate::combat::Own {
        crate::combat::Own { swimming: self.swimming.contains(&self.own), flying: self.own_flying, flags: self.stats.get(&224).copied().unwrap_or(0), stat_215: self.stats.get(&215).copied().unwrap_or(0), held: self.own_held(), fight_mode: self.fight_mode(self.own) }
    }

    /// One's own character's byte +0x21d is set (`spelllist::Control`: feared, or held by the spell 0xcff0): its special
    /// attacks, nano casts, attacks and `N3Msg_StopAttack` are refused.
    fn own_held(&self) -> bool {
        self.control.get(&self.own).is_some_and(|c| c.refuses)
    }

    /// Whether `N3Msg_GetCloseTarget` takes a character for one of one's own side (0x1001c6db): a player in the own team
    /// or raid; a creature whose master (stat 196, as the server's `Stat` set it, not 0) is oneself or such a member
    /// (FUN_10065d65, FUN_10065dab), and one's own pets, whose master is oneself.
    fn close_target_mate(&self, id: u32, player: bool) -> bool {
        if player {
            return Self::team_mate(id);
        }
        if self.pets.values().any(|p| p.1 == id) {
            return true;
        }
        match self.others_stats.get(&id).and_then(|m| m.get(&196)).copied() {
            Some(master) if master != 0 => master as u32 == self.own || Self::team_mate(master as u32),
            _ => false,
        }
    }

    /// `N3Msg_GetCloseTarget`'s candidates are only those in play (stat 194 not 0); one never announced counts as in play.
    fn in_play(&self, id: u32) -> bool {
        self.in_play.get(&id).copied().unwrap_or(true)
    }

    /// A district's fight mode through the playfield's handler (FUN_1003e3e2 → FUN_1011fddd; `combat::fight_mode`).
    fn district_fight_mode(&self, district: &mao_formats::districts::District) -> i64 {
        crate::combat::fight_mode(Some(district.fight_mode.map(|base| self.fight_handler.mode(&district.name, base as i32) as u8)))
    }

    /// The character's fight mode as FUN_1003e43a gives it: one's own during a PvP grace or disgrace period is the mode it
    /// came with (`combat::Periods::current`). Others' periods are not followed (the original runs them for every player
    /// as it crosses districts, FUN_10058f1e): theirs is their district's.
    fn current_fight_mode(&self, id: u32) -> i64 {
        let mode = self.fight_mode(id);
        if id == self.own {
            self.periods.current(mode)
        } else {
            mode
        }
    }

    /// What FUN_1003ed59 asks of one's own character (`combat::Crossing`): whether it fights (its attack part's +0x44 not 1)
    /// and is in play (stat 194).
    fn crossing(&self, land_control: bool) -> crate::combat::Crossing {
        crate::combat::Crossing { attacking: self.fighting.contains_key(&self.own), in_play: self.in_play(self.own), land_control }
    }

    /// Feedback lines (FUN_10059047) in the chat as system lines.
    fn feedback_lines<'a>(&mut self, names: impl IntoIterator<Item = &'a str>) {
        for name in names {
            self.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, crate::feedback::plain(name)));
        }
    }

    /// One's own district's fight mode changed from `old` to `new` (-1 for none): FUN_1003f4a3 tells the new mode's
    /// suppression line (text.mdb 110 `SuppressionField<n>`; the original sends it as AFCM module 0x19's message 4 with the
    /// colour 0xf, whose window was not traced: told as a system line here), then starts or ends the PvP periods.
    fn own_fight_mode_changed(&mut self, old: i64, new: i64) {
        if let Some(name) = crate::combat::suppression_field(new) {
            self.feedback_lines([name]);
        }
        let at = self.crossing(self.own_land_control);
        let lines = self.periods.changed(old, new, at, Instant::now());
        self.feedback_lines(lines);
    }

    /// The `FightModeUpdate`s of the playfield the character is in, once its districts are there (FUN_101250c3): an update
    /// naming a district the playfield does not have is dropped whole (FUN_10124e42's 3, so with no districts at all);
    /// the others' changes go to the handler in their order, and each one whose district one stands in tells its mode as
    /// a crossing from none (FUN_1003f4a3(-1, mode)). Updates for another playfield wait.
    fn apply_fight_updates(&mut self, playfield: u32, map: Option<&crate::sounds::DistrictMap>, own: Option<&mao_formats::districts::District>) {
        if !self.fight_updates.iter().any(|u| u.playfield == playfield) {
            return;
        }
        let (now, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.fight_updates).into_iter().partition(|u| u.playfield == playfield);
        self.fight_updates = rest;
        let Some(map) = map else { return };
        for update in now {
            if !update.entries.iter().all(|c| map.districts.districts.iter().any(|d| d.name == c.name)) {
                eprintln!("fight mode update dropped: a district it names is not in playfield {playfield}");
                continue;
            }
            for change in &update.entries {
                self.fight_handler.apply(change);
                if let Some(district) = own.filter(|d| d.name == change.name) {
                    let mode = self.district_fight_mode(district);
                    self.own_fight_mode = Some(mode);
                    self.own_fight_mode_changed(-1, mode);
                }
            }
        }
    }

    /// A character's fight mode (`combat::fight_mode`): its district's through the handler, by the zone it stands in. One's
    /// own as the frame last found it (with the room it is in); another's by its place outdoors, and indoors as one's own
    /// room's (the client does not know which room another stands in). The grace and disgrace periods are
    /// [`Self::current_fight_mode`]'s.
    fn fight_mode(&self, id: u32) -> i64 {
        if id == self.own {
            return self.own_fight_mode.unwrap_or(2);
        }
        let Some(map) = self.district_map.as_ref() else { return 2 };
        let Some(place) = self.position_of(id) else { return self.own_fight_mode.unwrap_or(2) };
        if map.zone_side().is_none() {
            return self.own_fight_mode.unwrap_or(2);
        }
        map.district_at(place, None).map_or(2, |d| self.district_fight_mode(d))
    }

    /// The floating text a fight line makes after it (FUN_10012c3e's end): the event's amount, `"%d"`, over the event's
    /// character, in the event's colour (`feedback::text_colour`); none for an amount of 0 or an event without a colour.
    fn combat_text(&mut self, over: u32, event: u32, amount: i64) {
        if amount == 0 {
            return;
        }
        if let Some(colour) = crate::feedback::text_colour(event) {
            self.combat_texts.push((over, amount.abs().to_string(), colour));
        }
    }

    /// One's own state flags: its stat 224, which the spell lists change and the server sets ([`World::take_flags`]); 6, free,
    /// when the server told none (the client's safety, as for the stun).
    fn own_state_bits(&self) -> u32 {
        self.stats.get(&224).map_or(6, |&v| v as u32)
    }

    /// FUN_1004fbe4 (`N3Msg_CastNanoSpell`'s check) after the cost (`combat::cast_refusal` has what comes before), for the nano
    /// `nano` at the selection `target`: the lines it tells, none for a silent refusal; `None` when the cast may go. In order:
    /// * the nano's requirements for action 3 (FUN_100816f6, its lines told as the evaluator tells them);
    /// * whom it is cast on: the caster when nothing is selected and the nano is not hostile (flag 0x8000 of its stat 0), or
    ///   when it is for oneself only (+0xbc, `ncu::self_only`); else the selection. An item `Feedback_YouCantExecuteNanoprogramsOnItems`;
    ///   no character there (FUN_1005937d: type 50000 only) `Feedback_UnableToExecuteNanoprogramTargetNotFound`; one in a vehicle
    ///   (its stat 0x296) `Feedback_YouCantUseOnVehicles`;
    /// * a nano that is not hostile at an NPC that is not one's own pet (the caster neither an NPC nor held)
    ///   `Feedback_MolecularStructurePreventsUse`;
    /// * the stacking against the nanos the target runs (`combat::stacking_refusal`, NAN-041);
    /// * the range (`combat::nano_range_line`: `Feedback_TargetOutOfRangeForNanoprogram`), the line of sight from eyes to
    ///   eyes (FUN_10058e4f, as a special's) `Feedback_TargetNotInLineOfSight`;
    /// * FUN_1004ed2f, for another than oneself: the gap past the range `Feedback_TargetIsOutsideRange`; a hostile nano asks
    ///   FUN_10069a9f (`combat::can_attack`, its own line) and then says `Feedback_YouAreNotAllowedToExecuteNanoprogram`; a
    ///   friendly one at a monster (side 3, the caster not one, not held, not its pet)
    ///   `Feedback_YouAreNotAllowedToExecuteFriendlyOnEnemy`.
    ///
    /// Not ported: the "nano not in the list" warning (the client casts only from its list), the caster's +0x80 (silent,
    /// not read), the cast waiting on one of the same stat 0x195 (FUN_1004f3d9) and the program not yet ready (FUN_1004f0f9),
    /// the stacking against casts still under way on the target (FUN_1004f8ac's second list), and FUN_1004ed2f's
    /// FUN_1004ed2f's fight-mode rules are here (`fight_mode`): with either character in mode 2 a friendly nano goes only to a
    /// team or raid mate, on a battlestation (`combat::battlestation`) to one of the same stat 0x29c, elsewhere to one of
    /// one's own side, else `Feedback_YouAreNotAllowedToExecuteFriendlyOnOppositeSide`.
    fn nano_target_refusal(&self, nano: u32, target: Option<u32>, sight: &dyn Fn([f32; 3], [f32; 3]) -> bool) -> Option<Vec<String>> {
        let line = |name: &str| Some(vec![crate::feedback::plain(name)]);
        let data = ITEM_DB.get().and_then(|db| db.get(mao_formats::resource::Id { kind: mao_formats::item::NANO_TEMPLATE, instance: nano }).ok().flatten());
        let template = data.as_deref().and_then(mao_formats::item::Item::parse);
        let hostile = template.as_ref().and_then(|t| t.stat(0)).unwrap_or(0) & 0x8000 != 0;
        if let Some(action) = data.as_deref().and_then(|d| mao_formats::item::actions(d).into_iter().find(|a| a.kind == 3)) {
            let (met, told) = crate::requirements::evaluate_told(&action.criteria, (crate::requirements::CHARACTER, self.own), self);
            if met == Ok(false) {
                return Some(told.iter().map(crate::feedback::requirement).collect());
            }
        }
        let lists = data.as_deref().map(mao_formats::spell::lists).unwrap_or_default();
        let alone = data.is_some() && crate::ncu::self_only(&lists, template.as_ref().and_then(|t| t.stat(30)).unwrap_or(0));
        let on = if (target.is_none() && !hostile) || alone { Some(self.own) } else { target };
        if on.is_some_and(|t| self.item_dynels.contains_key(&t)) {
            return line("Feedback_YouCantExecuteNanoprogramsOnItems");
        }
        let Some(t) = on.filter(|&t| t == self.own || self.infos.contains_key(&t)) else {
            return line("Feedback_UnableToExecuteNanoprogramTargetNotFound");
        };
        let stat = |s: u32| if t == self.own { self.stats.get(&s).copied() } else { self.others_stats.get(&t).and_then(|m| m.get(&s)).copied() };
        if stat(0x296).unwrap_or(0) != 0 {
            return line("Feedback_YouCantUseOnVehicles");
        }
        let npc = t != self.own && self.names.get(&t).is_some_and(|n| !n.1);
        let pet = self.pets.values().any(|p| p.1 == t);
        if !hostile && npc && !self.own_held() && !pet {
            return line("Feedback_MolecularStructurePreventsUse");
        }
        // (the stacking against what the target runs, NAN-041: FUN_1004fb6a, FUN_1004fb8d)
        // (a stat the template has not is `NanoItem_t`'s default: the strain the nano's own id, `NanoLine::of`)
        let line_of = |n: u32| crate::combat::NanoLine::of(n, |stat| nano_stat(n, stat));
        let running: Vec<crate::combat::NanoLine> = if t == self.own { self.nanos.iter().map(|&n| line_of(n)).collect() } else { self.others_nanos.get(&t).map(|m| m.keys().map(|&n| line_of(n)).collect()).unwrap_or_default() };
        if let Some(name) = crate::combat::stacking_refusal(&line_of(nano), &running) {
            return line(name);
        }
        if t == self.own {
            return None;
        }
        let (Some(a), Some(b)) = (self.position_of(self.own), self.position_of(t)) else { return None };
        let distance = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2) + (b[2] - a[2]).powi(2)).sqrt();
        let range = crate::combat::nano_range_line(distance, template.as_ref().and_then(|t| t.stat(287)).unwrap_or(0) as i64, self.stats.get(&381).copied().unwrap_or(0));
        if range == Some("Feedback_TargetOutOfRangeForNanoprogram") {
            return line("Feedback_TargetOutOfRangeForNanoprogram");
        }
        let eyes = |p: [f32; 3]| [p[0], p[1] + 1.6, p[2]];
        if !sight(eyes(a), eyes(b)) {
            return line("Feedback_TargetNotInLineOfSight");
        }
        if let Some(name) = range {
            return line(name);
        }
        if hostile {
            return match crate::combat::can_attack(self.attacker(), self.attack_target(Some(t))) {
                Ok(()) => None,
                Err(own) => Some(own.into_iter().chain(["Feedback_YouAreNotAllowedToExecuteNanoprogram"]).map(crate::feedback::plain).collect()),
            };
        }
        let side = self.infos.get(&t).map_or(0, |i| i.side as i64);
        let own_side = self.stats.get(&33).copied().unwrap_or(0);
        if !pet && side == 3 && own_side != 3 && !self.own_held() {
            return line("Feedback_YouAreNotAllowedToExecuteFriendlyOnEnemy");
        }
        // (FUN_1004ed2f by fight mode, FUN_1003e43a: neither in mode 2 (sides against sides) lets it go; else a team or raid
        // mate, or (not in a team) one of one's own side; in a team the target's side must be one's own stat 0xd5's. The
        // battlestation (`combat::battlestation`) lets only one of the same stat 0x29c, its team in the battle.)
        if pet || self.current_fight_mode(self.own) != 2 && self.current_fight_mode(t) != 2 {
            return None;
        }
        let (in_team, in_raid) = crate::team::with(|team| (!team.members.is_empty(), team.raid.is_some()));
        if Self::team_mate(t) && (in_team || in_raid) {
            return None;
        }
        if crate::combat::battlestation(self.playfield) {
            return (stat(0x29c).unwrap_or(0) != self.stats.get(&0x29c).copied().unwrap_or(0)).then(|| vec![crate::feedback::plain("Feedback_YouAreNotAllowedToExecuteFriendlyOnOppositeSide")]);
        }
        if in_team && side != self.stats.get(&0xd5).copied().unwrap_or(0) {
            return line("Feedback_YouAreNotAllowedToExecuteFriendlyOnOppositeSide");
        }
        if side == own_side {
            return None;
        }
        line("Feedback_YouAreNotAllowedToExecuteFriendlyOnOppositeSide")
    }

    fn special_refusal(&self, number: u32, target: Option<u32>, sight: &dyn Fn([f32; 3], [f32; 3]) -> bool) -> Option<Vec<String>> {
        let line = |name: &str| Some(vec![crate::feedback::plain(name)]);
        if self.specials_told.as_ref().is_some_and(|s| !s.contains(&number)) && number != crate::actions::SEARCH {
            return line("Feedback_ActionIsNotAvailable");
        }
        let stat = if number == crate::actions::SEARCH { 0x88 } else { number };
        let locked = |stat: u32| self.special_locks.get(&stat).map(|until| until.saturating_duration_since(Instant::now()).as_secs_f32()).filter(|left| *left > 0.0);
        if number == crate::actions::RELOAD {
            return None;
        }
        // (0x100281fc's first check: the character's byte +0x21d, set while fear or the spell 0xcff0 holds it, refuses
        // without a word)
        if number != crate::actions::SEARCH && self.own_held() {
            return Some(Vec::new());
        }
        if number != crate::actions::SEARCH {
            let Some(t) = target else { return Some(Vec::new()) };
            // (FUN_10069a9f: an item, `SimpleItem_t`, is judged by its own flags: without 0x10000000 it cannot be attacked;
            // with it, by its requirements for action 11 (FUN_100816f6), told as the evaluator tells them; the character's
            // own checks are not asked)
            if let Some((attackable, told)) = self.item_attack(t) {
                if !attackable {
                    return line("Feedback_YouCantAttackThisItem");
                }
                if let Some(told) = told {
                    return Some(told);
                }
            } else {
                if t == self.own {
                    return line("Feedback_YouCantAttackYourself");
                }
                if self.swimming.contains(&self.own) {
                    return line("Feedback_YouCantAttackWhileSwimming");
                }
                if self.dead.contains_key(&t) {
                    return line("Feedback_TargetIsAlreadyDead");
                }
            }
        }
        if let Some(left) = locked(stat) {
            return Some(vec![crate::feedback::unable_to_perform(&crate::feedback::skill_name(stat), left)]);
        }
        if number != crate::actions::SEARCH {
            // (how far the target is, centre to centre, and whether it is a character: the range counts its body too)
            let apart = target.and_then(|t| Some((self.position_of(self.own)?, self.position_of(t)?, self.infos.contains_key(&t)))).map(|(a, b, character)| {
                let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                ((d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt(), character)
            });
            let bonus = self.stats.get(&380).copied().unwrap_or(0);
            let reaches = |template: u32| apart.is_none_or(|(distance, character)| crate::combat::special_reaches(distance, character, template_stat(template, 287).unwrap_or(0), bonus));
            // (a `WeaponItem_t` in a hand: an item of the weapons' class there; the hand of place 8 first, then 6)
            let mut held: Vec<&inventory::Entry> = self.worn.iter().filter(|e| (e.slot == 6 || e.slot == 8) && template_stat(e.low_id, 76) == Some(1)).collect();
            held.sort_by_key(|e| std::cmp::Reverse(e.slot));
            let mut lines = Vec::new();
            let mut may = false;
            for e in &held {
                if crate::actions::weapon_lets(template_stat(e.low_id, 30).unwrap_or(0) as u32, number, self.backstab) {
                    if reaches(e.low_id) {
                        may = true;
                    } else {
                        lines.push(crate::feedback::plain("Feedback_TargetIsOutsideSpecialAttackRange"));
                    }
                }
            }
            if !held.is_empty() && !may {
                lines.push(crate::feedback::plain("Feedback_SpecialAttackIsUnavailable"));
                return Some(lines);
            }
            if let Some(&item) = self.special_items.get(&number)
                && !reaches(item)
            {
                return line("Feedback_TargetIsOutsideSpecialAttackRange");
            }
            // (FUN_10058e4f: the eyes, 1.6 above each place, from the attacker to the target)
            let eyes = |p: [f32; 3]| [p[0], p[1] + 1.6, p[2]];
            let seen = target.and_then(|t| Some((self.position_of(self.own)?, self.position_of(t)?))).is_some_and(|(a, b)| sight(eyes(a), eyes(b)));
            if !seen {
                return line("Feedback_NoLineOfSight");
            }
        }
        None
    }

    /// A bag's list that came before the bag was the character's is the bag's, not a container's of another. A bag
    /// taken out of the bank is so: the server sends what it holds (`InventoryUpdate`) and then the item
    /// (`ContainerAddItem`), and the list, come while the bag was in nobody's inventory here, was kept among the
    /// other containers and shown in a window of theirs. Used later, the bag was one's own bag as well; the
    /// interface had the one container twice, each copy opening the window anew every frame, and the window's close
    /// button did nothing (the user, 2026-11-28: "bags ... don't close when the x button is pressed").
    ///
    /// Such a list becomes the bag's own, looked into quietly (no window comes for a bag taken out of the bank; its
    /// use shows it, as any bag's). One that is already the bag's own stays as it is, and only the other copy goes.
    fn claim_own_bags(&mut self) {
        let mine: Vec<(u32, u32)> = self.loots.iter().filter(|l| l.identity.0 == crate::loot::BAG && self.worn.iter().any(|e| e.container == l.identity)).map(|l| l.identity).collect();
        for identity in mine {
            let Some(at) = self.loots.iter().position(|l| l.identity == identity) else { continue };
            let loot = self.loots.remove(at);
            self.loot_changed = true;
            if !self.bags.contains_key(&identity) {
                self.silent_bags.insert(identity);
                self.bags.insert(identity, loot);
                self.bags_changed = true;
            }
        }
    }

    /// A container opened, or its list sent anew: shown in its own window (GUI.dll's `SlotContainerOpened`, 0x100c7bef: a
    /// container already shown keeps its window, another gets one of its own).
    fn open_loot(&mut self, loot: Loot) {
        *self.loot_opened.entry(loot.identity).or_default() += 1;
        match self.loots.iter_mut().find(|l| l.identity == loot.identity) {
            Some(l) => *l = loot,
            None => self.loots.push(loot),
        }
        self.loot_changed = true;
    }

    /// The overflow's list changed: its window, when it is up, shows the new one.
    fn overflow_changed(&mut self) {
        if let Some(l) = self.loots.iter_mut().find(|l| l.identity.0 == crate::loot::OVERFLOW) {
            l.entries = self.overflow.clone();
            self.loot_changed = true;
        }
    }

    /// What using `(kind, id)` uses: a dead body's corpse, else itself.
    /// An item into the first free place of the backpack (aosharp's `AddToNextAvailableSlot`): the place it took.
    fn add_to_backpack(&mut self, mut entry: inventory::Entry) -> Option<u32> {
        let free = (inventory::BACKPACK_FIRST..inventory::BACKPACK_FIRST + crate::gear::PACK_SLOTS).find(|s| !self.worn.iter().any(|e| e.slot == *s))?;
        if std::env::var_os("MAO_COMBAT_LOG").is_some() {
            eprintln!("item {} (QL {}) into the backpack at {free:#x}", entry.low_id, entry.quality);
        }
        entry.slot = free;
        self.worn.push(entry);
        self.inventory = Some(self.worn.clone());
        Some(free)
    }

    /// A character died of `reason`, as a message of the hit that killed it says, or the server's `CharacterAction`
    /// 0x99 for it (Gamecode FUN_1005b3d8, called by each of those messages' handlers after the hit's own line and
    /// health: the health of whoever it is goes to nothing, and one's own character is told the reason's line). The
    /// carriers: `AttackInfo` (done before), `SpecialAttackInfo`'s last word for its target, `HealthDamage`'s fourth
    /// word, `ShieldAttack`'s and `ReflectAttack`'s last word, each for the message's own character, and action
    /// 0x99's second parameter. Until 2026-11-18 only `AttackInfo`'s was read: the capture's own death, by a nano
    /// program (`HealthDamage` with 5), was told nothing. No reason, 0: nothing.
    fn died_of(&mut self, id: u32, reason: i64) {
        if reason == 0 {
            return;
        }
        if let Some(h) = self.health.get_mut(&id) {
            h.0 = 0;
        }
        self.last_hp.insert(id, 0);
        if id == self.own {
            self.own_died_of(reason);
        }
    }

    /// The client's own character died of `reason` (Gamecode FUN_1005b3d8): the game's line for it, each time a message
    /// carries a reason (the original keeps no count of lines told), and no health.
    fn own_died_of(&mut self, reason: i64) {
        if self.stats.insert(27, 0) != Some(0) {
            self.stats_changed = true;
        }
        if let Some(line) = crate::feedback::death(reason) {
            self.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::Combat, line));
        }
    }

    /// The message for an item used on something (GUI.dll FUN_100cbcb5): on a character `N3Msg_UseItemOnCharacter`
    /// (action 0x20, the identity type 50000), on anything else `UseItemOnItem` (action 5). The target goes by the
    /// server's identity, as a click's use does ([`World::used`]): a built-in object's id in this client, `0xc0NNpppp`,
    /// is its own and unknown to the server, and a dead creature's corpse is the corpse object. Until 2026-11-20 the
    /// client's own id was sent, so a lock pick on the Merchant's Strongbox did nothing.
    fn item_used_on(&self, own: u32, sequence: u32, item: (u32, u32), target: (u32, u32)) -> frame::Frame {
        let target = self.used(target.0, target.1);
        if target.0 == n3::CHARACTER { n3::use_item_on_character(own, sequence, item, target) } else { n3::use_item_on(own, sequence, item, target) }
    }

    fn used(&self, kind: u32, id: u32) -> (u32, u32) {
        if let Some(&corpse) = self.corpses.get(&id).filter(|c| self.objects.contains_key(c)) {
            return (OBJECT_TYPE, corpse);
        }
        // (a table object in an instance goes by the instance's id: its place among the table's records of its kind, in
        // the table's order, counted through the playfield message's runs of that kind. Not the number in its own id,
        // `0xc0NNpppp`: where the numbers have a gap the two differ. Arete Landing's machines are numbered 0 to 4 and 6 to
        // 8, so the ammunition machine, number 6, is the sixth record and `first + 5`; taken as `first + 6` the use went
        // to a machine 90 m off and the server answered that it was too far away. The original's capture of 2026-10-30
        // has the machines' announcements with their places to check this by.)
        if id >> 24 == 0xc0 {
            if let Some(nth) = self.table.iter().filter(|d| d.0 == kind).position(|d| d.1 == id) {
                if let Some(instance) = instance_id(&self.instance_runs, kind, nth as u32) {
                    return (kind, instance);
                }
            }
        }
        (kind, id)
    }

    fn print(&self) {
        println!("N3 messages by type:");
        for (kind, n) in &self.kinds {
            println!("  {kind:#010x} x{n}");
        }
        for (id, i) in &self.infos {
            println!("  info {id:>10} {:<18} side {} flags {:#010x} flags2 {:#010x} breed {} sex {} a0 {:?} template {:?} textures {} clothes {:?}", i.name, i.side, i.flags, i.flags2, i.breed, i.sex, i.unknown_a0, i.template.map(|t| format!("{t:#x}")), i.textures.len(), i.clothes);
        }
        println!("{} usable objects:", self.objects.len());
        for (id, p) in &self.objects {
            println!("  object {id:>10x} type {:#x} at ({:.1}, {:.1}, {:.1})", self.types.get(id).copied().unwrap_or(0), p[0], p[1], p[2]);
        }
        println!("{} entities with positions:", self.entities.len());
        for (id, (p, _)) in &self.entities {
            let (name, player) = self.names.get(id).map(|(n, p)| (n.as_str(), *p)).unwrap_or(("?", false));
            println!("  {id:>10} {name:<20} {} type {:#x} at ({:.1}, {:.1}, {:.1})", if player { "player" } else { "      " }, self.types.get(id).copied().unwrap_or(0), p[0], p[1], p[2]);
        }
    }
}


#[cfg(test)]
mod instance_tests {
    /// ICC's terminals (1186): the clinic and the bank (terminals 0 and 1) in the first run, the second clinic in the next.
    #[test]
    fn icc_terminals_get_the_instance_ids() {
        let runs = [(0xc75b, 0, 15, 0x1324f4e2), (0xc73d, 0x36, 2, 0x58c197d5), (0xc748, 0x38, 3, 0x10c1c17c), (0xc73d, 0x3b, 1, 0x58c197d7)];
        assert_eq!(super::instance_id(&runs, 0xc73d, 1), Some(0x58c197d6));
        assert_eq!(super::instance_id(&runs, 0xc73d, 2), Some(0x58c197d7));
        assert_eq!(super::instance_id(&runs, 0xc73d, 3), None);
        assert_eq!(super::instance_id(&runs, 0xc75b, 14), Some(0x1324f4f0));
    }
}

/// The instance's id of the `number`th table record of a kind: the runs of that kind cover its records in order.
fn instance_id(runs: &[(u32, u32, u32, u32)], kind: u32, number: u32) -> Option<u32> {
    let mut before = 0;
    for &(_, _, count, first) in runs.iter().filter(|r| r.0 == kind) {
        if number < before + count {
            return Some(first + (number - before));
        }
        before += count;
    }
    None
}

/// A flat floor under an interior whose own floor this client can't read (its ground is of the unread tile-map
/// layout): a square of 200 units around (`x`, `z`) at `height`, drawn from both sides.
fn floor_part(x: f32, z: f32, height: f32) -> Part {
    let corners = [(-100.0, -100.0), (100.0, -100.0), (100.0, 100.0), (-100.0, 100.0)];
    let vertices = corners.iter().map(|(dx, dz)| Vertex { position: [x + dx, height, z + dz], normal: [0.0, 1.0, 0.0], uv: [0.0, 0.0], colour: Vertex::UNBAKED }).collect();
    let colour = [0.42, 0.40, 0.38];
    let material = Material { name: "floor".into(), diffuse: colour, specular: [0.0; 3], ambient: colour, emissive: [0.0; 3], opacity: 1.0, textures: Vec::new(), ignore_alpha: false, alpha_lights: false, foliage: false, two_sided: true, ..Default::default() };
    Part { name: "floor".into(), world: model::IDENTITY, vertices, indices: vec![0, 1, 2, 0, 2, 3, 0, 2, 1, 0, 3, 2].into(), material }
}

/// A box of 0.6 x 1.8 x 0.6 standing on the origin (Y-up), in `colour`.
fn marker(colour: [f32; 3]) -> Part {
    let (hx, h) = (0.3f32, 1.8f32);
    let mut vertices = Vec::new();
    let mut indices: Vec<u16> = Vec::new();
    // Each face: its normal and four corners.
    let faces: [([f32; 3], [[f32; 3]; 4]); 6] = [
        ([0.0, 0.0, 1.0], [[-hx, 0.0, hx], [hx, 0.0, hx], [hx, h, hx], [-hx, h, hx]]),
        ([0.0, 0.0, -1.0], [[hx, 0.0, -hx], [-hx, 0.0, -hx], [-hx, h, -hx], [hx, h, -hx]]),
        ([1.0, 0.0, 0.0], [[hx, 0.0, hx], [hx, 0.0, -hx], [hx, h, -hx], [hx, h, hx]]),
        ([-1.0, 0.0, 0.0], [[-hx, 0.0, -hx], [-hx, 0.0, hx], [-hx, h, hx], [-hx, h, -hx]]),
        ([0.0, 1.0, 0.0], [[-hx, h, hx], [hx, h, hx], [hx, h, -hx], [-hx, h, -hx]]),
        ([0.0, -1.0, 0.0], [[-hx, 0.0, -hx], [hx, 0.0, -hx], [hx, 0.0, hx], [-hx, 0.0, hx]]),
    ];
    for (normal, corners) in faces {
        let base = vertices.len() as u16;
        for c in corners {
            vertices.push(Vertex { position: c, normal, uv: [0.0, 0.0], colour: Vertex::UNBAKED });
        }
        indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    let material = Material { name: "marker".into(), diffuse: colour, specular: [0.0; 3], ambient: colour, emissive: [0.0; 3], opacity: 1.0, textures: Vec::new(), ignore_alpha: false, alpha_lights: false, foliage: false, two_sided: true, ..Default::default() };
    Part { name: "marker".into(), world: model::IDENTITY, vertices: vertices.into(), indices: indices.into(), material }
}

/// A small box on the front (+z) of a marker, to show which way it faces.
fn nose() -> Part {
    let mut part = marker([1.0, 0.9, 0.2]);
    for v in &mut part.vertices {
        v.position = [v.position[0] * 0.35, 1.0 + (v.position[1] / 1.8) * 0.4, 0.3 + (v.position[2] + 0.3) * 1.0];
    }
    part
}

/// The players' models: bodies and heads by breed and sex (found by name
/// in the instance index), posed by a walk cycle.
struct Characters {
    db: Arc<ResourceDatabase>,
    index: mao_formats::instances::Instances,
    /// Animations by file name, with their lengths.
    anims: std::collections::HashMap<String, Option<(mao_formats::catanim::CatAnim, f32)>>,
    /// Instances looked up by (type, name).
    ids: std::collections::HashMap<(u32, String), Option<u32>>,
    /// By (breed, sex): the body, its head and the head's attractor.
    bodies: std::collections::HashMap<(u8, u8, i32, i32), Option<(mao_formats::catmesh::CatMesh, Model, Option<mao_formats::catmesh::Attractor>)>>,
    /// Creatures by NPC template: the template and its CAT mesh.
    creatures: std::collections::HashMap<u32, Option<(mao_formats::npc::Template, mao_formats::catmesh::CatMesh, Option<Model>)>>,
    /// The ones whose death is held at its end from the first frame: remains found lying, which nobody saw fall.
    lying: std::collections::HashSet<u32>,
    /// A creature template for each CAT mesh (the first that names it), made when first asked for: a corpse names its
    /// mesh, and the animations a body of that mesh dies by are its template's.
    mesh_templates: Option<std::collections::HashMap<u32, u32>>,
    /// Creature animations by instance.
    creature_anims: std::collections::HashMap<u32, Option<(mao_formats::catanim::CatAnim, f32)>>,
    /// Where each character is in its movement animation (start, loop, stop).
    motions: std::collections::HashMap<u32, Motion>,
    /// The segment `motion` last chose (0 idle, 1 start, 2 cycle, 3 stop, 10 jump, 11 landing).
    segment: u8,
    /// Each character's running animations, as `VisualCATMesh_t` keeps them (`mao_formats::animstack`), and when they were
    /// last run on.
    stacks: std::collections::HashMap<u32, (mao_formats::animstack::Stack, Instant)>,
    /// The animations the stacks play, by instance, with their lengths.
    anims_by_id: std::collections::HashMap<u32, (Arc<mao_formats::catanim::CatAnim>, f32)>,
    /// The notes the stacks' last runs went past (FUN_1003c248): the character, the note's event and the animation set it has
    /// (its NPC template), for `sounds::note`.
    pub notes: Vec<(u32, i32, Option<u32>)>,
    /// What each character's movement was last set to (the action and segment, or a creature's animation) and its handle.
    movement_keys: std::collections::HashMap<u32, (mao_formats::appearance::Action, u8, u32)>,
    movement_handles: std::collections::HashMap<u32, u32>,
    /// When each character's current social action was set on its stack.
    socials_started: std::collections::HashMap<u32, Instant>,
    /// Each character's looping social (a cast's gathering) on its stack, ended when the next social is set or none is due.
    social_loops: std::collections::HashMap<u32, u32>,
    /// Whether the social of the body drawn next loops (a cast's gathering, `CastAnimation`); set for each character before
    /// it is drawn.
    social_looping: bool,
    /// When each character's last attack swing was set on its stack.
    swings_started: std::collections::HashMap<u32, Instant>,
    /// Whether each creature is in a fight, as the world says before it is posed, and whether it was when last posed:
    /// a creature in a fight stands in its fight stance, and plays the stance's start and stop when that changes.
    creature_fight: std::collections::HashMap<u32, bool>,
    creature_fought: std::collections::HashMap<u32, bool>,
    /// The movement animation each creature last started, (key, instance): kept playing while its set has none for the
    /// action (FUN_1006c370 starts nothing then).
    creature_last: std::collections::HashMap<u32, (u32, u32)>,
    /// The weapon each character had drawn when last drawn (template and place), to play the draw and the holster.
    drawn: std::collections::HashMap<u32, Option<(u32, u32)>>,
    /// The weapon each character held when last drawn, in or out of a fight, to play the wield and the unwield.
    wielded: std::collections::HashMap<u32, Option<(u32, u32)>>,
    /// Machine models by mesh instance, with each part's animation.
    props: std::collections::HashMap<u32, Option<(Vec<Part>, Vec<Option<mao_formats::model::Animated>>)>>,
    /// Their models for the mouse at a moment of their animation, by mesh instance and the moment's bits
    /// (`prop_pick_at`).
    prop_picks: std::collections::HashMap<(u32, u32), Arc<crate::picking::PickMesh>>,
    /// Worn static meshes (hair, helmets, weapons, shoulder pads) by instance.
    statics: std::collections::HashMap<u32, Option<Model>>,
    /// The player head meshes (`head_solitusmale12.abiff` and so on): an appearance update that names one at position 0 replaces
    /// the breed's default head.
    head_meshes: std::collections::HashSet<u32>,
    /// The race of each head mesh, by its file name (`bareskin::race_of_head`).
    head_races: std::collections::HashMap<u32, u8>,
    /// The breed and sex the server says the creature drawn next has (a template has neither), for its skin.
    creature_body: Option<(u8, u8)>,
    /// The breed and sex of each head mesh, by its file name (`bareskin::body_of_head`), for a body the server's word is not at
    /// hand for.
    head_bodies: std::collections::HashMap<u32, (u8, u8)>,
    /// The build of the body drawn next (0 small, 1 medium, 2 large: GUI.dll's `CCCharacter_t::ChangeMesh` names the
    /// bodies `<breed>_<sex>_thin.cir` and `_fat.cir`, and Gamecode's FUN_100585bf takes the world's characters' from
    /// their `Fatness` stat 47), where such a body exists; set for each character before it is drawn.
    build: i32,
    /// The robe flag of the body drawn next (FUN_100585bf's +0x208: 1 asks for the `_robe` body).
    robe: i32,
    /// Whether the body drawn next plays its movement backwards (FUN_1006c370's reverse flag: sneaking backwards); set for
    /// each character before it is drawn.
    backwards: bool,
    /// Whether the body drawn next crawls (its `WaitState`, stat 430, at 14: only one's own is known), for its weapon's crawling
    /// actions (`item::weapon_actions_as`); set for each character before it is drawn.
    crawling: bool,
    /// The vehicle body (an NPC template) a vehicle program gives each body, by (program, body CAT mesh).
    vehicles: std::collections::HashMap<(u32, u32), Option<u32>>,
    /// Each character's attractors on its last posed body, by name: frames in its local space (Y up, the body's scale
    /// applied), for the effects attached to them (`effects::Locator`).
    frames: std::collections::HashMap<u32, Vec<(String, model::Matrix)>>,
    /// A held mesh's fire point, by its mesh: its `Attractor01_weaponfire` connector (`fire_frames`); none without one.
    fire_points: std::collections::HashMap<u32, Option<model::Matrix>>,
    /// A held mesh's blades of light, by its mesh and the colour its weapon glows in (`blade_frames`).
    blade_shapes: std::collections::HashMap<(u32, Option<[u8; 3]>), Vec<crate::blade::Shape>>,
    /// The colours the weapons in the right and the left hand glow in where they are melee energy weapons (`blade_tint`),
    /// of the body posed next: whoever poses a body with something in its hands sets them first.
    blade_tints: [Option<[u8; 3]>; 2],
    /// How many of each character's last parts are its CAT mesh's (the body, before the head and the worn meshes hung on
    /// it): the box the mouse meets it by is theirs alone (`blobshadow::Caster::new`).
    cat_parts: std::collections::HashMap<u32, usize>,
    /// Whether the body drawn next is out of the view: it is animated and its attractors are placed, and no part is made
    /// of it (`sight.rs`); set for each character before it is drawn ([`Characters::looked_at`]).
    unseen: bool,
    /// Each character's last drawn body: what it was made of ([`Drawn`]), its size and the box the mouse meets it by.
    shapes: std::collections::HashMap<u32, (Drawn, crate::blobshadow::Size, crate::blobshadow::Body)>,
}

/// What a character is drawn as: its template (0: a player's body) and its scale, as bits.
type Drawn = (u32, u32);

/// An NPC template and its CAT mesh and head (the creature or the vehicle body a character is drawn as).
/// The events of the notes a stack's last run went past (FUN_1003c248: each animation's notes from FUN_1003c0b7's first to last,
/// within its range; an event of 0 is none).
fn fired_notes(stack: &mao_formats::animstack::Stack, anims: &std::collections::HashMap<u32, (Arc<mao_formats::catanim::CatAnim>, f32)>) -> Vec<i32> {
    let mut out = Vec::new();
    for e in &stack.entries {
        let Some((anim, _)) = anims.get(&e.id) else { continue };
        if anim.notes.is_empty() {
            continue;
        }
        let times: Vec<f32> = anim.notes.iter().map(|n| n.time).collect();
        out.extend(e.fired(&times).into_iter().map(|k| anim.notes[k].event()).filter(|&event| event != 0));
    }
    out
}

impl Characters {
    /// A creature's animation set (its NPC template), if loaded.
    fn set_of(&self, template: u32) -> Option<&mao_formats::npc::Template> {
        self.creatures.get(&template)?.as_ref().map(|c| &c.0)
    }
}

/// The startup music played once a run.
static MUSIC_STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn load_template(db: &ResourceDatabase, template: u32) -> Option<(mao_formats::npc::Template, mao_formats::catmesh::CatMesh, Option<Model>)> {
    use mao_formats::resource::Id;
    let record = mao_formats::npc::Template::parse(&db.get(Id { kind: mao_formats::npc::TEMPLATE, instance: template }).ok()??)?;
    let mesh = mao_formats::catmesh::parse(&db.get(Id { kind: 0xf6952, instance: record.mesh? }).ok()??).ok()?;
    // A humanoid's head is a separate mesh on the body's head attractor.
    let head = record.head.filter(|&h| h != 0).and_then(|h| crate::load_model_attached(db, Id { kind: 0xf6951, instance: h }).ok());
    Some((record, mesh, head))
}

/// The race of a character by the head its look names (Gamecode FUN_100585bf: stat 89, then the head's own list, FUN_100c316c).
fn race_by_head(races: &std::collections::HashMap<u32, u8>, gear: &[(u8, u32, u32)]) -> Option<u8> {
    gear.iter().find(|g| g.0 == 0).and_then(|g| races.get(&g.1).copied())
}

/// The five body parts of a character of a breed over their naked textures (`bareskin`).
fn over_the_skin(ids: &mut std::collections::HashMap<(u32, String), Option<u32>>, index: &mao_formats::instances::Instances, parts: &mut [Part], breed: u8, sex: u8, race: u8) {
    if !(1..=4).contains(&breed) {
        return;
    }
    for part in parts {
        let name = part.material.name.to_ascii_lowercase();
        if !crate::bareskin::PARTS.contains(&name.as_str()) {
            continue;
        }
        let Some(&top) = part.material.textures.first() else { continue };
        let Some(file) = crate::bareskin::naked_name(&name, breed, sex, race) else { continue };
        let naked = *ids.entry((0xf695b, file)).or_insert_with_key(|(kind, file)| index.find(*kind, file));
        if let Some(naked) = naked {
            part.material.textures[0] = crate::bareskin::composed(top, naked);
        }
    }
}

/// Whether a static mesh's file name is a player head (`head_opifexfemale37.abiff`, `head_athrox05.abiff`).
fn is_head_name(name: &str) -> bool {
    let name = name.to_lowercase();
    ["head_solitus", "head_opifex", "head_nano", "head_athrox", "head_oldguy"].iter().any(|p| name.starts_with(p)) && name.ends_with(".abiff")
}

/// A further factor on a polymorphed character's creature animation (1: as the original's calibration file has it, see
/// `effects::calibration`; the user found the uncalibrated speed a little fast).
const MORPH_ANIM_RATE: f32 = 1.0;

/// The body parts a texture place of an `AppearanceUpdate` names (the cloth list's order).
const CLOTH_PARTS: [&str; 6] = ["hands", "body", "feet", "arms", "legs", "head"];

/// The attractors a worn mesh's place names, in order (`AttractorMesh::GetName`, DisplaySystem's table at 0x100af7f0),
/// found on the body by the whole name (`RCATMesh_t::GetAttractor`, FUN_10054df1).
const PLACE_ATTRACTORS: [&str; 15] = [
    "Attractor01_head",
    "Attractor02_righthand",
    "Attractor03_lefthand",
    "Attractor04_rightshoulder",
    "Attractor05_leftshoulder",
    "Attractor06_back",
    "Attractor07_hip",
    "Attractor08_rightthigh",
    "Attractor09_leftthigh",
    "Attractor10_rightcrus",
    "Attractor11_leftcrus",
    "Attractor12_rightarm",
    "Attractor13_leftarm",
    "Attractor14_rightforearm",
    "Attractor15_leftforearm",
];

/// The mesh a weapon hangs in its holder's hand as: its stat 209 (not 12, which is the box an item lies on the ground
/// as). None for a weapon without one.
fn weapon_mesh(template: u32) -> Option<u32> {
    template_stat(template, 209).filter(|&m| m > 0).map(|m| m as u32)
}

/// The worn meshes a body is drawn with: those its full update lists and, in each hand the list leaves empty, the mesh
/// of the weapon the character holds there (`held`: the templates in wear places 6 and 8, the right hand and the left;
/// `mesh_of`: [`weapon_mesh`]). Gamecode's FUN_1009cda2, when a weapon is wielded, adds the mesh its stat 209 names to
/// the holder's character mesh at attractor place 1 for wear place 6 and 2 for place 8 (`AddAttractorMesh`), and takes
/// it off when the weapon is put away, in a fight or out of one; it asks for the holder's mesh whatever the body is
/// (FUN_100590b1), a person's or a creature's. A weapon without the stat hangs nothing. Not ported: the other side's
/// mirroring for a left-hand weapon with the can-flag 0x800000, the social places 0x3d and 0x3f.
///
/// The server lists the weapon's mesh with the body for most NPCs of a person's shape and leaves it out for most
/// creatures (of the NPC weapons in the captures of 2026-10-30 and 31: listed for 296, not for 180, among them the
/// minions of the Shadowlands and the Hiisi), so a creature shows its weapon by this road alone.
fn gear_with_weapons(listed: &[(u8, u32, u32)], held: [Option<u32>; 2], mesh_of: &dyn Fn(u32) -> Option<u32>) -> Vec<(u8, u32, u32)> {
    let mut gear = listed.to_vec();
    for (template, at) in held.into_iter().zip([1u8, 2]) {
        if let Some(mesh) = template.and_then(mesh_of) {
            if !gear.iter().any(|g| g.0 == at) {
                gear.push((at, mesh, 0));
            }
        }
    }
    gear
}

/// The attachment point of a worn mesh: the attractor its place names (`PLACE_ATTRACTORS`); none past the table (the
/// original indexes it unchecked).
fn attractor_name(position: u8) -> Option<&'static str> {
    // (a mesh in the head's place is held where the head is: `n3::HEAD_REPLACED`)
    PLACE_ATTRACTORS.get((position & !mao_net::n3::HEAD_REPLACED) as usize).copied()
}

/// A weapon mesh's fire point: its connector named for the weapon's fire. The game's 170-odd gun meshes name it
/// `Attractor01_weaponfire` or with other numbers before and after (`Attractor10_weaponfire`, `Attractor01_weaponfire02`,
/// one `weaponsfire`, one with a tab after it); the first is taken. Most melee weapons' meshes have none.
pub(crate) fn fire_point(mesh: &[u8]) -> Option<model::Matrix> {
    let connectors = model::connectors(&mao_formats::mesh::parse(mesh).ok()?).ok()?;
    connectors.into_iter().find(|(name, _)| {
        let name = name.to_ascii_lowercase();
        name.contains("weaponfire") || name.contains("weaponsfire")
    }).map(|(_, m)| m)
}

/// The fire points of the guns in a posed body's hands, as frames among the body's own (`gunfire::FIRE_POINTS`): the held
/// mesh's fire connector ([`fire_point`]) carried on the hand's attractor, as [`wear`] carries the mesh itself. The gun
/// fire starts there (`gunfire::resolve`). A held mesh without the connector gives none.
fn fire_frames(db: &ResourceDatabase, cache: &mut std::collections::HashMap<u32, Option<model::Matrix>>, body: &mao_formats::catmesh::CatMesh, bones: &[mao_formats::catmesh::BoneMatrix], gear: &[(u8, u32, u32)]) -> Vec<(String, model::Matrix)> {
    use mao_formats::resource::Id;
    gear.iter()
        .filter_map(|&(position, mesh, _)| {
            let hand = match attractor_name(position)? {
                "Attractor02_righthand" => 0,
                "Attractor03_lefthand" => 1,
                _ => return None,
            };
            let point = body.attractor_named(attractor_name(position)?)?;
            let connector = (*cache.entry(mesh).or_insert_with(|| fire_point(&db.get(Id { kind: 0xf6951, instance: mesh }).ok()??)))?;
            Some((crate::gunfire::FIRE_POINTS[hand].to_string(), model::multiply(&connector, &body.attractor_matrix(bones, point))))
        })
        .collect()
}

/// A held mesh's blades of light (`blade`), in the mesh's own frame: the light sabres its connectors ask for; and for a
/// melee energy weapon's mesh (`tint`, its colour) that has no light sabre long enough to be a blade, the glow over
/// the mesh itself, from its vertices as [`wear`] hangs them on the hand (`CatMesh::attach`).
pub(crate) fn blade_shapes(db: &ResourceDatabase, mesh: u32, tint: Option<[u8; 3]>) -> Vec<crate::blade::Shape> {
    let id = mao_formats::resource::Id { kind: 0xf6951, instance: mesh };
    let connectors = db.get(id).ok().flatten().and_then(|d| model::connectors(&mao_formats::mesh::parse(&d).ok()?).ok()).unwrap_or_default();
    let mut shapes = crate::blade::sabres(&connectors);
    let Some(colour) = tint.filter(|_| !shapes.iter().any(|s| crate::gunfire::length(s.reach) >= crate::blade::LEAST_ARC)) else { return shapes };
    let Ok(built) = crate::load_model_attached(db, id) else { return shapes };
    let instances: Vec<(usize, model::Matrix)> = if built.instances.is_empty() { (0..built.parts.len()).map(|i| (i, model::IDENTITY)).collect() } else { built.instances.clone() };
    let mut points = Vec::new();
    for (index, instance) in instances {
        let Some(part) = built.parts.get(index) else { continue };
        let m = model::multiply(&part.world, &instance);
        points.extend(part.vertices.iter().map(|v| v.position).map(|p| [p[0] * m[0] + p[1] * m[4] + p[2] * m[8] + m[12], p[0] * m[1] + p[1] * m[5] + p[2] * m[9] + m[13], p[0] * m[2] + p[1] * m[6] + p[2] * m[10] + m[14]]));
    }
    shapes.extend(crate::blade::held(&points, colour));
    shapes
}

/// The blades of light in a posed body's hands, as frames among the body's own (`blade::frame`): each shape of the held
/// mesh ([`blade_shapes`]; `tints` the colours of the right and the left hand's weapons where they are melee energy
/// weapons; `swinging` whether the body swings an attack) carried on the hand's attractor, as [`wear`] carries the mesh
/// itself. The viewer reads them back each frame (`blade::blades`).
fn blade_frames(db: &ResourceDatabase, cache: &mut std::collections::HashMap<(u32, Option<[u8; 3]>), Vec<crate::blade::Shape>>, body: &mao_formats::catmesh::CatMesh, bones: &[mao_formats::catmesh::BoneMatrix], gear: &[(u8, u32, u32)], tints: [Option<[u8; 3]>; 2], swinging: bool) -> Vec<(String, model::Matrix)> {
    let mut frames = Vec::new();
    for &(position, mesh, _) in gear {
        let hand = match attractor_name(position) {
            Some("Attractor02_righthand") => 0,
            Some("Attractor03_lefthand") => 1,
            _ => continue,
        };
        let Some(point) = attractor_name(position).and_then(|name| body.attractor_named(name)) else { continue };
        let shapes = cache.entry((mesh, tints[hand])).or_insert_with(|| blade_shapes(db, mesh, tints[hand]));
        if shapes.is_empty() {
            continue;
        }
        let carried = body.attractor_matrix(bones, point);
        frames.extend(shapes.iter().enumerate().map(|(k, shape)| {
            let (name, m) = crate::blade::frame(shape, hand == 1, k, swinging);
            (name, model::multiply(&m, &carried))
        }));
    }
    frames
}

/// The worn static meshes of a character held at their attachment points of the posed body.
/// `gear` is (attachment position, static mesh instance, replacement texture instance or 0).
pub(crate) fn wear(db: &ResourceDatabase, cache: &mut std::collections::HashMap<u32, Option<Model>>, body: &mao_formats::catmesh::CatMesh, bones: &[mao_formats::catmesh::BoneMatrix], gear: &[(u8, u32, u32)]) -> Vec<Part> {
    use mao_formats::resource::Id;
    let mut parts = Vec::new();
    // (the head a helmet stands in for, `n3::FACE_DONOR`: its `head` part's material is the helmet's face. The original
    // puts the head's texture on the face's own material; that material is the modeller's plain blue, so the whole of
    // the head's is taken here. Of a head with a stand-in from a file the database's own is asked: the helmet's face is
    // laid out for that head's texture, `meshswap::original`)
    let face = gear.iter().find(|g| g.0 == mao_net::n3::FACE_DONOR).and_then(|g| {
        let head = cache.entry(g.1).or_insert_with(|| crate::load_model_attached(db, Id { kind: 0xf6951, instance: g.1 }).ok());
        let original = crate::meshswap::original(g.1);
        original.as_deref().or(head.as_ref()).and_then(|m| m.parts.iter().find(|p| p.name.contains("head")).map(|p| p.material.clone()))
    });
    for &(position, mesh, texture) in gear {
        if position == mao_net::n3::FACE_DONOR {
            continue;
        }
        let Some(point) = attractor_name(position).and_then(|name| body.attractor_named(name)) else { continue };
        let piece = cache.entry(mesh).or_insert_with(|| crate::load_model_attached(db, Id { kind: 0xf6951, instance: mesh }).ok());
        if let Some(piece) = piece {
            // (a mesh worn with another texture than its own is the database's, not its stand-in: `meshswap::original`)
            let original = if texture != 0 { crate::meshswap::original(mesh) } else { None };
            let mut worn = body.attach(bones, point, original.as_deref().unwrap_or(piece));
            if texture != 0 {
                for part in &mut worn {
                    part.material.textures = vec![(0xf6954, texture)];
                }
            }
            if let (mao_net::n3::HEAD_REPLACED, Some(face)) = (position, &face) {
                for part in worn.iter_mut().filter(|p| p.name.contains("face")) {
                    part.material = face.clone();
                }
            }
            parts.extend(worn);
        }
    }
    parts
}

/// The parts of a movement animation: the original's walk and run animations carry `loopstart` and `loopend`
/// notes: from the start to `loopstart` is the first step, between the notes is the cycle, the rest is the stop.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stage {
    Idle,
    Start,
    Loop,
}

#[derive(Clone, Copy)]
struct Motion {
    stage: Stage,
    action: mao_formats::appearance::Action,
    /// How far into the stage, in the animation's ms (advanced at the playback rate).
    clock: f32,
    tick: Instant,
}

/// How long a jump is in the air (twice the rise time) and how long the landing plays, in ms.
const AIR_MS: f32 = 1400.0;
const LAND_MS: f32 = 350.0;

/// The body layers a movement animation claims from the animations of lower priority (an attack's swing, at -2): none.
/// Gamecode's FUN_1006c370 hands `SetAnimation` the layer of the movement's action (its `local_c`, through the animation
/// system's FUN_1003c5a4 and FUN_1003bf8c to FUN_10010929's `param_7`), which FUN_1003ca14 zeroes and FUN_10010cc2 sets
/// to `~mask & 3`: nothing for a walk, a run, an idle, a swim or a weapon's stance, whose mask in the action table is 3.
/// So a swing plays on every track of the body over the movement, the legs too, faded in and out by the stack. (The 2
/// FUN_1006c370 also passes, its `local_14`, is no layer: it is the range FUN_10010929 plays, `loopstart` to `loopend`.
/// Until 2026-12-22 it was taken for the layer: the movement kept the spine, the arms and the head, and a player's
/// swing moved the legs alone.)
const MOVEMENT_CLAIMS: u32 = 0;

/// The action a character on a vehicle body (a board's or bike's NPC template) asks its body's set for `ms` into a jump,
/// as the character's vehicle does for any body: the jump's start (FUN_1006dcdb) plays 0x9c when the movement status
/// says no move ahead or back (its +8 at 1; a sidestep alone is none) and 0x9d otherwise (FUN_1006d8f6, looping
/// until the landing), whose variants are a hoverboard's three tricks; the landing (FUN_1006dd6a) by the
/// movement mode (+4): 0xb9 walking, 0xba running, and with no move ahead or back 0xbb (or 0xb9 when its +0x10 is 2,
/// not followed here: what that field holds was not read), a board's run. None once landed. The times in the air and
/// of the landing are the client's own, as for a player's jump (`AIR_MS`, `LAND_MS`).
fn vehicle_jump_action(ms: f32, moving: Option<mao_formats::appearance::Action>) -> Option<u32> {
    use mao_formats::appearance::Action::{Run, RunBack, StrafeLeft, StrafeRight};
    let ahead = moving.filter(|a| !matches!(a, StrafeLeft | StrafeRight));
    if ms < AIR_MS {
        Some(if ahead.is_some() { 0x9d } else { 0x9c })
    } else if ms < AIR_MS + LAND_MS {
        Some(match ahead {
            Some(Run | RunBack) => 0xba,
            Some(_) => 0xb9,
            None => 0xbb,
        })
    } else {
        None
    }
}

/// The playback rate of a movement animation, as the original's FUN_1007009f: the calibration factor of the mesh and animation
/// (`Setupf/animcalibration.txt`), times 100 over the character's scale (stat 360), times the speed over the action's reference
/// speed; over 1.3 it is held at 1.3 when the character moves faster than 4 units a second.
fn movement_rate(calibration: f32, scale: f32, speed: f32, reference: f32) -> f32 {
    let rate = calibration * (100.0 / scale.max(1.0)) * (speed / reference);
    if rate > 1.3 && speed > 4.0 {
        1.3
    } else {
        rate
    }
}

/// Swimming's speed (`CharVehicle_t` in mode 4, FUN_1006f9eb): `RunSpeed / 440 + 3` (`_DAT_10161ab0`, `_DAT_1015e6dc`) within
/// 1.5 and 8 (`_DAT_1015e7ac`, `_DAT_10161a78`), the run speed falling off at low health as running's does.
pub(crate) fn swim_speed(stats: &BTreeMap<u32, i64>) -> f32 {
    let stat = |n: u32| stats.get(&n).copied().unwrap_or(0) as f32;
    let (run_speed, health, max_health) = (stat(156), stat(27), stat(1));
    let ratio = if max_health > 0.0 { health / (max_health * 0.15) } else { 1.0 };
    let effective = if ratio < 1.0 { ratio * (run_speed + 1000.0) - 1000.0 } else { run_speed };
    (effective * 0.002_272_727_3 + 3.0).clamp(1.5, 8.0)
}

/// How near a door's place a report starts a teleport try (see the touch test).
const DOOR_REACH: f32 = 0.5;

/// The vehicle's liquid test (`Vehicle_t::EnsureSurfaceAlignment`): the feet within this of the surface count as in it, the
/// water must be deeper than this to swim, and a swimmer's feet are held this far under the surface.
const SWIM_ABOVE: f32 = 0.1;
const SWIM_DEPTH: f32 = 1.19;
const SWIM_SINK: f32 = 0.01;

/// How far a flying vehicle's body is lifted as flight starts (FUN_1006e4f8's `SetRelPos` by `_DAT_1015e0e4`).
const FLY_LIFT: f32 = 0.5;

/// The effect a character switched to fly mode makes, and the colour it is given (FUN_1006e4f8: `CreateEffect2(2000)`,
/// `SetColor(0xfff0e0ff)`).
const FLY_FLASH: i32 = 2000;
const FLY_FLASH_COLOUR: u32 = 0xfff0e0ff;

/// A craft's body scale (`World::crafts`: the `Scale` stat in hundredths, `SetBodyScale`), applied before its place as a
/// creature's own scale is.
fn craft_scale(percent: u32) -> mao_formats::model::Matrix {
    let k = percent as f32 / 100.0;
    [k, 0.0, 0.0, 0.0, 0.0, k, 0.0, 0.0, 0.0, 0.0, k, 0.0, 0.0, 0.0, 0.0, 1.0]
}

/// Walking's speed (`CharVehicle_t` in mode 2, FUN_1006f9eb: `_DAT_1015e7ac`). Sneaking (mode 6) takes the same: FUN_1006f9eb has
/// no case of its own for it and falls to walking's (`LAB_1006fd78`), forwards and backwards alike.
const WALK_SPEED: f32 = 1.5;

/// A character's movement mode as `CharVehicle_t` keeps it (FUN_10070a2f): walking (2), running (3), swimming (4), sneaking (6),
/// flying (7).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Mode {
    Walk,
    Run,
    Swim,
    Sneak,
    Fly,
}

/// The movement animation of a character (FUN_1006c370), `None` standing in a plain mode: swimming plays `swim` or `idle-swim`;
/// in the walking, running and sneaking modes a sidestep its `walk-left`/`walk-right` (0x86, 0x87); sneaking plays the sneak
/// action (0x66) moving, backwards too (the original plays it reversed), and standing; else backing the back animations and
/// moving the walk or the run. Flying plays the fly action (0xb3 `hover-norm`) whatever the character does: the switch to
/// the mode starts it (FUN_1006e4f8), the standing chooser FUN_1006c5ae plays it instead of asking FUN_1006c370, and the
/// forward, back and sidestep starts set nothing in mode 7 (FUN_1006ef8d, FUN_1006f122).
fn movement_action(mode: Mode, moving: bool, strafe: i8, backing: bool) -> Option<mao_formats::appearance::Action> {
    use mao_formats::appearance::Action;
    match strafe {
        _ if mode == Mode::Fly => Some(Action::Hover),
        _ if mode == Mode::Swim => Some(if moving { Action::Swim } else { Action::IdleSwim }),
        -1 if moving => Some(Action::StrafeLeft),
        1 if moving => Some(Action::StrafeRight),
        _ if mode == Mode::Sneak => Some(if moving { Action::Sneak } else { Action::SneakStand }),
        _ if !moving => None,
        _ if backing => Some(if mode == Mode::Run { Action::RunBack } else { Action::WalkBack }),
        _ => Some(if mode == Mode::Run { Action::Run } else { Action::Walk }),
    }
}

/// Whether a held action's animation loops rather than stopping at its end: the ground's idle, 0xd7 `idle-ground` (or a
/// creature's own for it), which the original plays as the idle of the sitting-on-the-ground mode 8 (FUN_1006c5ae through
/// FUN_1003c6f3, with the endless count a movement's cycle has); deaths, sitting down (0xd5) and lying down are played once
/// and held.
fn held_loops(action: u32) -> bool {
    action == 0xd7
}

/// Whether [`movement_action`]'s animation plays backwards: FUN_1006c370, moving against the facing (FUN_10070a37 = 2) in the
/// sneaking mode, plays the sneak action with its reverse flag set (the fourth argument of the controller's play, +0x18);
/// the walking and running modes have back animations of their own (0x88, 0xde) and clear it.
fn movement_backwards(mode: Mode, moving: bool, strafe: i8, backing: bool) -> bool {
    mode == Mode::Sneak && moving && strafe == 0 && backing
}

/// One step of the character's vehicle (`Vehicle_t::Run`'s FUN_1000e3d3 with `CharVehicle_t`'s steering FUN_10071537): the
/// horizontal velocity after `dt` seconds pushed along the facing (`walk` 1 forwards, −1 back) with the force
/// `2 × mass × top`, kept within `top`; none pushed, or the push turned round since the last step (`pushed`), halts it.
fn vehicle_step(velocity: [f32; 2], heading: f32, walk: i8, pushed: i8, top: f32, dt: f32) -> [f32; 2] {
    if walk == 0 || walk != pushed {
        // (`Vehicle_t::Halt`, or `SetDirection` turning round; a start from rest pushes from nothing)
        if walk == 0 {
            return [0.0; 2];
        }
        return vehicle_step([0.0; 2], heading, walk, walk, top, dt);
    }
    let accel = 2.0 * top * walk as f32;
    let mut v = [velocity[0] + heading.sin() * accel * dt, velocity[1] + heading.cos() * accel * dt];
    let speed = (v[0] * v[0] + v[1] * v[1]).sqrt();
    if speed > top {
        v = [v[0] * top / speed, v[1] * top / speed];
    }
    v
}

/// The character's velocity after its vehicle was turned to `heading` (`Vehicle_t::SetRelRot`, Vehicle.dll 0x1000d11d,
/// which the mouse's turn reaches through N3.dll's `n3Dynel_t::VehicleForwardUpdate`): the speed kept, along the new
/// forward times the way it is pushed (`+0x90`, 1 forwards, −1 back). The turn keys' rotation steering (`Run`'s result 4,
/// FUN_100014c3 on `+0x64`) turns the velocity by the same turn, which comes to the same for a velocity along the facing.
/// So a running character's path turns the moment its body does. Until 2026-12-04 the velocity was only pushed along the
/// new facing and swung round over half a second or more (the user: a delay from the mouse to the character's turn).
fn vehicle_turned(velocity: [f32; 2], heading: f32, pushed: i8) -> [f32; 2] {
    let speed = (velocity[0] * velocity[0] + velocity[1] * velocity[1]).sqrt() * pushed as f32;
    [heading.sin() * speed, heading.cos() * speed]
}

/// Whether something worn lets the character fly (`grants` by its template), for the client's own reading of flight.
/// A move is shown in the list at once and taken back when the server refuses it (`World::moves_asked`); flight goes
/// by where each item was before the moves still asked, the place the server has agreed to. So a flying item put on
/// lifts the character only when the server has taken the move, and one taken off sets it down only then. (Read from
/// the list as shown, the character took off, was refused a second later and fell back: the user's jetpack of
/// 2026-11-15, five times over. The original flies when the server's spell list says so, which comes after the move.)
fn worn_flight(worn: &[inventory::Entry], asked: &[(u32, u32, bool)], grants: &mut dyn FnMut(u32) -> bool) -> bool {
    // (an item at a move's `to` came from its `from`; with a swap, the one now at `from` came from `to`)
    let agreed = |slot: u32| asked.iter().find_map(|&(from, to, swapped)| if slot == to { Some(from) } else if swapped && slot == from { Some(to) } else { None }).unwrap_or(slot);
    worn.iter().filter(|e| agreed(e.slot) < inventory::BACKPACK_FIRST).any(|e| grants(e.low_id))
}

/// The mouse's steering for one pass, as `N3Msg_MouseMovement` (Gamecode 0x100196b3) and `N3Msg_EndMouseMovement`
/// (0x10019aa0) have it: `side` is the turn the mouse has the character on (-1 left, 1 right, 0 none) and `steered`
/// how far the mouse turned it this pass (positive to the right; `None` when the mouse does not steer). The side
/// after it, and the movement message to send: the mouse turn's start as the side changes, the side's stop when
/// the steering ends, nothing while it goes on the same way. (The original counts a movement straight up or down as
/// one to the right; this goes by the turn alone.)
fn mouse_turn(side: i8, steered: Option<f32>) -> (i8, Option<u8>) {
    use mao_net::n3::movement;
    match steered {
        Some(turn) if turn > 0.0 && side != 1 => (1, Some(movement::MOUSE_TURN_RIGHT_START)),
        Some(turn) if turn < 0.0 && side != -1 => (-1, Some(movement::MOUSE_TURN_LEFT_START)),
        Some(_) => (side, None),
        None if side == 1 => (0, Some(movement::TURN_RIGHT_STOP)),
        None if side == -1 => (0, Some(movement::TURN_LEFT_STOP)),
        None => (0, None),
    }
}

/// The movement message for the turn keys changing from `before` to `now` (-1 left, 1 right, 0 neither): the new
/// turn's start, else the stop of the one that ended (`movement::TURN_RIGHT_START` has the original's numbers).
fn turn_message(before: i8, now: i8) -> u8 {
    use mao_net::n3::movement;
    match (before, now) {
        (_, -1) => movement::TURN_LEFT_START,
        (_, 1) => movement::TURN_RIGHT_START,
        (-1, _) => movement::TURN_LEFT_STOP,
        _ => movement::TURN_RIGHT_STOP,
    }
}

/// The course of one's own death, as the original's `CharDie_t` runs it each frame (Gamecode FUN_1007bad5): it waits
/// for the death's animation to play out (FUN_1003c6e7 of its handle), then makes an effect on the client's own
/// character (3000: taken here for the white the world fades to, a guess) and counts three seconds (`_DAT_1015e6dc`),
/// then sends `CharacterAction` 0x98 ([`mao_net::n3::DIE`]) and is done. The server answers with the character set
/// down where it comes back to life; a client that never sends it lies dead for a minute (the user's log of
/// 2026-11-15: dead at 98.77 s, moved at 158.60 s).
#[derive(Default)]
struct OwnDeath {
    died: Option<Instant>,
    played: Option<Instant>,
    told: bool,
}

#[derive(Debug, PartialEq)]
enum DeathStep {
    Nothing,
    /// The death has played out: the white begins.
    Whiten,
    /// Three seconds on: the server is told.
    Tell,
}

impl OwnDeath {
    /// The seconds between the death played out and the word to the server.
    const WAIT: Duration = Duration::from_secs(3);
    /// A death whose animation is not known to have ended counts as played out after this long (this client's own:
    /// a character with no death animation, or one that is not drawn).
    const UNSEEN: Duration = Duration::from_secs(6);

    /// A frame: `dead` while the character lies dead, `played` whether its death's animation has run to its end (none
    /// while none is posed).
    fn step(&mut self, dead: bool, played: Option<bool>, now: Instant) -> DeathStep {
        if !dead {
            *self = OwnDeath::default();
            return DeathStep::Nothing;
        }
        let died = *self.died.get_or_insert(now);
        match self.played {
            None if played == Some(true) || now.duration_since(died) >= Self::UNSEEN => {
                self.played = Some(now);
                DeathStep::Whiten
            }
            Some(at) if !self.told && now.duration_since(at) >= Self::WAIT => {
                self.told = true;
                DeathStep::Tell
            }
            _ => DeathStep::Nothing,
        }
    }
}

/// The movement keys of a seated character: forward, back, the sidesteps and the jump do nothing (it neither moves nor
/// stands up for them; the turn keys are left as they are).
fn seated_keys(_forward: bool, _back: bool, _strafe: i8, _jump: bool) -> (bool, bool, i8, bool) {
    (false, false, 0, false)
}

/// How fast the character turns by key (radians a second), as FUN_1006ca4f sets `CharVehicle_t`'s +0x368: `TurnSpeed`
/// (stat 267) / 11000, halved while moving; without the stat 3.5 standing and 1.5 moving.
/// A cast under way, for the caster's casting animations as the original's casting state plays them (`CharCastNano_t`,
/// Gamecode FUN_1007b5cd and its frame FUN_1007b1e3): while the cast gathers it loops the nano's `GatherAbstractAnim`
/// (stat 376), then, the cast done, it stops that (FUN_1003c6cb: the loop count set to 1, so the lap under way ends) and
/// plays the nano's `CastSelfAbstractAnim` (378) at itself or `CastTargetAbstractAnim` (377) at another once. No nano
/// template has the three stats, so they are the defaults every item starts with (FUN_10086142): 0xcb `spell-sys`,
/// 0xca `spell-self` and 0xc9 `spell-dir`. Until 2026-11-21 the client played only the last of them, once, as the cast
/// began, and stood idle through the rest of the cast (the tester: "no animation when casting nano, arms just don't
/// seem to move").
#[derive(Clone, Copy, Debug, PartialEq)]
struct CastAnimation {
    /// Cast at the caster itself.
    at_self: bool,
    began: Instant,
    /// How long the cast gathers.
    seconds: f32,
}

/// How long after its cast's end a cast's release is kept for its animation to play out (the release is set once).
const CAST_RELEASE_KEPT: Duration = Duration::from_secs(5);

impl CastAnimation {
    /// The animation the cast has the caster play at `now`: its name, when it began (a new beginning sets it anew on the
    /// stack) and whether it loops; none once the release is over.
    fn at(&self, now: Instant) -> Option<(&'static str, Instant, bool)> {
        let release = self.began + Duration::from_secs_f32(self.seconds.max(0.0));
        if now < release {
            Some(("spell-sys", self.began, true))
        } else if now < release + CAST_RELEASE_KEPT {
            Some((if self.at_self { "spell-self" } else { "spell-dir" }, release, false))
        } else {
            None
        }
    }
}

/// Another character's movement as its movement messages (CharDCMove) leave it. The original's handler of the message
/// (Gamecode FUN_1006bd94 → FUN_1006c20f) puts the character at the message's place and turn, keeps where it was drawn
/// (`UpdateReconcilePos`), and, while the character's stat 224 has bit 4 (bit 2: the turns 9 to 0xe only), runs the
/// movement's transition on it (FUN_1006f51b, the table of FUN_1006cb58) as on one's own; its vehicle then moves it
/// between messages as one's own moves. A moving player sends a message only as its movement changes and a full report
/// after 5 s without one, so a client that only set the characters at the messages' places showed them standing and then
/// jumping metres on: the tester's "other characters teleport around, very choppy when moving" (2026-11-21).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct OtherMove {
    /// Forward (1), backward (-1) or neither, as the transitions 1 to 4 leave it.
    walk: i8,
    /// Sideways right (1), left (-1) or neither (5 to 8).
    strafe: i8,
    /// A key turn under way, right (1) or left (-1), at the turn rate: the mouse's starts (10, 0xd) turn at none
    /// (`MouseTurnRightStartTransitionAction_t` sets the rate 0, FUN_1006dad9; the messages bring its heading).
    turn: i8,
    /// The last message's place and time, and whether the character moved from there (for `measured`).
    last: Option<([f32; 3], Instant, bool)>,
    /// The speed the last two messages of a move were apart at, for a character whose `RunSpeed` was never told.
    measured: Option<f32>,
}

impl OtherMove {
    /// The movement transition `kind` (FUN_1006cb58's cases): a start sets its direction, its stop ends only that
    /// direction (2 only going forward, 4 only going back, 6 only going right, 8 only going left, 11 only turning right,
    /// 14 only turning left); the full stop (0x15) and being frozen, sitting, sleeping or lounging end everything.
    fn transition(&mut self, kind: u8) {
        match kind {
            1 => self.walk = 1,
            2 if self.walk == 1 => self.walk = 0,
            3 => self.walk = -1,
            4 if self.walk == -1 => self.walk = 0,
            5 => self.strafe = 1,
            6 if self.strafe == 1 => self.strafe = 0,
            7 => self.strafe = -1,
            8 if self.strafe == -1 => self.strafe = 0,
            9 => self.turn = 1,
            12 => self.turn = -1,
            10 | 13 => self.turn = 0,
            11 if self.turn >= 0 => self.turn = 0,
            14 if self.turn <= 0 => self.turn = 0,
            0x15 | 0x17 | 0x1e | 0x21 | 0x22 => (self.walk, self.strafe, self.turn) = (0, 0, 0),
            _ => {}
        }
    }

    /// A movement message of `kind` that put the character at `at`: its transition, and the speed it went at since the
    /// last one when it moved all the way between them (a second or more apart, within 0.5 and 20 a second).
    fn heard(&mut self, kind: u8, at: [f32; 3], now: Instant) {
        if let Some((before, then, true)) = self.last {
            let seconds = now.duration_since(then).as_secs_f32();
            let speed = ((at[0] - before[0]).powi(2) + (at[2] - before[2]).powi(2)).sqrt() / seconds.max(1e-3);
            if seconds >= 1.0 && (0.5..20.0).contains(&speed) {
                self.measured = Some(self.measured.map_or(speed, |old| 0.5 * old + 0.5 * speed));
            }
        }
        let was = self.moving();
        self.transition(kind);
        self.last = Some((at, now, was && self.moving()));
    }

    fn moving(&self) -> bool {
        self.walk != 0 || self.strafe != 0
    }

    /// The movement an announcement's status gives (`EntityInfo::move_status`): walking (state 2) forward (1) or back
    /// (2), sidestepping (2) left (3) or right (4); a turn under way is not taken (its rate is not in the status).
    fn announced(&mut self, status: [u8; 4]) {
        self.walk = match (status[0], status[1]) {
            (2, 1) => 1,
            (2, 2) => -1,
            _ => 0,
        };
        self.strafe = match (status[2], status[3]) {
            (2, 4) => 1,
            (2, 3) => -1,
            _ => 0,
        };
    }

    /// The step over `dt` seconds for a character facing `heading` (0 along +z, growing towards +x) at the speeds
    /// `forward` and `back`: along the facing, the sidestep across it at the forward speed, together no faster than that
    /// (as one's own vehicle steps). The step in x and z.
    fn step(&self, heading: f32, forward: f32, back: f32, dt: f32) -> [f32; 2] {
        let along = match self.walk {
            1 => forward,
            -1 => -back,
            _ => 0.0,
        };
        let side = self.strafe as f32 * forward;
        let (mut vx, mut vz) = (heading.sin() * along + heading.cos() * side, heading.cos() * along - heading.sin() * side);
        let total = (vx * vx + vz * vz).sqrt();
        if total > forward && total > 0.0 {
            (vx, vz) = (vx * forward / total, vz * forward / total);
        }
        [vx * dt, vz * dt]
    }
}

/// Where another character is drawn while it catches up with the place a movement message put it at: the original's
/// `n3VisualDynel_t::Run` (N3.dll 0x100196bd) eases its reconcile point (the place it was drawn at when the message came,
/// `UpdateReconcilePos` 0x10019414) a fifth of the way to the character's place each frame (0.8 and 0.2,
/// `_DAT_1003d9c4`, `_DAT_1003ce50`) and draws it there, while the two are under 35 apart (1225, the squares compared) and
/// at least 0.2 (0.04); nearer it is dropped and the character drawn at its place, further it is drawn at its place. The
/// share is taken per sixtieth of a second (`camera::keep_for`), as the camera's smoothing is. None: drawn at `at`.
fn reconcile(drawn: [f32; 3], at: [f32; 3], dt: f32) -> Option<[f32; 3]> {
    let d2 = (0..3).map(|k| (drawn[k] - at[k]).powi(2)).sum::<f32>();
    if !(0.04..1225.0).contains(&d2) {
        return None;
    }
    let keep = crate::camera::keep_for(0.8, dt * crate::camera::ORIGINAL_FPS);
    Some([0, 1, 2].map(|k| drawn[k] * keep + at[k] * (1.0 - keep)))
}

fn turn_rate(stats: &BTreeMap<u32, i64>, moving: bool) -> f32 {
    match stats.get(&267).copied().unwrap_or(0) {
        0 if moving => 1.5,
        0 => 3.5,
        s if moving => s as f32 / 11000.0 * 0.5,
        s => s as f32 / 11000.0,
    }
}

/// The stats the movement's speeds are worked out from, as the original reads them (FUN_1006f2fc): `RunSpeed` (0x9c), the
/// greatest health (1) and the health (0x1b) in mode 3 (`derived::mode3_one`: what is trained and what the worn items,
/// perks and programs add, less the shock; not the attributes' trickle, which only the windows' value has). Until
/// 2026-11-15 the stored values were used, and a vehicle's `RunSpeed` did nothing; until 2026-11-18 the trickle was added.
pub(crate) fn moving_stats(stats: &BTreeMap<u32, i64>, modifiers: &BTreeMap<u32, i64>) -> BTreeMap<u32, i64> {
    // (mode 3, FUN_1006f2fc: no trickle on `RunSpeed`; until 2026-11-18 the windows' value with it, which ran faster)
    [(156, crate::derived::mode3_one(stats, modifiers, 156)), (1, crate::derived::mode3_one(stats, modifiers, 1)), (27, crate::derived::mode3_one(stats, modifiers, 27))].into()
}

/// The speeds a character moves at, in units a second, as `CharVehicle_t` sets them (FUN_1006f9eb, FUN_1006f2fc): running
/// forward `RunSpeed / 275 + 5` within 1.5 and 13, running backwards `RunSpeed / 392.86 + 3` within 1.05 and 9.1, where
/// `RunSpeed` (stat 156) falls off below 15% health (`ratio * (RunSpeed + 1000) - 1000`); walking is 1.5.
pub(crate) fn movement_speeds(stats: &BTreeMap<u32, i64>) -> (f32, f32) {
    let stat = |n: u32| stats.get(&n).copied().unwrap_or(0) as f32;
    let (run_speed, health, max_health) = (stat(156), stat(27), stat(1));
    let ratio = if max_health > 0.0 { health / (max_health * 0.15) } else { 1.0 };
    let effective = if ratio < 1.0 { ratio * (run_speed + 1000.0) - 1000.0 } else { run_speed };
    ((effective / 275.0 + 5.0).clamp(1.5, 13.0), (effective / 392.857_1 + 3.0).clamp(1.05, 9.1))
}

/// A running creature's speed: [`movement_speeds`]' forward run for its announced `RunSpeed` and, when known, its health
/// and maximum (below 15% of it the speed falls off, FUN_1006f2fc; unknown, no fall).
fn creature_run_speed(run_speed: u16, health: Option<(i64, i64)>) -> f32 {
    let (now, max) = health.unwrap_or((0, 0));
    movement_speeds(&BTreeMap::from([(156, run_speed as i64), (27, now), (1, max)])).0
}

/// The speed a flying character moves at, in units a second (FUN_1006f9eb's case of mode 7): `RunSpeed / 275 + 7`
/// (0x10161ac0 on the reference speed 0x10161a84), 15 when over 15 (0x10161ab8, 0x10161a80) and at least 1.5 (0x1015e7ac),
/// with the same `RunSpeed` (stat 156, falling off below 15% health, FUN_1006f2fc) as running. The case does not ask the
/// direction (FUN_10070a37), so backwards is as fast as forwards, and the sidesteps take the mode's speed too.
pub(crate) fn fly_speed(stats: &BTreeMap<u32, i64>) -> f32 {
    let stat = |n: u32| stats.get(&n).copied().unwrap_or(0) as f32;
    let (run_speed, health, max_health) = (stat(156), stat(27), stat(1));
    let ratio = if max_health > 0.0 { health / (max_health * 0.15) } else { 1.0 };
    let effective = if ratio < 1.0 { ratio * (run_speed + 1000.0) - 1000.0 } else { run_speed };
    (effective / 275.0 + 7.0).clamp(1.5, 15.0)
}

impl Characters {
    fn new(db: Arc<ResourceDatabase>) -> Result<Characters, String> {
        use mao_formats::resource::Id;
        let get = |kind: u32, instance: u32| db.get(Id { kind, instance }).map_err(|e| e.to_string())?.ok_or_else(|| format!("no object {kind:#x}:{instance:#x}"));
        let index = mao_formats::instances::Instances::parse(&get(0xf424a, 1)?).map_err(|e| e.to_string())?;
        let _ = get;
        let head_meshes = index.iter().filter(|(kind, name, _)| *kind == 0xf6951 && is_head_name(name)).map(|(_, _, instance)| instance).collect();
        let head_races = index.iter().filter(|(kind, name, _)| *kind == 0xf6951 && is_head_name(name)).map(|(_, name, instance)| (instance, crate::bareskin::race_of_head(name))).collect();
        let head_bodies = index.iter().filter(|(kind, name, _)| *kind == 0xf6951 && is_head_name(name)).filter_map(|(_, name, instance)| Some((instance, crate::bareskin::body_of_head(name)?))).collect();
        Ok(Characters { head_meshes, head_races, head_bodies, creature_body: None, build: 1, robe: 0, backwards: false, crawling: false, db, index, anims: Default::default(), ids: Default::default(), prop_picks: Default::default(), bodies: Default::default(), creatures: Default::default(), lying: Default::default(), mesh_templates: None, creature_anims: Default::default(), motions: Default::default(), segment: 0, stacks: Default::default(), anims_by_id: Default::default(), notes: Vec::new(), movement_keys: Default::default(), movement_handles: Default::default(), socials_started: Default::default(), social_loops: Default::default(), social_looping: false, swings_started: Default::default(), drawn: Default::default(), wielded: Default::default(), props: Default::default(), statics: Default::default(), vehicles: Default::default(), frames: Default::default(), fire_points: Default::default(), blade_shapes: Default::default(), blade_tints: [None; 2], cat_parts: Default::default(), unseen: false, shapes: Default::default(), creature_fight: Default::default(), creature_fought: Default::default(), creature_last: Default::default() })
    }

    /// Whether a character standing at `position` (the server's frame) is to be made in full: it is in the view, or it has
    /// not been drawn as this yet, so that its textures are read when it arrives and its size is known.
    fn looked_at(&mut self, id: u32, drawn: Drawn, position: [f32; 3], view: Option<&crate::sight::View>) {
        let shape = self.shapes.get(&id).filter(|s| s.0 == drawn);
        self.unseen = matches!((view, shape), (Some(view), Some((_, size, _))) if !view.sees([position[0], position[2], position[1]], size.height.max(size.top).max(size.reach) + 1.0));
    }

    /// A machine's or door's model as the mouse meets it at a moment of its animation: every part where the animation
    /// has it (`picking::PickMesh::posed`). Kept by model and moment: the doors standing shut share one, and a swinging
    /// one makes one a frame while it swings (the lot is dropped when it has grown).
    fn prop_pick_at(&mut self, mesh: u32, time: f32) -> Option<Arc<crate::picking::PickMesh>> {
        let key = (mesh, time.to_bits());
        if let Some(kept) = self.prop_picks.get(&key) {
            return Some(kept.clone());
        }
        let posed = {
            let (parts, anims) = self.prop_parts(mesh)?;
            Arc::new(crate::picking::PickMesh::posed(parts.iter().zip(anims).map(|(p, a)| (p, a.as_ref().map_or(p.world, |a| a.world_at(time).0)))))
        };
        if self.prop_picks.len() >= 512 {
            self.prop_picks.clear();
        }
        self.prop_picks.insert(key, posed.clone());
        Some(posed)
    }

    /// The parts of a machine's model (Y-up local space), loaded once.
    fn prop_parts(&mut self, mesh: u32) -> Option<&(Vec<Part>, Vec<Option<mao_formats::model::Animated>>)> {
        let db = self.db.clone();
        self.props
            .entry(mesh)
            .or_insert_with(|| {
                crate::load_model_dynel_animated(&db, mao_formats::resource::Id { kind: 0xf6951, instance: mesh }).ok().map(|(m, a)| {
                    // (only the animations that move anything are kept)
                    let a = a.into_iter().map(|a| a.filter(|a| a.moves())).collect();
                    (m.parts, a)
                })
            })
            .as_ref()
    }

    /// Whether a character's death has played out: its movement is the death's (segment 9, held at its end) and has
    /// run its length (the original asks the animation's handle, FUN_1003c6e7). None while no death is posed for it.
    fn death_played(&self, id: u32) -> Option<bool> {
        if self.movement_keys.get(&id)?.1 != 9 {
            return None;
        }
        let handle = *self.movement_handles.get(&id)?;
        let (stack, _) = self.stacks.get(&id)?;
        Some(stack.entries.iter().find(|e| e.handle == handle).is_none_or(|e| e.elapsed >= (e.end - e.start).abs()))
    }

    /// A creature template whose body is this CAT mesh (the lowest numbered of them).
    fn template_of_mesh(&mut self, mesh: u32) -> Option<u32> {
        let db = self.db.clone();
        self.mesh_templates
            .get_or_insert_with(|| {
                let mut by_mesh = std::collections::HashMap::new();
                let mut ids: Vec<u32> = db.ids().map(|ids| ids.filter_map(Result::ok).filter(|i| i.kind == mao_formats::npc::TEMPLATE).map(|i| i.instance).collect()).unwrap_or_default();
                ids.sort_unstable();
                for id in ids {
                    let record = db.get(mao_formats::resource::Id { kind: mao_formats::npc::TEMPLATE, instance: id }).ok().flatten().and_then(|d| mao_formats::npc::Template::parse(&d));
                    if let Some(mesh) = record.and_then(|r| r.mesh) {
                        by_mesh.entry(mesh).or_insert(id);
                    }
                }
                by_mesh
            })
            .get(&mesh)
            .copied()
    }

    /// The parts of a creature or NPC from its template (the CAT mesh and
    /// animations its record names), in Y-up local space.
    /// A dead one (`dying`: the death's action) plays its death once and lies in its last pose: the template's animation for the
    /// action (FUN_1003cac9 asks the creature's own set), else along FUN_10010b3c's fallbacks (`die-knees` to `die-pain`).
    fn creature_parts(&mut self, id: u32, template: u32, action: mao_formats::appearance::Action, _phase: f32, rate: f32, textures: &[(String, u32)], clothes: &[(String, u32)], deform: Option<(&mao_formats::gfx::Deform, f32)>, dying: Option<u32>, swing: Option<(u32, u32, Instant, u32, u32)>, gear: &[(u8, u32, u32)]) -> Option<Vec<Part>> {
        use mao_formats::resource::Id;
        // (whether it swings an attack now: its blade of light leaves an arc, `blade`)
        let swinging = swing.is_some_and(|s| s.2.elapsed().as_secs_f32() < crate::blade::SWING);
        let told_body = self.creature_body.take().filter(|body| (1..=4).contains(&body.0));
        let db = self.db.clone();
        let entry = self.creatures.entry(template).or_insert_with(|| load_template(&db, template));
        let (record, mesh, head) = entry.as_ref()?;
        // (an action with variants: the one this character picks, standing in for FUN_10045976's `rand()` at each start)
        let seed = id;
        // (a body with no idle for the ground, 0xd7, stands in its idle: FUN_1006c5ae in mode 8 plays 0xd7, else 0x78)
        let dying = dying.filter(|&a| a != 0xd7 || record.variant(0xd7, seed).is_some());
        let death = dying.and_then(|mut a| {
            for _ in 0..8 {
                if let Some(anim) = record.variant(a, seed) {
                    return Some((a, anim));
                }
                a = mao_formats::appearance::action_fallback(a);
                if a == 0 {
                    break;
                }
            }
            None
        });
        // (the first of the action's animations the database really holds)
        let mut chosen = None;
        // (in a fight a creature stands in its fight stance. The original makes an item of each of a creature's natural
        // weapons and gives it the stance's actions, FUN_1006b14c: class 0x1a the start 0x406, class 0x10 the idle 0x407,
        // class 0x1b the stop 0x408; FUN_1003cce2 loops the idle after the start for as long as the weapon is out)
        let fighting = death.is_none() && self.creature_fight.get(&id).copied().unwrap_or(false);
        let candidates = match death {
            Some(d) => vec![d],
            None => {
                let mut candidates = record.animation_candidates(action, seed);
                if fighting && action == mao_formats::appearance::Action::Idle {
                    if let Some(stance) = record.variant(0x407, seed) {
                        candidates.insert(0, (0x407, stance));
                    }
                }
                candidates
            }
        };
        for (key, id) in candidates {
            let loaded = self.creature_anims.entry(id).or_insert_with(|| {
                let anim = mao_formats::catanim::parse(&db.get(Id { kind: 0xf6953, instance: id }).ok()??).ok()?;
                let length = anim.tracks.iter().flat_map(|t| t.rotations.iter().map(|k| k.0)).fold(1.0f32, f32::max);
                Some((anim, length))
            });
            if loaded.is_some() {
                chosen = Some((key, id));
                break;
            }
        }
        // (no animation for the action along the original's fallbacks: FUN_1006c370 starts nothing, so the one playing goes
        // on; a creature that has played nothing yet starts in `start_candidates`, the client's own, a standing on its walk
        // held at the walk's first frame)
        let (mut started, mut kept) = (false, false);
        if death.is_none() {
            match chosen {
                Some(c) => {
                    self.creature_last.insert(id, c);
                }
                None => {
                    chosen = self.creature_last.get(&id).copied();
                    kept = chosen.is_some();
                    if chosen.is_none() {
                        for (key, anim) in record.start_candidates(action, seed) {
                            let loaded = self.creature_anims.entry(anim).or_insert_with(|| {
                                let a = mao_formats::catanim::parse(&db.get(Id { kind: 0xf6953, instance: anim }).ok()??).ok()?;
                                let length = a.tracks.iter().flat_map(|t| t.rotations.iter().map(|k| k.0)).fold(1.0f32, f32::max);
                                Some((a, length))
                            });
                            if loaded.is_some() {
                                (chosen, started) = (Some((key, anim)), true);
                                break;
                            }
                        }
                    }
                }
            }
        }
        let (key, anim_id) = chosen?;
        let anim_entry = self.creature_anims.get(&anim_id)?;
        let (anim, length) = anim_entry.as_ref()?;
        // (the original's calibration file says how fast each movement animation of a creature plays)
        let rate = rate * crate::effects::calibration(record.mesh.unwrap_or(0), anim_id);
        let hold = started && matches!(action, mao_formats::appearance::Action::Idle | mao_formats::appearance::Action::IdleSwim) && matches!(key, 100 | 101);
        self.anims_by_id.entry(anim_id).or_insert_with(|| (Arc::new(anim.clone()), *length));
        let length = *length;
        // (an attack swings as FUN_1006a782 makes it: a body with weapon attachment points (`Attractor03_lefthand`,
        // `HasWeaponAttractors`) the weapon's actions, one without `unarmed-rswing` (0x40a); the animation from the creature's own
        // set, one of the action's at random (FUN_1003cac9 → FUN_10045976), along FUN_10010b3c's fallbacks; once at priority −2 on the
        // action's layer, at its own speed: FUN_1006a782 sets the speed scale only for players, `[0x21c] == 0`)
        let swing = match swing {
            Some((weapon, slot, began, pick, class)) if death.is_none() && self.swings_started.get(&id) != Some(&began) => {
                let data = (weapon != NATURAL_WEAPON).then(|| db.get(Id { kind: mao_formats::item::TEMPLATE, instance: weapon }).ok().flatten()).flatten();
                let armed = mesh.attractor_named("Attractor03_lefthand").is_some();
                let actions = match &data {
                    Some(d) if armed => {
                        let a = mao_formats::item::weapon_actions(d, slot, class);
                        if a.is_empty() && class != 0xb { mao_formats::item::attack_actions(d, slot) } else { a }
                    }
                    // (a natural weapon on a body with the weapons' attachment points: FUN_1006a014 with FUN_1006a782's
                    // param 0 (FUN_1006ae3c) takes action 0xb, the attack, from the body's own animations, FUN_10045976(0xb))
                    None if armed && weapon == NATURAL_WEAPON => vec![0xb],
                    // (a body without the weapons' attachment points swings `unarmed-rswing` whatever it holds: FUN_1006a782.
                    // One with them whose attack names no natural weapon and holds no item: the same `unarmed-rswing`, a
                    // guess: the original swings only a weapon its place holds, FUN_100685bb, and where a creature's place
                    // gets one when its update lists none was not found.)
                    _ => vec![0x40a],
                };
                let mut found = None;
                if !actions.is_empty() {
                    let mut action = actions[pick as usize % actions.len()];
                    for _ in 0..8 {
                        let matches: Vec<u32> = record.animations.iter().filter(|x| x.0 == action).map(|x| x.1).collect();
                        if !matches.is_empty() {
                            found = Some((action, matches[pick as usize % matches.len()]));
                            break;
                        }
                        action = mao_formats::appearance::action_fallback(action);
                        if action == 0 {
                            break;
                        }
                    }
                }
                let found = found.and_then(|(action, anim)| {
                    let loaded = self.creature_anims.entry(anim).or_insert_with(|| {
                        let a = mao_formats::catanim::parse(&db.get(Id { kind: 0xf6953, instance: anim }).ok()??).ok()?;
                        let length = a.tracks.iter().flat_map(|t| t.rotations.iter().map(|k| k.0)).fold(1.0f32, f32::max);
                        Some((a, length))
                    });
                    let (a, length) = loaded.as_ref()?;
                    let speed = 1.0;
                    self.anims_by_id.entry(anim).or_insert_with(|| (Arc::new(a.clone()), *length));
                    let claims = mao_formats::appearance::action_name(action).map_or(0, |(_, mask)| (!mask & 3) as u32);
                    Some((anim, *length, claims, speed))
                });
                Some((began, found))
            }
            _ => None,
        };
        // (the stance's start as the fight begins and its stop as it ends, once, as a player's weapon is drawn and put away)
        let fought = self.creature_fought.insert(id, fighting);
        let flourish = match (fought, fighting) {
            (Some(false), true) => record.variant(0x406, seed),
            (Some(true), false) if death.is_none() => record.variant(0x408, seed),
            _ => None,
        }
        .and_then(|anim| {
            let loaded = self.creature_anims.entry(anim).or_insert_with(|| {
                let a = mao_formats::catanim::parse(&db.get(Id { kind: 0xf6953, instance: anim }).ok()??).ok()?;
                let length = a.tracks.iter().flat_map(|t| t.rotations.iter().map(|k| k.0)).fold(1.0f32, f32::max);
                Some((a, length))
            });
            let (a, length) = loaded.as_ref()?;
            self.anims_by_id.entry(anim).or_insert_with(|| (Arc::new(a.clone()), *length));
            Some((anim, *length))
        });
        // The creature's stack: its movement looping at priority 0 claiming no layer, as a player's ([`MOVEMENT_CLAIMS`]).
        let (stack, tick) = self.stacks.entry(id).or_insert_with(|| (Default::default(), Instant::now()));
        let flourish = flourish.map(|(anim, total)| {
            let handle = stack.set_animation(anim, 0, 1, MOVEMENT_CLAIMS, 0, 1.0, total);
            stack.set_time(handle, 0.0, total);
            total
        });
        let dt = tick.elapsed().as_secs_f32().min(0.5);
        *tick = Instant::now();
        // (the ground's idle, 0xd7, loops as an idle does: `held_loops`)
        let looped = death.is_some_and(|d| held_loops(d.0));
        let stack_key = (action, if death.is_some() && !looped { 9 } else { hold as u8 }, anim_id);
        // (a kept animation is not started again: it goes on as it plays)
        let stack_key = match self.movement_keys.get(&id) {
            Some(&playing) if kept && playing.2 == anim_id => playing,
            _ => stack_key,
        };
        if self.movement_keys.get(&id) != Some(&stack_key) {
            // (a death is held at its end: direction 3 plays it once and keeps the last frame)
            let handle = stack.set_animation(anim_id, 0, -1, MOVEMENT_CLAIMS, if death.is_some() && !looped { 3 } else { 0 }, 1.0, length);
            // (remains found lying are at the death's end from the first)
            let from = if death.is_some() && self.lying.contains(&id) { length } else { 0.0 };
            stack.set_time(handle, from, if hold { 0.0 } else { length });
            // (the standing animation waits for the start or the stop to play out, as a player's does)
            if let Some(played) = flourish {
                stack.set_delay(handle, (played - 300.0).max(0.0));
            }
            self.movement_keys.insert(id, stack_key);
            self.movement_handles.insert(id, handle);
        }
        if let Some(&handle) = self.movement_handles.get(&id) {
            stack.set_speed_scale(handle, rate.max(0.05));
        }
        if let Some((began, found)) = swing {
            if let Some((anim, total, claims, speed)) = found {
                let handle = stack.set_animation(anim, -2, 1, claims, 0, 1.0, total);
                stack.set_time(handle, 0.0, total);
                stack.set_speed_scale(handle, speed);
            }
            self.swings_started.insert(id, began);
        }
        stack.advance(dt);
        let anims = &self.anims_by_id;
        self.notes.extend(fired_notes(stack, anims).into_iter().map(|e| (id, e, Some(template))));
        let bones = stack.pose(mesh, &|a| anims.get(&a).map(|(anim, _)| anim.as_ref()));
        // (the attractors, then the bones the effects' locators 1000–1018 name: FUN_10105e6d)
        let fire = fire_frames(&db, &mut self.fire_points, mesh, &bones, gear);
        let fire = fire.into_iter().chain(blade_frames(&db, &mut self.blade_shapes, mesh, &bones, gear, self.blade_tints, swinging));
        self.frames.insert(id, mesh.attractor_frames(&bones).into_iter().chain(mesh.bone_frames(&bones)).chain([crate::effects::torso_frame(mesh)]).chain(fire).collect());
        if self.unseen {
            return Some(Vec::new());
        }
        let mut parts = mesh.skinned_model(&bones, 0xf6954).parts;
        if let Some((d, age)) = deform {
            crate::effects::deform_parts(&mut parts, d, age);
        }
        for part in &mut parts {
            let wanted = clothes.iter().chain(textures.iter()).find(|(n, i)| *i != 0 && n.eq_ignore_ascii_case(&part.material.name));
            if let Some((_, instance)) = wanted {
                part.material.textures = vec![(0xf6954, *instance)];
                mao_formats::catmesh::set_texture_alpha(&mut part.material, false);
            }
        }
        // (a humanoid's skin, for one with a head: its breed and sex as the server tells them, else as its head's file says; the
        // race by the head, else the template's: stats 4, 59, 89 and 64, FUN_100585bf)
        let head_mesh = gear.iter().find(|g| g.0 == 0 && self.head_races.contains_key(&g.1)).map(|g| g.1).or(Some(record.stat(64)).filter(|&h| h != 0));
        if let Some(head_mesh) = head_mesh {
            if let Some((breed, sex)) = told_body.or_else(|| self.head_bodies.get(&head_mesh).copied()) {
                let race = self.head_races.get(&head_mesh).copied().unwrap_or(record.stat(89) as u8);
                over_the_skin(&mut self.ids, &self.index, &mut parts, breed, sex, race);
            }
        }
        // (the meshes the creature's update lists are worn as a player's are, `wear`: a helmet in the head's place, with
        // which the template's own head is not drawn, what is in the hands, on the shoulders and the back. The Male
        // Watchers of Old Athen stood bare-headed: their update names `opifex_male_helmet_techarmour` for the head.)
        // A head the update lists in the head's place is the character's head (Gamecode FUN_100598bd sets stat 64 to it and
        // takes the one before off the head's place), so the template's own is not hung beside it: Arete's Pamela Borroel
        // showed her template's dark hair through her listed blonde head. (`vehicle_parts` has kept this rule.)
        let custom_head = gear.iter().any(|g| g.0 == mao_net::n3::HEAD_REPLACED || (g.0 == 0 && self.head_meshes.contains(&g.1)));
        self.cat_parts.insert(id, parts.len());
        if let (Some(head), Some(attractor), false) = (head, mesh.attractor_named("Attractor01_head"), custom_head) {
            parts.extend(mesh.attach(&bones, attractor, head));
        }
        parts.extend(wear(&db, &mut self.statics, mesh, &bones, gear));
        for p in &mut parts {
            p.world = model::IDENTITY;
        }
        Some(parts)
    }

    /// The vehicle body a vehicle program (`nano`) puts a character of this breed and sex on: the NPC template of its `ChangeMesh`
    /// spell whose criteria the body meets (`mao_formats::item::vehicle_template`). The character's own mesh is its body
    /// at the build and robe set (`body_instance`, the mesh stat 12 the spells' criteria test: a robed body rides a
    /// board of its own).
    fn vehicle(&mut self, nano: u32, breed: u8, sex: u8) -> Option<u32> {
        use mao_formats::resource::Id;
        let mesh = self.body_instance(breed, sex)?;
        let db = self.db.clone();
        *self.vehicles.entry((nano, mesh)).or_insert_with(|| {
            let data = db.get(Id { kind: 0xfde85, instance: nano }).ok()??;
            let template = mao_formats::item::vehicle_template(&data, &mao_formats::item::Body { breed: breed as u32, sex: sex as u32, mesh })?;
            db.get(Id { kind: mao_formats::npc::TEMPLATE, instance: template }).ok()?.map(|_| template)
        })
    }

    /// A player on a vehicle body (`template`, from [`Characters::vehicle`]), Y-up local space: the template's CAT mesh (the
    /// rider and board as one body, `Hoverboard_b_male.cir`) posed by the template's animations as a creature's are (its
    /// `Hoverboard_a_male_run_001.ani` for walking and running, `turn_left` / `turn_right` for the sidesteps, `runbackwards`,
    /// `idle_stand`), as the original does once `MonsterData` (359) names the template (FUN_10052686: FUN_100525f3 sets the
    /// template's stats on the character, among them its `Mesh` (12), so the body is the template's; the animations follow
    /// the template's list). The board's body has no head of its own: the rider keeps the character's head (and worn
    /// meshes) on the body's head attractor, and its clothes by material name.
    fn vehicle_parts(&mut self, id: u32, breed: u8, sex: u8, template: u32, moving: Option<mao_formats::appearance::Action>, jumped: Option<Duration>, speed: f32, scale: f32, textures: &[(String, u32)], clothes: &[(String, u32)], gear: &[(u8, u32, u32)], deform: Option<(&mao_formats::gfx::Deform, f32)>) -> Option<Vec<Part>> {
        use mao_formats::resource::Id;
        let db = self.db.clone();
        self.ensure_body(breed, sex);
        self.creatures.entry(template).or_insert_with(|| load_template(&db, template));
        let action = moving.unwrap_or(mao_formats::appearance::Action::Idle);
        // (a jump asks the body's own set, as a player's does: `vehicle_jump_action`; the board's are its tricks, the
        // bike has none and goes on with what plays)
        let jump = jumped.and_then(|since| vehicle_jump_action(since.as_secs_f32() * 1000.0, moving));
        let (candidates, start, mesh_id) = {
            let (record, _, _) = self.creatures.get(&template)?.as_ref()?;
            let candidates = match jump {
                Some(key) => record.variant(key, id).map(|anim| vec![(key, anim)]).unwrap_or_default(),
                None => record.animation_candidates(action, id),
            };
            (candidates, record.start_candidates(action, id), record.mesh.unwrap_or(0))
        };
        // (the first of the action's animations the database really holds; none along the original's fallbacks, the one
        // playing goes on, FUN_1006c370; none ever, the client's own start, `start_candidates`)
        let kept = candidates.is_empty();
        let candidates = match (kept, self.creature_last.get(&id)) {
            (false, _) => candidates,
            (true, Some(&last)) => vec![last],
            (true, None) => start,
        };
        let mut chosen = None;
        for (key, anim) in candidates {
            let loaded = self.creature_anims.entry(anim).or_insert_with(|| {
                let a = mao_formats::catanim::parse(&db.get(Id { kind: 0xf6953, instance: anim }).ok()??).ok()?;
                let length = a.tracks.iter().flat_map(|t| t.rotations.iter().map(|k| k.0)).fold(1.0f32, f32::max);
                Some((a, length))
            });
            if let Some((a, length)) = loaded {
                self.anims_by_id.entry(anim).or_insert_with(|| (Arc::new(a.clone()), *length));
                if !kept {
                    self.creature_last.insert(id, (key, anim));
                }
                chosen = Some((anim, *length));
                break;
            }
        }
        let (anim, length) = chosen?;
        // (the movement plays at the original's rate for the board's body and animation, FUN_1007009f)
        let rate = match action.reference_speed() {
            Some(reference) if moving.is_some() => movement_rate(crate::effects::calibration(mesh_id, anim), scale, speed, reference),
            _ => 1.0,
        };
        let (stack, tick) = self.stacks.entry(id).or_insert_with(|| (Default::default(), Instant::now()));
        let dt = tick.elapsed().as_secs_f32().min(0.5);
        *tick = Instant::now();
        // (the movement looping at priority 0 claiming no layer, as a player's and a creature's)
        let key = match self.movement_keys.get(&id) {
            // (a kept animation is not started again: it goes on as it plays)
            Some(&playing) if kept && playing.2 == anim => playing,
            // (the jump and the landing each start their animation anew, from its beginning)
            _ => (action, jump.map_or(20, |key| key as u8), anim),
        };
        if self.movement_keys.get(&id) != Some(&key) {
            let handle = stack.set_animation(anim, 0, -1, MOVEMENT_CLAIMS, 0, 1.0, length);
            stack.set_time(handle, 0.0, length);
            self.movement_keys.insert(id, key);
            self.movement_handles.insert(id, handle);
        }
        if let Some(&handle) = self.movement_handles.get(&id) {
            stack.set_speed_scale(handle, rate.max(0.05));
        }
        stack.advance(dt);
        let (_, mesh, _) = self.creatures.get(&template)?.as_ref()?;
        let anims = &self.anims_by_id;
        self.notes.extend(fired_notes(stack, anims).into_iter().map(|e| (id, e, Some(template))));
        let bones = stack.pose(mesh, &|a| anims.get(&a).map(|(anim, _)| anim.as_ref()));
        let k = (scale / 100.0).max(0.01);
        let mut world = model::IDENTITY;
        (world[0], world[5], world[10]) = (k, k, k);
        let fire = fire_frames(&db, &mut self.fire_points, mesh, &bones, gear);
        let fire = fire.into_iter().chain(blade_frames(&db, &mut self.blade_shapes, mesh, &bones, gear, self.blade_tints, false));
        let frames = mesh.attractor_frames(&bones).into_iter().chain(mesh.bone_frames(&bones)).chain([crate::effects::torso_frame(mesh)]).chain(fire).map(|(name, m)| (name, model::multiply(&m, &world))).collect();
        self.frames.insert(id, frames);
        if self.unseen {
            return Some(Vec::new());
        }
        let mut parts = mesh.skinned_model(&bones, 0xf6954).parts;
        if let Some((d, age)) = deform {
            crate::effects::deform_parts(&mut parts, d, age);
        }
        for part in &mut parts {
            let wanted = clothes.iter().chain(textures.iter()).find(|(n, i)| *i != 0 && n.eq_ignore_ascii_case(&part.material.name));
            if let Some((_, instance)) = wanted {
                part.material.textures = vec![(0xf6954, *instance)];
                mao_formats::catmesh::set_texture_alpha(&mut part.material, false);
            }
        }
        over_the_skin(&mut self.ids, &self.index, &mut parts, breed, sex, race_by_head(&self.head_races, gear).unwrap_or(1));
        let custom_head = gear.iter().any(|g| g.0 == mao_net::n3::HEAD_REPLACED || (g.0 == 0 && self.head_meshes.contains(&g.1)));
        self.cat_parts.insert(id, parts.len());
        if let (Some(Some((_, head, _))), Some(attractor), false) = (self.bodies.get(&(breed, sex, self.build, self.robe)), mesh.attractor_named("Attractor01_head"), custom_head) {
            parts.extend(mesh.attach(&bones, attractor, head));
        }
        parts.extend(wear(&db, &mut self.statics, mesh, &bones, gear));
        for p in &mut parts {
            p.world = world;
        }
        Some(parts)
    }

    /// The body's CAT mesh for the breed and sex at the build and robe set (`build`, `robe`): the first of the names the
    /// original asks for (Gamecode FUN_100585bf → FUN_1005853e, `appearance::body_names`) that the database has. Where
    /// it has none the original keeps the mesh the character had, at first the breed's plain body (FUN_10057a2e), which
    /// is what is taken here. (Stat 888's `_hires` / `_lores` bodies are in no database, so the detail is left at 0.)
    fn body_instance(&mut self, breed: u8, sex: u8) -> Option<u32> {
        let names = mao_formats::appearance::body_names(breed, sex, self.build, self.robe, 0).unwrap_or_default();
        names.iter().find_map(|name| self.find_cached(0xf6952, name)).or_else(|| self.find_cached(0xf6952, mao_formats::appearance::player_meshes(breed, sex)?.0))
    }

    /// The breed's and sex's body at the build and robe set, its default head and the head's attractor, loaded once.
    fn ensure_body(&mut self, breed: u8, sex: u8) {
        use mao_formats::resource::Id;
        let key = (breed, sex, self.build, self.robe);
        if self.bodies.contains_key(&key) {
            return;
        }
        let instance = self.body_instance(breed, sex);
        let db = self.db.clone();
        let index = &self.index;
        self.bodies.entry(key).or_insert_with(|| {
            let (_, head_name) = mao_formats::appearance::player_meshes(breed, sex)?;
            let body = mao_formats::catmesh::parse(&db.get(Id { kind: 0xf6952, instance: instance? }).ok()??).ok()?;
            // (breed 5's body has no head: head mesh 0, FUN_10057a2e)
            let head = match head_name {
                Some(head_name) => crate::load_model_attached(&db, Id { kind: 0xf6951, instance: index.find(0xf6951, head_name)? }).ok()?,
                None => Model { parts: Vec::new(), instances: Vec::new(), water: None, lod_groups: Vec::new() },
            };
            let attractor = body.attractor_named("Attractor01_head").cloned();
            Some((body, head, attractor))
        });
    }

    /// Loads a player animation by action (cached) and returns its file name.
    /// An instance of the index by type and name, remembered.
    fn find_cached(&mut self, kind: u32, name: &str) -> Option<u32> {
        if let Some(found) = self.ids.get(&(kind, name.to_string())) {
            return *found;
        }
        let found = self.index.find(kind, name);
        self.ids.insert((kind, name.to_string()), found);
        found
    }

    fn ensure_anim(&mut self, breed: u8, sex: u8, action: mao_formats::appearance::Action) -> String {
        use mao_formats::resource::Id;
        let name = mao_formats::appearance::animation_name(breed, sex, action);
        if !self.anims.contains_key(&name) {
            let loaded = (|| {
                let id = self.index.find(0xf6953, &name)?;
                let anim = mao_formats::catanim::parse(&self.db.get(Id { kind: 0xf6953, instance: id }).ok()??).ok()?;
                let length = anim.tracks.iter().flat_map(|t| t.rotations.iter().map(|k| k.0)).fold(1.0f32, f32::max);
                Some((anim, length))
            })();
            self.anims.insert(name.clone(), loaded);
        }
        name
    }

    /// Loads a social action's animation (cached) and returns the key it is stored under, when the files have it.
    fn ensure_social(&mut self, breed: u8, sex: u8, name: &str) -> Option<String> {
        use mao_formats::resource::Id;
        for file in mao_formats::appearance::social_animation_names(breed, sex, name) {
            if !self.anims.contains_key(&file) {
                let loaded = (|| {
                    let id = self.index.find(0xf6953, &file)?;
                    let anim = mao_formats::catanim::parse(&self.db.get(Id { kind: 0xf6953, instance: id }).ok()??).ok()?;
                    let length = anim.tracks.iter().flat_map(|t| t.rotations.iter().map(|k| k.0)).fold(1.0f32, f32::max);
                    Some((anim, length))
                })();
                self.anims.insert(file.clone(), loaded);
            }
            if self.anims.get(&file).is_some_and(|a| a.is_some()) {
                return Some(file);
            }
        }
        None
    }

    /// A loaded animation's instance and length, registered for the stacks.
    fn anim_by_name(&mut self, name: &str) -> Option<(u32, f32)> {
        let id = self.find_cached(0xf6953, name)?;
        if !self.anims_by_id.contains_key(&id) {
            let (anim, length) = self.anims.get(name)?.as_ref()?;
            self.anims_by_id.insert(id, (Arc::new(anim.clone()), *length));
        }
        self.anims_by_id.get(&id).map(|(_, length)| (id, *length))
    }

    /// The seconds since the character's stack was last run on.
    fn stack_tick(&mut self, id: u32) -> f32 {
        let (_, tick) = self.stacks.entry(id).or_insert_with(|| (Default::default(), Instant::now()));
        let dt = tick.elapsed().as_secs_f32().min(0.5);
        *tick = Instant::now();
        dt
    }

    /// The character's stack told what the original's movement and social code tell `VisualCATMesh_t`: the movement
    /// (`SetAnimation` at priority 0 claiming no layer, [`MOVEMENT_CLAIMS`], looping, or counted once for a start, a
    /// stop, a jump and a landing, its range from the notes as FUN_10010929's modes set it, its speed scaled every frame as
    /// `SetSpeedScale` is by FUN_1007009f) and a social action (FUN_10010a46: priority 0 claiming nothing, once over its whole
    /// length). `movement` is the animation and its total time, `points` the loop notes and the length, `key` what the
    /// movement is now (a change sets it anew; a looping one already playing is only topped up).
    /// An attack swing (FUN_10010dee: `SetAnimation` at priority −2 claiming the action's layer, once over its whole length) is
    /// set too, on every track of the body, the movement claiming none of them, sped up by its scale (FUN_1006a782's `SetSpeedScale`). A weapon's draw or holster (`flourish`: FUN_1003cce2's
    /// start, FUN_1003ce27's stop) plays once before the movement, and the idle set with it waits for it (`SetAnimationDelay`,
    /// FUN_1003c6b2, by its length less 300 ms).
    fn drive(&mut self, id: u32, key: (mao_formats::appearance::Action, u8, u32), movement: Option<(u32, f32)>, points: (f32, f32, f32), rate: f32, social: Option<((u32, f32), Instant)>, swing: Option<((u32, f32), u32, f32, Instant)>, flourish: Option<(u32, f32)>) {
        let (stack, _) = self.stacks.entry(id).or_insert_with(|| (Default::default(), Instant::now()));
        let flourish = flourish.map(|(anim, total)| {
            let handle = stack.set_animation(anim, 0, 1, MOVEMENT_CLAIMS, 0, 1.0, total);
            stack.set_time(handle, 0.0, total);
            total
        });
        if let Some((anim, total)) = movement {
            // (a looping movement dropped by another looping animation of its priority (a cast's gathering: the stack's rule
            // that one fully faded in drops those before it, `animstack`) is set again once nothing else plays at that
            // priority, as the original's movement takes the character back when its casting state is over, the release
            // played out. Until 2026-11-21 it was set only when the movement changed: a caster's body was left with no
            // animation after a cast, lying in its bind pose as if dead, until it moved)
            let dropped = matches!(key.1, 0 | 2 | 4 | 9) && self.movement_handles.get(&id).is_some_and(|h| !stack.is_playing(*h)) && !stack.entries.iter().any(|e| e.priority == 0);
            if self.movement_keys.get(&id) != Some(&key) || dropped {
                let (start, end, length) = points;
                let length = if length > 0.0 { length } else { total };
                let (loops, range) = match key.1 {
                    0 | 9 => (-1, (0.0, length)),
                    1 => (1, (0.0, start)),
                    2 | 4 => (-1, (start, end)),
                    3 => (1, (end, length)),
                    _ => (1, (0.0, length)),
                };
                // (a death, key 9, is held at its end: direction 3; the cycle played backwards, 4, runs in direction 1)
                let handle = stack.set_animation(anim, 0, loops, MOVEMENT_CLAIMS, match key.1 { 9 => 3, 4 => 1, _ => 0 }, 1.0, total);
                stack.set_time(handle, range.0, range.1);
                // (set again on an empty priority there is nothing to fade in from: it plays whole at once, where a fade
                // from nothing would show the bind pose for its first fifth of a second)
                if dropped {
                    if let Some(e) = stack.entries.iter_mut().find(|e| e.handle == handle) {
                        e.fade_from = e.fade_to;
                        e.weight = e.fade_to;
                    }
                }
                if let Some(length) = flourish {
                    stack.set_delay(handle, (length - 300.0).max(0.0));
                }
                self.movement_keys.insert(id, key);
                self.movement_handles.insert(id, handle);
            }
            if let Some(&handle) = self.movement_handles.get(&id) {
                stack.set_speed_scale(handle, rate.max(0.05));
            }
        }
        // (a looping social, a cast's gathering, is ended as the next one is set or when none is due any more: the loop count
        // set to 1 lets the lap under way finish, as the casting state's FUN_1003c6cb does)
        let next = social.map(|(_, began)| began);
        if next.is_none() || next != self.socials_started.get(&id).copied() {
            if let Some(handle) = self.social_loops.remove(&id) {
                stack.set_loop_count(handle, 1);
            }
        }
        if let Some(((anim, total), began)) = social {
            if self.socials_started.get(&id) != Some(&began) {
                let handle = stack.set_animation(anim, 0, if self.social_looping { -1 } else { 1 }, 0, 0, 1.0, total);
                stack.set_time(handle, 0.0, total);
                if self.social_looping {
                    self.social_loops.insert(id, handle);
                }
                self.socials_started.insert(id, began);
            }
        }
        if let Some(((anim, total), claims, speed, began)) = swing {
            if self.swings_started.get(&id) != Some(&began) {
                let handle = stack.set_animation(anim, -2, 1, claims, 0, 1.0, total);
                stack.set_time(handle, 0.0, total);
                stack.set_speed_scale(handle, speed);
                self.swings_started.insert(id, began);
            }
        }
    }

    /// Loads an animation file (cached); whether the files have it.
    fn ensure_file(&mut self, file: &str) -> bool {
        use mao_formats::resource::Id;
        if !self.anims.contains_key(file) {
            let loaded = (|| {
                let id = self.index.find(0xf6953, file)?;
                let anim = mao_formats::catanim::parse(&self.db.get(Id { kind: 0xf6953, instance: id }).ok()??).ok()?;
                let length = anim.tracks.iter().flat_map(|t| t.rotations.iter().map(|k| k.0)).fold(1.0f32, f32::max);
                Some((anim, length))
            })();
            self.anims.insert(file.to_string(), loaded);
        }
        self.anims.get(file).is_some_and(|a| a.is_some())
    }

    /// The swing of an attack with the weapon of template `template` in place `slot`, as FUN_1006a782 makes it for a body with
    /// weapon attachment points: one of the weapon's attack actions (`item::attack_actions`; `pick` stands for the original's
    /// `rand()`), its animation by FUN_10010cc2's file names, falling back along FUN_10010b3c's chain (a rifle's shot to the small
    /// arms'); no action at all plays the social 0x3e, `wave` (FUN_10010dee). Its speed: the animation's first note over the
    /// weapon's attack time (stat 294 × 10 ms), held to 1..2. The animation, its length, the layer it claims and the speed. Not
    /// followed: the character's own animation set (its 0xfde97 map, which picks among an action's variants). A crawling body
    /// (one's own) takes the weapon's crawling actions. (FUN_1006a782's `param_3` is no height: it is the special flag, 1 from FUN_1006af0e and 0 from FUN_1006ae3c,
    /// which FUN_1006a014 takes to swing the queued special's class, as the `SpecialAttackInfo` branch does.)
    /// The animation file of an action (along FUN_10010b3c's fallbacks) and the layer it claims.
    fn ensure_action_file(&mut self, breed: u8, sex: u8, mut action: u32) -> Option<(String, u32)> {
        for _ in 0..8 {
            if let Some((files, claims)) = mao_formats::appearance::action_animation_names(breed, sex, action) {
                if let Some(file) = files.into_iter().find(|f| self.ensure_file(f)) {
                    return Some((file, claims));
                }
            }
            action = mao_formats::appearance::action_fallback(action);
            if action == 0 {
                break;
            }
        }
        None
    }

    /// The animation file of a wielded weapon's action of one class (its first action, along FUN_10010b3c's fallbacks) and the
    /// layer it claims.
    fn ensure_weapon_action(&mut self, breed: u8, sex: u8, template: u32, slot: u32, class: u32) -> Option<(String, u32)> {
        use mao_formats::resource::Id;
        let data = self.db.get(Id { kind: mao_formats::item::TEMPLATE, instance: template }).ok()??;
        let mut action = *mao_formats::item::weapon_actions_as(&data, slot, class, self.crawling).first()?;
        for _ in 0..8 {
            if let Some((files, claims)) = mao_formats::appearance::action_animation_names(breed, sex, action) {
                if let Some(file) = files.into_iter().find(|f| self.ensure_file(f)) {
                    return Some((file, claims));
                }
            }
            action = mao_formats::appearance::action_fallback(action);
            if action == 0 {
                break;
            }
        }
        None
    }

    /// A special's class (FUN_1003c7a6) swings its own actions, else the plain attack's.
    fn ensure_swing(&mut self, breed: u8, sex: u8, template: u32, slot: u32, pick: u32, class: u32) -> Option<((u32, f32), u32, f32)> {
        use mao_formats::resource::Id;
        let data = self.db.get(Id { kind: mao_formats::item::TEMPLATE, instance: template }).ok()??;
        let mut actions = mao_formats::item::weapon_actions_as(&data, slot, class, self.crawling);
        if actions.is_empty() && class != 0xb {
            actions = mao_formats::item::weapon_actions_as(&data, slot, 0xb, self.crawling);
        }
        let attack_ms = mao_formats::item::Item::parse(&data).and_then(|i| i.stat(294)).map_or(0.0, |d| d as f32 * 10.0);
        let (file, claims) = if actions.is_empty() {
            (self.ensure_social(breed, sex, "wave")?, 0)
        } else {
            let mut action = actions[pick as usize % actions.len()];
            let mut found = None;
            for _ in 0..8 {
                if let Some((files, claims)) = mao_formats::appearance::action_animation_names(breed, sex, action) {
                    found = files.into_iter().find(|f| self.ensure_file(f)).map(|f| (f, claims));
                }
                action = mao_formats::appearance::action_fallback(action);
                if found.is_some() || action == 0 {
                    break;
                }
            }
            found?
        };
        let note = self.anims.get(&file)?.as_ref()?.0.notes.first().map_or(0.0, |n| n.time);
        let speed = if attack_ms > 0.0 && note > 0.0 { (note / attack_ms).clamp(1.0, 2.0) } else { 1.0 };
        Some((self.anim_by_name(&file)?, claims, speed))
    }

    /// An animation's `loopstart`, `loopend` and length in ms (the whole length as the loop if it has no notes).
    fn loop_points(&mut self, breed: u8, sex: u8, action: mao_formats::appearance::Action) -> Option<(f32, f32, f32)> {
        let name = self.ensure_anim(breed, sex, action);
        self.file_loop_points(&name)
    }

    /// A loaded animation file's cycle: its `loopstart` and `loopend` notes and its length (the whole of it without
    /// them), as FUN_10010929's modes take them of whatever animation is set.
    fn file_loop_points(&self, name: &str) -> Option<(f32, f32, f32)> {
        let (anim, length) = self.anims.get(name)?.as_ref()?;
        let note = |n: &str| anim.notes.iter().find(|x| x.name == n).map(|x| x.time);
        Some(match (note("loopstart"), note("loopend")) {
            (Some(s), Some(e)) if e > s => (s, e.min(*length), *length),
            _ => (0.0, *length, *length),
        })
    }

    /// The animation and time (ms; `None` = the idle loop on the clock) for a character: a jump and its landing, else
    /// the movement in three parts, a start, the cycle and a stop, each played once and the cycle repeated.
    fn motion(&mut self, id: u32, breed: u8, sex: u8, moving: Option<mao_formats::appearance::Action>, jumped: Option<Duration>, rate: f32) -> (mao_formats::appearance::Action, Option<f32>) {
        use mao_formats::appearance::Action::*;
        let now = Instant::now();
        if let Some(since) = jumped {
            let ms = since.as_secs_f32() * 1000.0;
            if ms < AIR_MS + LAND_MS {
                // After the jump the movement carries on as a cycle (or idles).
                self.motions.insert(id, Motion { stage: if moving.is_some() { Stage::Loop } else { Stage::Idle }, action: moving.unwrap_or(Idle), clock: 0.0, tick: now });
                let (jump, land) = match moving {
                    Some(Run) => (JumpForward, LandRun),
                    Some(_) => (JumpForward, LandWalk),
                    None => (JumpStand, LandIdle),
                };
                self.segment = if ms < AIR_MS { 10 } else { 11 };
                if ms < AIR_MS {
                    let length = self.loop_points(breed, sex, jump).map_or(1.0, |p| p.2);
                    return (jump, Some(ms / AIR_MS * length));
                }
                return (land, Some(ms - AIR_MS));
            }
        }
        let st = self.motions.entry(id).or_insert(Motion { stage: Stage::Idle, action: Idle, clock: 0.0, tick: now });
        // (as the original: `ForwardStartTransitionAction_t` (FUN_1006ef8d) plays the walk's or run's loop, segment 2, from the
        // first step, and the stop (FUN_1006f0ac → FUN_1006c5ae → FUN_1006c370) goes straight to the idle's loop; neither the
        // start before `loopstart` nor the tail after `loopend` is played, and the mesh's own blending eases the change)
        match (st.stage, moving) {
            (Stage::Idle, Some(a)) => *st = Motion { stage: Stage::Loop, action: a, clock: 0.0, tick: now },
            (Stage::Start | Stage::Loop, Some(a)) if a != st.action => *st = Motion { stage: Stage::Loop, action: a, clock: 0.0, tick: now },
            (Stage::Start | Stage::Loop, None) => *st = Motion { stage: Stage::Idle, action: Idle, clock: 0.0, tick: now },
            _ => {}
        }
        // (the clock runs at the playback rate: a fast runner's cycle turns faster)
        st.clock += st.tick.elapsed().as_secs_f32() * 1000.0 * rate.max(0.05);
        st.tick = now;
        let Motion { stage, action, clock: elapsed, .. } = *st;
        self.segment = match stage {
            Stage::Idle => 0,
            Stage::Start => 1,
            Stage::Loop => 2,
        };
        if stage == Stage::Idle {
            return (Idle, None);
        }
        let Some((start, end, length)) = self.loop_points(breed, sex, action) else { return (Idle, None) };
        let cycle = (end - start).max(1.0);
        let Some(st) = self.motions.get_mut(&id) else { return (Idle, None) };
        match stage {
            Stage::Start if elapsed < start => (action, Some(elapsed)),
            Stage::Start | Stage::Loop => {
                let into = if stage == Stage::Start { elapsed - start } else { elapsed };
                if stage == Stage::Start {
                    *st = Motion { stage: Stage::Loop, action, clock: into, tick: now };
                }
                (action, Some(start + into % cycle))
            }
            _ => {
                if end + elapsed >= length {
                    st.stage = Stage::Idle;
                    (Idle, None)
                } else {
                    (action, Some(end + elapsed))
                }
            }
        }
    }

    /// The parts of a player of this breed and sex at `t` ms into the walk,
    /// in Y-up local space (world matrices identity), if its meshes exist.
    /// `vehicle`: the vehicle body (NPC template) a vehicle program puts the character on, drawn instead of its own.
    fn parts(&mut self, id: u32, breed: u8, sex: u8, moving: Option<mao_formats::appearance::Action>, jumped: Option<Duration>, _phase: f32, speed: f32, scale: f32, textures: &[(String, u32)], clothes: &[(String, u32)], gear: &[(u8, u32, u32)], social: Option<(&str, Instant)>, swing: Option<(u32, u32, Instant, u32, u32)>, weapon: Option<(u32, u32)>, fighting: bool, dying: Option<u32>, deform: Option<(&mao_formats::gfx::Deform, f32)>, vehicle: Option<u32>) -> Option<Vec<Part>> {
        if let Some(template) = vehicle {
            if let Some(parts) = self.vehicle_parts(id, breed, sex, template, moving, jumped, speed, scale, textures, clothes, gear, deform) {
                return Some(parts);
            }
        }
        // (whether it swings an attack now: its blade of light leaves an arc, `blade`)
        let swinging = swing.is_some_and(|s| s.2.elapsed().as_secs_f32() < crate::blade::SWING);
        // The movement plays at the original's rate for this body, animation and speed.
        let rate = match moving.and_then(|a| a.reference_speed().map(|r| (a, r))) {
            Some((a, reference)) => {
                // (the calibration is the body's own, the mesh stat 12 FUN_1007009f reads: a thin or fat body has none)
                let body = self.body_instance(breed, sex).unwrap_or(0);
                let name = mao_formats::appearance::animation_name(breed, sex, a);
                let anim = self.find_cached(0xf6953, &name).unwrap_or(0);
                movement_rate(crate::effects::calibration(body, anim), scale, speed, reference)
            }
            None => 1.0,
        };
        let (action, _) = self.motion(id, breed, sex, moving, jumped, rate);
        // (the cycle played backwards is a segment of its own, 4, so a change of direction sets the animation anew)
        if self.backwards && self.segment == 2 {
            self.segment = 4;
        }
        let custom_head = gear.iter().any(|g| g.0 == mao_net::n3::HEAD_REPLACED || (g.0 == 0 && self.head_meshes.contains(&g.1)));
        let name = self.ensure_anim(breed, sex, action);
        // (with a weapon in hand, its movement: in a fight the drawn weapon's idle, FUN_1003cce2 looping class 0x10 of the weapon
        // in place 6, else 8, else 0; out of one the idle the wielding set, FUN_1009cda2's class 0x29 (a rifle's `idle-2h`, a
        // bow's, a bazooka's), and a rifle's two-handed walk and run)
        use mao_formats::appearance::Action as A;
        // (dead: the death's animation, by the original's file names along the fallbacks, played once and held)
        let death = dying.and_then(|a| self.ensure_action_file(breed, sex, a));
        let weapon_idle = match (action, weapon) {
            _ if death.is_some() => death.clone(),
            (A::Idle, Some((template, slot))) if fighting => self.ensure_weapon_action(breed, sex, template, slot, 0x10),
            (A::Idle, Some((template, slot))) => self.ensure_weapon_action(breed, sex, template, slot, 0x29),
            (A::Walk | A::Run, Some((template, _))) => {
                let data = self.db.get(mao_formats::resource::Id { kind: mao_formats::item::TEMPLATE, instance: template }).ok().flatten();
                match data.as_deref().and_then(mao_formats::item::wielded_movement) {
                    Some((walk, run)) => self.ensure_action_file(breed, sex, if action == A::Walk { walk } else { run }),
                    None => None,
                }
            }
            _ => None,
        };
        let movement = match &weapon_idle {
            Some((file, _)) => self.anim_by_name(file),
            None => self.anim_by_name(&name),
        };
        // (the ground's idle loops whole, segment 0, as an idle does: `held_loops`)
        let key = (action, if dying.is_some_and(held_loops) && death.is_some() { 0 } else if death.is_some() { 9 } else { self.segment }, movement.map_or(0, |m| m.0));
        // (a weapon's own movement has its cycle between its own notes, as the plain one has: a rifle's `run-2h` is four
        // seconds of a start, the strides and a stop with the cycle from 1166 to 1966 ms. Looped whole, as it was, the
        // runner started, ran a few strides and stopped, over and over. An idle has no notes and loops whole.)
        let points = match (&weapon_idle, movement) {
            (Some((file, _)), Some((_, length))) => self.file_loop_points(file).unwrap_or((0.0, length, length)),
            _ => self.loop_points(breed, sex, action).unwrap_or((0.0, 0.0, 0.0)),
        };
        let social = social.and_then(|(n, began)| {
            let file = self.ensure_social(breed, sex, n)?;
            self.anim_by_name(&file).map(|a| (a, began))
        });
        let swing = swing.and_then(|(template, slot, began, pick, class)| self.ensure_swing(breed, sex, template, slot, pick, class).map(|(anim, claims, speed)| (anim, claims, speed, began)));
        // (drawing the weapon plays its start, class 0x1a; putting it away its stop, 0x1b)
        let before = self.drawn.insert(id, weapon.filter(|_| fighting)).flatten();
        let held = weapon;
        let weapon = weapon.filter(|_| fighting);
        // (a weapon whose map has no start plays `idle-stand`, 0x78, once in its place: FUN_1003cce2)
        let mut flourish = match (before, weapon) {
            (None, Some((template, slot))) => {
                let data = self.db.get(mao_formats::resource::Id { kind: mao_formats::item::TEMPLATE, instance: template }).ok().flatten();
                if data.as_deref().is_some_and(|d| mao_formats::item::weapon_actions_as(d, slot, 0x1a, self.crawling).is_empty()) {
                    self.ensure_action_file(breed, sex, 0x78)
                } else {
                    self.ensure_weapon_action(breed, sex, template, slot, 0x1a)
                }
            }
            (Some((template, slot)), None) => self.ensure_weapon_action(breed, sex, template, slot, 0x1b),
            _ => None,
        };
        // (out of a fight, wielding a weapon plays its class 0x27 before its idle 0x29, or, without that idle, its 0x28 before
        // `idle-stand`; putting one away its 0x28: FUN_1009cda2 through the controller's vtable +0xc. A rifle's `2h-start` and
        // `2h-stop`; most weapons have neither)
        let was_held = self.wielded.insert(id, held).flatten();
        if !fighting && flourish.is_none() && was_held != held {
            flourish = match (was_held, held) {
                (_, Some((template, slot))) => {
                    let data = self.db.get(mao_formats::resource::Id { kind: mao_formats::item::TEMPLATE, instance: template }).ok().flatten();
                    let has_idle = data.as_deref().is_some_and(|d| !mao_formats::item::weapon_actions(d, slot, 0x29).is_empty());
                    self.ensure_weapon_action(breed, sex, template, slot, if has_idle { 0x27 } else { 0x28 })
                }
                (Some((template, slot)), None) => self.ensure_weapon_action(breed, sex, template, slot, 0x28),
                (None, None) => None,
            };
        }
        let flourish = flourish.and_then(|(file, _)| self.anim_by_name(&file));
        self.drive(id, key, movement, points, rate, social, swing, flourish);
        let dt = self.stack_tick(id);
        let db = self.db.clone();
        self.ensure_body(breed, sex);
        let (body, head, attractor) = self.bodies.get(&(breed, sex, self.build, self.robe))?.as_ref()?;
        let bones = {
            let (stack, _) = self.stacks.get_mut(&id)?;
            stack.advance(dt);
            let anims = &self.anims_by_id;
            self.notes.extend(fired_notes(stack, anims).into_iter().map(|e| (id, e, None)));
            stack.pose(body, &|a| anims.get(&a).map(|(anim, _)| anim.as_ref()))
        };
        // The body's scale is the Scale stat (360) over 100 (`n3VisualDynel_t::SetBodyScale`, from FUN_10058800 and its kin).
        let k = (scale / 100.0).max(0.01);
        let mut world = model::IDENTITY;
        (world[0], world[5], world[10]) = (k, k, k);
        let fire = fire_frames(&db, &mut self.fire_points, body, &bones, gear);
        let fire = fire.into_iter().chain(blade_frames(&db, &mut self.blade_shapes, body, &bones, gear, self.blade_tints, swinging));
        let frames = body.attractor_frames(&bones).into_iter().chain(body.bone_frames(&bones)).chain([crate::effects::torso_frame(body)]).chain(fire).map(|(name, m)| (name, model::multiply(&m, &world))).collect();
        self.frames.insert(id, frames);
        if self.unseen {
            return Some(Vec::new());
        }
        let mut model = body.skinned_model(&bones, 0xf6954);
        // (a deformer hit ripples the body's vertices, as its callback on the body's CATRender does)
        if let Some((d, age)) = deform {
            crate::effects::deform_parts(&mut model.parts, d, age);
        }
        // The character's own textures (its clothes) replace the mesh's by material name.
        for part in &mut model.parts {
            // Worn clothes win over the base textures.
            let wanted = clothes.iter().chain(textures.iter()).find(|(n, i)| *i != 0 && n.eq_ignore_ascii_case(&part.material.name));
            if let Some((_, instance)) = wanted {
                part.material.textures = vec![(0xf6954, *instance)];
                mao_formats::catmesh::set_texture_alpha(&mut part.material, false);
            }
        }
        over_the_skin(&mut self.ids, &self.index, &mut model.parts, breed, sex, race_by_head(&self.head_races, gear).unwrap_or(1));
        self.cat_parts.insert(id, model.parts.len());
        if let (Some(a), false) = (attractor, custom_head) {
            model.parts.extend(body.attach(&bones, a, head));
        }
        model.parts.extend(wear(&db, &mut self.statics, body, &bones, gear));
        let mut parts = model.parts;
        for p in &mut parts {
            p.world = world;
        }
        Some(parts)
    }
}

/// A character of the launcher's list as the world draws it (its breed's and sex's body and head, standing), Z-up.
pub(crate) fn character_model(db: &Arc<ResourceDatabase>, breed: i32, sex: i32, look: Option<&crate::look::Look>) -> Option<Model> {
    character_model_shaped(db, breed, sex, look, 1, 100.0)
}

/// [`character_model`] with a build (0 small, 1 medium, 2 large) and a height in percent (character creation's preview).
pub(crate) fn character_model_shaped(db: &Arc<ResourceDatabase>, breed: i32, sex: i32, look: Option<&crate::look::Look>, build: i32, height: f32) -> Option<Model> {
    // (the Atrox has one body, whatever the list says)
    let (breed, sex) = (breed as u8, if breed == 4 { 1 } else { sex as u8 });
    let mut chars = Characters::new(db.clone()).ok()?;
    chars.build = build;
    let (textures, clothes, gear) = look.map_or((&[][..], &[][..], &[][..]), |l| (l.textures.as_slice(), l.clothes.as_slice(), l.gear.as_slice()));
    let parts = chars.parts(0, breed, sex, None, None, 0.0, 0.0, height, textures, clothes, gear, None, None, None, false, None, None, None)?;
    let swap = [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0];
    Some(Model { instances: (0..parts.len()).map(|i| (i, swap)).collect(), parts, water: None, lod_groups: Vec::new() })
}

/// The fidgets of the character list's figure: GUI.dll's table at 0x101c3fa0, each a `social-<name>` animation.
pub(crate) const FIDGETS: [&str; 23] = [
    "angry", "applause", "blowkiss", "bow", "bulge", "curt", "fishsize", "giggle", "greet", "italian", "lookout", "rocky", "salute", "scared", "scratch", "strong1", "strong2", "strong3", "surprised",
    "surrender", "thinker", "thumbs", "wave",
];

/// What the figure plays when an animation of its has ended (`CCCharacter_t::RunFunction`, GUI.dll 0x1011ac64):
/// `rand() % 0x73` below 0x17 is that fidget of the table, anything else the idle again.
pub(crate) fn fidget(random: u32) -> Option<&'static str> {
    let pick = random % 0x73;
    (pick < 0x17).then(|| FIDGETS[pick as usize])
}

/// The character list's figure, animated as the original's viewer animates it (`CharacterViewer_c`, GUI.dll
/// 0x10005a36: a `CCCharacter_t` of medium build that plays `idle-stand_01_01`, and its frame slot 0x10005755
/// running `CCCharacter_t::RunFunction`): each animation is played once, and when it has ended the next is the idle
/// or, about one time in five, a fidget ([`fidget`]). A new pick starts it afresh (`Update` 0x10005802).
///
/// Here the idle loops under the fidgets (the world's own way with a standing character), and the choice is made
/// each time its length or a fidget's has passed.
pub(crate) struct ListFigure {
    chars: Characters,
    breed: u8,
    sex: u8,
    look: Option<crate::look::Look>,
    fidget: Option<(&'static str, Instant)>,
    until: Instant,
    seed: u32,
}

impl ListFigure {
    pub(crate) fn new(db: &Arc<ResourceDatabase>, breed: i32, sex: i32, look: Option<&crate::look::Look>) -> Option<ListFigure> {
        ListFigure::of_build(db, breed, sex, look, 1)
    }

    /// The figure of a build (0 to 2): the character creation's chosen one, which the same `RunFunction` animates
    /// (`CharCreateModule_t::FrameProcess`, GUI.dll 0x1011c355, runs it for the chosen character alone).
    pub(crate) fn of_build(db: &Arc<ResourceDatabase>, breed: i32, sex: i32, look: Option<&crate::look::Look>, build: i32) -> Option<ListFigure> {
        // (the Atrox has one body, whatever the list says)
        let (breed, sex) = (breed as u8, if breed == 4 { 1 } else { sex as u8 });
        let mut chars = Characters::new(db.clone()).ok()?;
        chars.build = build;
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |t| t.subsec_nanos()) | 1;
        let mut figure = ListFigure { chars, breed, sex, look: look.cloned(), fidget: None, until: Instant::now(), seed };
        figure.until = Instant::now() + figure.idle();
        Some(figure)
    }

    /// How long the idle is.
    fn idle(&mut self) -> Duration {
        let name = self.chars.ensure_anim(self.breed, self.sex, mao_formats::appearance::Action::Idle);
        Duration::from_secs_f32(self.chars.anim_by_name(&name).map_or(1000.0, |a| a.1).max(100.0) / 1000.0)
    }

    /// The figure as it stands now (Z-up, as [`character_model`] gives it).
    pub(crate) fn model(&mut self) -> Option<Model> {
        let now = Instant::now();
        if now >= self.until {
            self.seed ^= self.seed << 13;
            self.seed ^= self.seed >> 17;
            self.seed ^= self.seed << 5;
            // (the C library's `rand`: fifteen bits)
            let picked = fidget(self.seed >> 8 & 0x7fff).and_then(|name| {
                let file = self.chars.ensure_social(self.breed, self.sex, name)?;
                let (_, length) = self.chars.anim_by_name(&file)?;
                Some((name, length))
            });
            match picked {
                Some((name, length)) => {
                    self.fidget = Some((name, now));
                    self.until = now + Duration::from_secs_f32(length.max(100.0) / 1000.0);
                }
                None => {
                    self.fidget = None;
                    self.until = now + self.idle();
                }
            }
        }
        let ListFigure { chars, look, .. } = self;
        let (textures, clothes, gear) = look.as_ref().map_or((&[][..], &[][..], &[][..]), |l| (l.textures.as_slice(), l.clothes.as_slice(), l.gear.as_slice()));
        let parts = chars.parts(0, self.breed, self.sex, None, None, 0.0, 0.0, 100.0, textures, clothes, gear, self.fidget, None, None, false, None, None, None)?;
        let swap = [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0];
        Some(Model { instances: (0..parts.len()).map(|i| (i, swap)).collect(), parts, water: None, lod_groups: Vec::new() })
    }
}

/// `creature <game> <npc template> <out.png>`: a creature as the world draws it (what a polymorph turns a character into).
pub(crate) fn creature_preview(db: Arc<ResourceDatabase>, template: u32, out: &str) -> Result<(), String> {
    let mut chars = Characters::new(db.clone())?;
    // (`MAO_ACTION=left|right|walk|run|hover|swim|idle-swim` shows another animation; `hover` is a flying craft's, a worn Yalmaha's template)
    let action = match std::env::var("MAO_ACTION").unwrap_or_default().as_str() {
        "left" => mao_formats::appearance::Action::StrafeLeft,
        "right" => mao_formats::appearance::Action::StrafeRight,
        "walk" => mao_formats::appearance::Action::Walk,
        "run" => mao_formats::appearance::Action::Run,
        "hover" => mao_formats::appearance::Action::Hover,
        "swim" => mao_formats::appearance::Action::Swim,
        "idle-swim" => mao_formats::appearance::Action::IdleSwim,
        _ => mao_formats::appearance::Action::Idle,
    };
    // (`MAO_CREATURE_GEAR=<position>:<mesh>:<texture>,...` in hex: the worn meshes of an update, as `shown_meshes` gives them)
    let gear: Vec<(u8, u32, u32)> = std::env::var("MAO_CREATURE_GEAR").unwrap_or_default().split(',').filter_map(|g| {
        let v: Vec<u32> = g.split(':').filter_map(|n| u32::from_str_radix(n.trim(), 16).ok()).collect();
        (v.len() == 3).then(|| (v[0] as u8, v[1], v[2]))
    }).collect();
    // (`MAO_HELD=<action, hex>`: the action the body holds, as a seated or dead one does: d5 is sitting down's)
    let held = std::env::var("MAO_HELD").ok().and_then(|v| u32::from_str_radix(v.trim(), 16).ok());
    // (`MAO_CREATURE_BODY=<breed>,<sex>`: what the server would say of it, for its skin)
    chars.creature_body = std::env::var("MAO_CREATURE_BODY").ok().and_then(|v| Some((v.split(',').next()?.parse().ok()?, v.split(',').nth(1)?.parse().ok()?)));
    // (`MAO_CREATURE_CLOTHES=<part>:<texture instance>,...` in decimal, as a screenshot's notes list them: what it wears)
    let clothes: Vec<(String, u32)> = std::env::var("MAO_CREATURE_CLOTHES").unwrap_or_default().split(',').filter_map(|c| Some((c.split(':').next()?.trim().to_string(), c.split(':').nth(1)?.trim().parse().ok()?))).collect();
    // (`MAO_CREATURE_WEAPONS=<template>[,<template>]` in hex: the weapons the server said it holds in the right hand and
    // the left, hung as the world hangs them, `gear_with_weapons`)
    let weapons: Vec<Option<u32>> = std::env::var("MAO_CREATURE_WEAPONS").unwrap_or_default().split(',').map(|t| u32::from_str_radix(t.trim().trim_start_matches("0x"), 16).ok().filter(|&t| t != 0)).collect();
    set_item_db(db.clone());
    let gear = gear_with_weapons(&gear, [weapons.first().copied().flatten(), weapons.get(1).copied().flatten()], &weapon_mesh);
    let parts = chars.creature_parts(0, template, action, 0.0, 1.0, &[], &clothes, None, held, None, &gear).ok_or("that template has no mesh")?;
    // (`MAO_CREATURE_PARTS`: each part's material and its textures, to find the name a texture is set by)
    if std::env::var_os("MAO_CREATURE_PARTS").is_some() {
        eprintln!("template {template}: mesh {:?}", chars.set_of(template).and_then(|t| t.mesh));
        for p in &parts {
            eprintln!("  part {:?}: textures {:x?}", p.material.name, p.material.textures);
        }
        if let Some(Some((_, mesh, _))) = chars.creatures.get(&template) {
            for m in &mesh.materials {
                eprintln!("  material {:?}: its texture {:?}", m.name, m.texture);
            }
            for t in &mesh.textures {
                eprintln!("  listed texture {:?}: {}", t.name, t.value1);
            }
            eprintln!("  attractors: {:?}", mesh.groups.iter().flat_map(|g| &g.attractors).map(|a| a.name.as_str()).collect::<Vec<_>>());
        }
    }
    let swap =[1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0];
    let model = Model { instances: (0..parts.len()).map(|i| (i, swap)).collect(), parts, water: None, lod_groups: Vec::new() };
    // (at the origin facing the server's +z: the body's frames are the server's; `MAO_AURA`'s rings lie in them, unless
    // `MAO_AURA_STANDING` asks for a player's standing figures, the picture of the fault of 2026-12-22)
    let frames = chars.frames.get(&0).cloned().unwrap_or_default();
    // (`MAO_CREATURE_PARTS`: the posed body's box and its attractors' frames too, Y up)
    if std::env::var_os("MAO_CREATURE_PARTS").is_some() {
        let (lo, hi) = model.parts.iter().flat_map(|p| p.vertices.iter().map(|v| { let (m, q) = (&p.world, v.position); [0, 1, 2].map(|k| q[0] * m[k] + q[1] * m[4 + k] + q[2] * m[8 + k] + m[12 + k]) })).fold(([f32::MAX; 3], [f32::MIN; 3]), |(lo, hi), p| ([0, 1, 2].map(|k| lo[k].min(p[k])), [0, 1, 2].map(|k| hi[k].max(p[k]))));
        eprintln!("  posed body from {lo:.2?} to {hi:.2?}");
        for (name, m) in frames.iter().filter(|(n, _)| !n.starts_with("Attractor")) {
            eprintln!("  bone {name:?} at {:.2} {:.2} {:.2}", m[12], m[13], m[14]);
        }
        for (name, m) in frames.iter().filter(|(n, _)| n.starts_with("Attractor")) {
            eprintln!("  {name} at {:.2} {:.2} {:.2}, axes {:.2?} {:.2?} {:.2?}", m[12], m[13], m[14], &m[0..3], &m[4..7], &m[8..11]);
        }
    }
    crate::viewer::PREVIEW_CREATURE.store(std::env::var_os("MAO_AURA_STANDING").is_none(), std::sync::atomic::Ordering::Relaxed);
    crate::viewer::headless_on(&model, &crate::Textures::new(db), out, None, &frames, false)
}

/// `ride <game> <breed> <sex> <nano> <out.png>`: a character on the vehicle body its vehicle program gives it, as the world draws
/// it, with the effect meshes of `MAO_AURA` at the body's attractors.
pub(crate) fn ride_preview(db: Arc<ResourceDatabase>, breed: u8, sex: u8, nano: u32, out: &str) -> Result<(), String> {
    let mut chars = Characters::new(db.clone())?;
    let template = chars.vehicle(nano, breed, sex).ok_or("that program puts this body on no vehicle")?;
    eprintln!("vehicle body: NPC template {template}");
    use mao_formats::appearance::Action;
    let action = match std::env::var("MAO_ACTION").unwrap_or_default().as_str() {
        "left" => Some(Action::StrafeLeft),
        "right" => Some(Action::StrafeRight),
        "walk" => Some(Action::Walk),
        "run" => Some(Action::Run),
        _ => None,
    };
    let parts = chars.parts(0, breed, sex, action, None, 0.0, 5.0, 100.0, &[], &[], &[], None, None, None, false, None, None, Some(template)).ok_or("the vehicle body did not load")?;
    // (at the origin facing the server's +z: the local frame is the server's)
    let attractors = chars.frames.get(&0).cloned().unwrap_or_default();
    for (name, m) in attractors.iter().filter(|(n, _)| n.contains("special") || n.contains("head")) {
        eprintln!("  {name} at {:.2} {:.2} {:.2}, axes {:.2?} {:.2?} {:.2?}", m[12], m[13], m[14], &m[0..3], &m[4..7], &m[8..11]);
    }
    // (`MAO_PROBE=x,y,z;...`, Z up: the nearest vertex of the posed body to each point, and the body's extent there)
    if let Ok(probe) = std::env::var("MAO_PROBE") {
        let points: Vec<[f32; 3]> = parts.iter().flat_map(|p| p.vertices.iter().map(|v| [v.position[0], v.position[2], v.position[1]])).collect();
        for q in probe.split(';') {
            let c: Vec<f32> = q.split(',').filter_map(|n| n.trim().parse().ok()).collect();
            let [x, y, z] = c[..] else { continue };
            let near = points.iter().map(|p| ((p[0] - x).powi(2) + (p[1] - y).powi(2) + (p[2] - z).powi(2)).sqrt()).fold(f32::MAX, f32::min);
            let column: Vec<f32> = points.iter().filter(|p| (p[0] - x).abs() < 0.15 && (p[1] - y).abs() < 0.15).map(|p| p[2]).collect();
            let (lo, hi) = column.iter().fold((f32::MAX, f32::MIN), |(a, b), &h| (a.min(h), b.max(h)));
            eprintln!("  probe {x:.2} {y:.2} {z:.2}: nearest vertex {near:.2}, body from {lo:.2} to {hi:.2} above it");
        }
        let (ymin, ymax) = points.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p[1]), b.max(p[1])));
        eprintln!("  body from {ymin:.2} to {ymax:.2} along its length");
    }
    // (each special attractor's own placement and the bone it hangs on)
    if let Some(Some((_, mesh, _))) = chars.creatures.get(&template) {
        for a in mesh.groups.iter().flat_map(|g| &g.attractors).filter(|a| a.name.contains("special")) {
            let bone = usize::try_from(a.extra).ok().and_then(|b| mesh.bones.get(b)).map_or("-", |b| b.name.as_str());
            eprintln!("  {} placed {:.3?} on bone {} ({bone})", a.name, a.values, a.extra);
        }
    }
    let swap = [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0];
    let model = Model { instances: (0..parts.len()).map(|i| (i, swap)).collect(), parts, water: None, lod_groups: Vec::new() };
    crate::viewer::headless_on(&model, &crate::Textures::new(db), out, None, &attractors, breed == mao_formats::appearance::ATROX)
}

/// A picture of a character of that breed and sex firing a gun (`gunfire`): the weapon's template swings its attack from
/// the right hand (or with `MAO_GUNSHOT_HAND=left` the left), the body is posed until the attack's fire note comes, and
/// the viewer draws the round of `MAO_GUNSHOT` from the fire point of the held mesh.
pub(crate) fn gunshot_preview(db: Arc<ResourceDatabase>, breed: u8, sex: u8, weapon: u32, mesh: u32, out: &str) -> Result<(), String> {
    let mut chars = Characters::new(db.clone())?;
    let left = std::env::var("MAO_GUNSHOT_HAND").is_ok_and(|h| h == "left");
    let (place, slot) = if left { (2u8, 8u32) } else { (1, 6) };
    let gear = [(place, mesh, 0u32)];
    // (a melee energy weapon's blade glows: `blade`. `MAO_BLADE_SWING=<seconds>` stops the swing that long after it began
    // in place of at its note, and `MAO_BLADE_PICK=<n>` picks which of the weapon's attack animations is swung.
    // `MAO_BLADE_MOVE=run|walk` has the body run or walk for that long in place of swinging.)
    let moving = match std::env::var("MAO_BLADE_MOVE").as_deref() {
        Ok("run") => Some(mao_formats::appearance::Action::Run),
        Ok("walk") => Some(mao_formats::appearance::Action::Walk),
        _ => None,
    };
    let tint = db.get(mao_formats::resource::Id { kind: mao_formats::item::TEMPLATE, instance: weapon }).ok().flatten().and_then(|d| crate::blade::tint(&d));
    let until: Option<f32> = std::env::var("MAO_BLADE_SWING").ok().and_then(|t| t.parse().ok());
    // (`MAO_SPECIAL=<a special's stat>`: the swing is that special's, of its class and, for Brawl and Dimach, with
    // their own item: `specials`)
    let class = std::env::var("MAO_SPECIAL").ok().and_then(|s| s.trim().parse().ok()).and_then(mao_formats::item::special_class).map_or(0xb, |c| c.0);
    let swing_with = crate::specials::Special::of_class(class).and_then(|s| s.own_item()).map_or(weapon, |item| item.1);
    let pick: u32 = std::env::var("MAO_BLADE_PICK").ok().and_then(|t| t.parse().ok()).unwrap_or(0);
    // (`MAO_GUNSHOT_WARM=<seconds>`: the body stands in its fight stance that long first, the weapon drawn, as in a fight
    // under way; without it the attack begins with the weapon's draw)
    let warm: f32 = std::env::var("MAO_GUNSHOT_WARM").ok().and_then(|t| t.parse().ok()).unwrap_or(0.0);
    let stood = Instant::now();
    while stood.elapsed().as_secs_f32() < warm {
        chars.blade_tints = [None; 2];
        chars.blade_tints[place as usize - 1] = tint;
        chars.parts(0, breed, sex, moving, None, 0.0, if moving.is_some() { 5.0 } else { 0.0 }, 100.0, &[], &[], &gear, None, None, Some((weapon, slot)), true, None, None, None);
        chars.notes.clear();
        std::thread::sleep(Duration::from_millis(15));
    }
    if std::env::var_os("MAO_STACK_TRACE").is_some() {
        for (key, body) in chars.bodies.iter().filter_map(|(k, b)| Some((k, b.as_ref()?))) {
            eprintln!("  body {key:?}: bones {}", body.0.bones.iter().enumerate().map(|(i, b)| format!("{i} {}", b.name)).collect::<Vec<_>>().join(", "));
        }
    }
    let began = Instant::now();
    let mut parts = None;
    let mut fired = false;
    let mut swung = Vec::new();
    while !fired && began.elapsed() < Duration::from_secs(4) {
        chars.blade_tints = [None; 2];
        chars.blade_tints[place as usize - 1] = tint;
        parts = chars.parts(0, breed, sex, moving, None, 0.0, if moving.is_some() { 5.0 } else { 0.0 }, 100.0, &[], &[], &gear, None, moving.is_none().then_some((swing_with, slot, began, pick, class)), Some((weapon, slot)), true, None, None, None);
        let noted = std::mem::take(&mut chars.notes).iter().any(|n| matches!(n.1, 0xb | 0x8e..=0x91));
        fired = until.map_or(noted, |t| began.elapsed().as_secs_f32() >= t);
        if noted {
            eprintln!("gunshot: the attack's note at {:.2} s", began.elapsed().as_secs_f32());
        }
        if std::env::var_os("MAO_STACK_TRACE").is_some() {
            if let Some((stack, _)) = chars.stacks.get(&0) {
                let names: Vec<String> = stack.entries.iter().map(|e| format!("{}:p{} c{} plays{} w{:.2} t{:.0} loops{} [{:.0}..{:.0}]", e.id, e.priority, e.claims, e.plays, e.weight, e.time(), e.loops, e.start, e.end)).collect();
                let hand = |n: &str| chars.frames.get(&0).and_then(|f| f.iter().find(|(name, _)| name == n)).map(|(_, m)| format!("{:.2} {:.2} {:.2}", m[12], m[13], m[14])).unwrap_or_default();
                eprintln!("  stack at {:.2}: right [{}] left [{}] {}", began.elapsed().as_secs_f32(), hand("Attractor02_righthand"), hand("Attractor03_lefthand"), names.join(" | "));
            }
        }
        swung.push((began.elapsed().as_secs_f32(), chars.frames.get(&0).cloned().unwrap_or_default()));
        std::thread::sleep(Duration::from_millis(15));
    }
    *crate::blade::PREVIEW_SWING.lock().unwrap_or_else(|e| e.into_inner()) = swung;
    eprintln!("gunshot: {} after {:.2} s", if until.is_some() { "the swing stopped" } else if fired { "the attack's note came" } else { "the attack's note did not come" }, began.elapsed().as_secs_f32());
    let parts = parts.ok_or("the body did not load")?;
    let attractors = chars.frames.get(&0).cloned().unwrap_or_default();
    for (name, m) in attractors.iter().filter(|(n, _)| n.starts_with('(') || n.contains("hand")) {
        eprintln!("  {name} at {:.2} {:.2} {:.2}", m[12], m[13], m[14]);
    }
    let swap = [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0];
    let model = Model { instances: (0..parts.len()).map(|i| (i, swap)).collect(), parts, water: None, lod_groups: Vec::new() };
    crate::viewer::headless_on(&model, &crate::Textures::new(db), out, None, &attractors, breed == mao_formats::appearance::ATROX)
}

/// The NPC template everyone is drawn with in the Grid (FUN_10058088's 0x1863e: a blue triangle, `Features` bit 0x800).
const GRID_TEMPLATE: u32 = 0x1863e;

/// `PlayfieldAnarchy_t::IsGrid` (0x101222d7): the playfield's first area is named "Grid".
pub(crate) fn is_grid(areas: &[mao_formats::areas::Area]) -> bool {
    areas.first().is_some_and(|a| a.name.eq_ignore_ascii_case("Grid"))
}

/// The entities' markers alone (own character red, the others blue): two
/// parts and an instance per entity, placed Z-up.
/// The death remains found lying are posed by: `die-knees`, and along the original's fallbacks from there
/// (`creature_parts`) for a body that has none of it.
const REMAINS_DEATH: u32 = 0x1f4;

fn overlay_model(world: &World, props: &BTreeMap<u32, (u32, [f32; 3], [f32; 4])>, characters: &mut Option<Characters>, include: &dyn Fn(u32) -> bool, statels: bool, view: Option<&crate::sight::View>) -> (Model, Vec<crate::blobshadow::Caster>, Vec<(u32, std::ops::Range<usize>)>) {
    let mut model = Model { parts: vec![marker([0.9, 0.1, 0.1]), marker([0.2, 0.4, 0.95]), nose(), marker([0.2, 0.8, 0.3])], instances: Vec::new(), water: None, lod_groups: Vec::new() };
    // (the characters' meshes throw the original's blob shadows: each is noted as a caster)
    let mut casters = Vec::new();
    // (which parts are which character's, for the effects that tint a body: `Update::character_parts`)
    let mut ranges = Vec::new();
    // (the body's attractors go with the caster in the server's frame for the effects on them; a body out of the view has no
    // parts, and is the size it was when it was last in it; `creature`: the body is an NPC template's, not a player's own)
    fn push_character(model: &mut Model, casters: &mut Vec<crate::blobshadow::Caster>, ranges: &mut Vec<(u32, std::ops::Range<usize>)>, chars: &mut Characters, id: u32, drawn: Drawn, parts: Vec<mao_formats::model::Part>, place: mao_formats::model::Matrix, own: bool, creature: bool) {
        let mut caster = crate::blobshadow::Caster::new(&parts, &place, own, chars.cat_parts.get(&id).copied().unwrap_or(parts.len()));
        caster.id = id;
        caster.creature = creature;
        let swap = [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0];
        caster.attractors = chars.frames.get(&id).map_or(Vec::new(), |f| f.iter().map(|(name, m)| (name.clone(), model::multiply(&model::multiply(m, &place), &swap))).collect());
        if chars.unseen {
            if let Some((_, size, body)) = chars.shapes.get(&id) {
                caster.size = *size;
                (caster.body.lo, caster.body.hi) = (body.lo, body.hi);
            }
            casters.push(caster);
            return;
        }
        chars.shapes.insert(id, (drawn, caster.size, caster.body));
        casters.push(caster);
        let base = model.parts.len();
        for (k, p) in parts.into_iter().enumerate() {
            model.parts.push(p);
            model.instances.push((base + k, place));
        }
        ranges.push((id, base..model.parts.len()));
    }
    let swap = [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0];
    // (the corpses this client has no body for: the corpse's own mesh at its scale, turned as its announcement says,
    // in its clothes and textures, lying as a body of that mesh lies at its death's end. The original poses the
    // corpse's mesh by a way that was not read; its screenshots show such corpses lying.)
    for (&id, (position, look)) in &world.remains {
        let Some(chars) = characters.as_mut().filter(|_| include(id) && !world.grid) else { continue };
        let Some(template) = chars.template_of_mesh(look.mesh) else { continue };
        chars.lying.insert(id);
        let drawn = (template, look.scale);
        chars.looked_at(id, drawn, *position, view);
        if let Some(parts) = chars.creature_parts(id, template, mao_formats::appearance::Action::Idle, 0.0, 1.0, &look.textures, &look.clothes, None, Some(REMAINS_DEATH), None, &[]) {
            let k = look.scale as f32 / 100.0;
            let place = model::multiply(&[k, 0.0, 0.0, 0.0, 0.0, k, 0.0, 0.0, 0.0, 0.0, k, 0.0, 0.0, 0.0, 0.0, 1.0], &model::multiply(&model::trs_matrix(*position, look.rotation, [1.0; 3]), &swap));
            push_character(&mut model, &mut casters, &mut ranges, chars, id, drawn, parts, place, false, false);
        }
    }
    // (the tower sites whose tower is not here: the site's mesh by its animation record, standing in the record's idle
    // (action 0x78) at the site's scale, FUN_1012b79c. Not a character: no shadow of the original's blob kind, nothing
    // to select. FUN_1012b657 would set a texture named `op1_side_beam` to the side's beam picture: none of the eight
    // meshes the captured sites name has a texture of that name, so nothing is set.)
    if statels && !world.grid && let Some(chars) = characters.as_mut() {
        chars.unseen = false;
        for (id, record, at, scale) in world.tower_stand_ins() {
            if let Some(parts) = chars.creature_parts(id, record, mao_formats::appearance::Action::Idle, 0.0, 1.0, &[], &[], None, None, None, &[]) {
                let place = model::multiply(&[scale, 0.0, 0.0, 0.0, 0.0, scale, 0.0, 0.0, 0.0, 0.0, scale, 0.0, 0.0, 0.0, 0.0, 1.0], &model::multiply(&model::trs_matrix(at, [0.0, 0.0, 0.0, 1.0], [1.0; 3]), &swap));
                let base = model.parts.len();
                for (k, p) in parts.into_iter().enumerate() {
                    model.parts.push(p);
                    model.instances.push((base + k, place));
                }
            }
        }
    }
    for (&id, &(position, _)) in &world.entities {
        if !include(id) {
            continue;
        }
        // (another character is drawn where it catches up with its place: `reconcile`)
        let position = if id == world.own { position } else { world.drawn_place(id, position) };
        let q = world.rotations.get(&id).copied().unwrap_or([0.0, 0.0, 0.0, 1.0]);
        let place = model::multiply(&model::trs_matrix(position, q, [1.0; 3]), &swap);
        let deform = world.deforms.get(&id).map(|(d, at)| (d, at.elapsed().as_secs_f32()));
        if let (Some(info), Some(chars)) = (world.infos.get(&id).filter(|i| i.template.is_some() && !world.grid), characters.as_mut()) {
            let moving = world.shows_moving(id, Duration::from_millis(900));
            // (one the server sent running runs: its own run where its template has one)
            // (a creature in deep water swims, as the original's FUN_1006c370 plays 0x85 or 0xc3 whatever the body)
            let action = match (moving, world.path_runs.contains(&id)) {
                _ if world.swimming.contains(&id) => if moving { mao_formats::appearance::Action::Swim } else { mao_formats::appearance::Action::IdleSwim },
                (true, true) => mao_formats::appearance::Action::Run,
                (true, false) => mao_formats::appearance::Action::Walk,
                (false, _) => mao_formats::appearance::Action::Idle,
            };
            // (an attack swings the weapon the server said the creature holds in the place it names. Most creatures are
            // told to hold none, and they swing all the same: template 0, `creature_parts`. Until 2026-11-17 a creature
            // with no weapon item never swung at all: Arete's dockers and collectors stood still while they hit.)
            // (an attack that names one of the creature's natural weapons by its code swings that one: CMB-016)
            let natural = world.swing_codes.get(&id).is_some_and(|&c| c != 0 && info.natural_weapons.iter().any(|w| w.2 == c));
            let swing = world.swings.get(&id).map(|&(slot, began, pick, class)| (world.weapons.get(&(id, slot as u8)).copied().filter(|&w| w != 0).unwrap_or(if natural { NATURAL_WEAPON } else { 0 }), slot, began, pick, class));
            chars.creature_fight.insert(id, world.fighting.contains_key(&id));
            chars.creature_body = Some((info.breed, info.sex));
            let scale = world.body_scale(id);
            let drawn = (info.template.unwrap_or(0), scale);
            chars.looked_at(id, drawn, position, view);
            // (the weapons the server said it holds hang in its hands, as a person's do: `gear_with_weapons`. Until
            // 2026-12-31 a creature was drawn with its update's meshes alone: the cyborgs fired with empty hands.)
            let held = [6u8, 8].map(|slot| world.weapons.get(&(id, slot)).copied().filter(|&w| w != 0));
            // (a melee energy weapon in its hand glows: `blade`)
            chars.blade_tints = held.map(|t| t.and_then(blade_tint));
            let gear = gear_with_weapons(&info.meshes, held, &weapon_mesh);
            if let Some(parts) = chars.creature_parts(id, info.template.unwrap(), action, (id % 997) as f32 * 3.0, 1.0, &info.textures, &info.clothes, deform, world.held_action(id), swing, &gear) {
                // (the creature at the size its update gives it, a percentage of its template's: the original's dynel
                // takes its `Scale` stat as the body's scale, `SetBodyScale`, Gamecode FUN_100892ca; the bosses of Arete
                // Landing are ordinary creatures at 600. With it what its running programs add to the stat,
                // `World::body_scale`: a camp's boss at 136 with a program that adds 100 stands at 236.)
                let place = if scale != 100 {
                    let k = scale as f32 / 100.0;
                    model::multiply(&[k, 0.0, 0.0, 0.0, 0.0, k, 0.0, 0.0, 0.0, 0.0, k, 0.0, 0.0, 0.0, 0.0, 1.0], &place)
                } else {
                    place
                };
                push_character(&mut model, &mut casters, &mut ranges, chars, id, drawn, parts, place, id == world.own, true);
                continue;
            }
        }
        // (a polymorphed character is drawn as the creature it became; in the Grid everyone is its triangle: the stat getter
        // FUN_10059399 sets `Features` bit 0x800 there and FUN_100524b2 then takes FUN_10058088's template)
        // (a character wearing a Yalmaha is drawn as the craft, by the same road: the wear list's `ChangeMesh` without criteria
        // sets `MonsterData` as a polymorph's does, FUN_100a7aa2, and its 0xcf76 the `Scale` stat the body is drawn at,
        // `SetBodyScale`; flying, the craft plays its template's animation for the fly action, which for want of one is its
        // walk, FUN_10010b3c's fallback of 0xb3, `Template::animation_candidates`)
        // (a body known both ways, from the update's `MonsterData` and from the polymorph program running, is one
        // body, at the update's scale)
        // (a character in a mech is drawn as the mech, whose `MonsterData` and `Scale` the stat getter reads in place of its
        // own, FUN_100590b8: `World::mech_body`)
        let mech = world.mech_body(id).filter(|_| !world.grid);
        let craft = mech.or_else(|| world.crafts.get(&id).copied().filter(|c| !world.grid && world.morphs.get(&id).is_none_or(|m| *m == c.0)));
        let creature = if world.grid { Some(GRID_TEMPLATE) } else if mech.is_some() { craft.map(|c| c.0) } else { world.morphs.get(&id).copied().or(craft.map(|c| c.0)) };
        if let (Some(creature), Some(chars)) = (creature, characters.as_mut()) {
            let moving = if id == world.own { world.own_moving } else { world.shows_moving(id, Duration::from_millis(700)) };
            let speed = world.speeds.get(&id).copied().unwrap_or(0.0);
            use mao_formats::appearance::Action;
            let action = match world.strafing.get(&id).copied().unwrap_or(0) {
                _ if craft.is_some() && world.flies(id) => Action::Hover,
                // (a polymorphed swimmer plays its creature's `swim` (0x85) or `idle-swim` (0xc3), FUN_1006c370; until
                // 2026-12-08 it walked and ran on the water's surface)
                _ if world.swimming.contains(&id) => if moving { Action::Swim } else { Action::IdleSwim },
                _ if !moving => Action::Idle,
                -1 => Action::StrafeLeft,
                1 => Action::StrafeRight,
                _ if world.backing.get(&id).copied().unwrap_or(false) => if world.runs(id, speed) { Action::RunBack } else { Action::WalkBack },
                _ if world.runs(id, speed) => Action::Run,
                _ => Action::Walk,
            };
            let drawn = (creature, craft.map_or(100, |c| c.1));
            chars.looked_at(id, drawn, position, view);
            // (it swings and takes its fight stance as the creature it is drawn as: `World::body_swing`)
            chars.creature_fight.insert(id, world.fighting.contains_key(&id));
            if let Some(parts) = chars.creature_parts(id, creature, action, (id % 997) as f32 * 3.0, MORPH_ANIM_RATE, &[], &[], deform, world.held_action(id), world.body_swing(id), &[]) {
                let place = match craft {
                    Some((_, scale)) => model::multiply(&craft_scale(scale), &place),
                    None => place,
                };
                push_character(&mut model, &mut casters, &mut ranges, chars, id, drawn, parts, place, id == world.own, true);
                continue;
            }
        }
        let info = world.infos.get(&id).filter(|i| i.is_humanoid());
        if let (Some(info), Some(chars)) = (info, characters.as_mut()) {
            // (a social action in progress plays over the movement on the character's animation stack, and so does a cast's:
            // `CastAnimation`)
            let social = world.social_now(id);
            chars.social_looping = social.is_some_and(|s| s.2);
            let social = social.map(|(name, began, _)| (name, began));
            // (an attack swings the weapon held in the place it names: the server's WeaponItemFullUpdate, or our own inventory)
            // (Brawl and Dimach swing their own item, not the weapon: `World::swing_item`)
            let swing = world.swings.get(&id).and_then(|&(slot, began, pick, class)| {
                let template = world.swing_item(id, class).or_else(|| world.weapon_of(id, slot))?;
                Some((template, slot, began, pick, class))
            });
            // (the weapon in hand: place 6, else 8, else 0, as FUN_1003cce2 looks; drawn while fighting)
            let fighting = world.fighting.contains_key(&id);
            let weapon = [6u32, 8, 0].into_iter().find_map(|slot| {
                let template = world.weapons.get(&(id, slot as u8)).copied().or_else(|| (id == world.own).then(|| world.inventory.as_ref()?.iter().find(|e| e.slot == slot).map(|e| e.low_id)).flatten())?;
                Some((template, slot))
            });
            // Movement animates while the position changes (our own is sampled every frame, the others' every few hundred ms).
            let moving = if id == world.own { world.own_moving } else { world.shows_moving(id, Duration::from_millis(700)) };
            let speed = world.speeds.get(&id).copied().unwrap_or(0.0);
            // The original's choice (FUN_1006c370): a sidestep plays walk-left/right, moving against the facing the back
            // animations; walking is 1.5 units a second and running from 3 (backwards) or 5, so 2.2 tells them apart.
            // (one's own character runs or walks by its mode, as the original's FUN_1006c370 does; the others by theirs too
            // where it is known, else by their speed)
            let running = if id == world.own { !world.own_walking } else { world.runs(id, speed) };
            // (the body's build and robe, as FUN_100585bf asks for the body: the `Fatness` stat 47, which the full update
            // sets (FUN_1007835c from the packed word) and a `Stat` message changes (FUN_1006288f → FUN_1003e464), and
            // the robe flag of the full update and the appearance update (FUN_10057800))
            chars.build = world.fatness(id);
            chars.robe = info.robe.unwrap_or(0) as i32;
            chars.crawling = id == world.own && world.own_crawling;
            // (a character running a vehicle program rides its board or bike)
            let vehicle = world.riding.get(&id).and_then(|&nano| chars.vehicle(nano, info.breed, info.sex));
            // (fly mode: one's own as the game loop has it; another's only when the server's spell list said so, `flying`.
            // A board's or bike's rider is left with the vehicle body's own movement animations here.)
            let flies = world.flies(id);
            let mode = if flies && vehicle.is_none() {
                Mode::Fly
            } else if world.swimming.contains(&id) {
                Mode::Swim
            } else if world.sneaking.contains(&id) {
                Mode::Sneak
            } else if running {
                Mode::Run
            } else {
                Mode::Walk
            };
            let action = movement_action(mode, moving, world.strafing.get(&id).copied().unwrap_or(0), world.backing.get(&id).copied().unwrap_or(false));
            chars.backwards = movement_backwards(mode, moving, world.strafing.get(&id).copied().unwrap_or(0), world.backing.get(&id).copied().unwrap_or(false));
            // (the `Scale` stat read in mode 3, as the callers of `SetBodyScale` read it: the stored value and what is worn adds)
            let scale = if id == world.own { Some(crate::derived::shown_one(&world.stats, &world.item_mods, 360)).filter(|&s| s > 0).unwrap_or(100) as f32 } else { world.others_scale(id) };
            let jumped = world.jumped.get(&id).map(|t| t.elapsed());
            // (A phase per entity keeps a crowd from moving in step.)
            // (a wielded weapon hangs on its hand, in a fight or out of one, where the worn meshes the server lists have
            // nothing on that hand already: `gear_with_weapons`)
            let held = [6u32, 8].map(|slot| world.weapon_of(id, slot));
            // (a melee energy weapon glows in its hand: `blade`)
            chars.blade_tints = held.map(|t| t.and_then(blade_tint));
            let gear = gear_with_weapons(world.equipment.get(&id).map_or(&[][..], |g| g.as_slice()), held, &weapon_mesh);
            let drawn = (vehicle.unwrap_or(0), scale.to_bits());
            chars.looked_at(id, drawn, position, view);
            if let Some(parts) = chars.parts(id, info.breed, info.sex, action, jumped, (id % 997) as f32 * 3.0, speed, scale, &info.textures, &info.clothes, &gear, social, swing, weapon, fighting, world.held_action(id), deform, vehicle) {
                push_character(&mut model, &mut casters, &mut ranges, chars, id, drawn, parts, place, id == world.own, false);
                continue;
            }
        }
        let player = world.names.get(&id).is_some_and(|n| n.1);
        // (MAO_COMBAT_LOG: who is drawn as a marker for want of a model, once each)
        if std::env::var_os("MAO_COMBAT_LOG").is_some() {
            static TOLD: std::sync::Mutex<std::collections::BTreeSet<u32>> = std::sync::Mutex::new(std::collections::BTreeSet::new());
            if TOLD.lock().is_ok_and(|mut t| t.insert(id)) {
                let info = world.infos.get(&id);
                eprintln!("no model: {id:#x} {:?} template {:x?} breed {:?} humanoid {:?} flags {:x?}", world.names.get(&id).map(|n| n.0.as_str()), info.and_then(|i| i.template), info.map(|i| i.breed), info.map(|i| i.is_humanoid()), info.map(|i| i.flags));
            }
        }
        // (one's own character with no body to draw for the moment is drawn as nothing, as the original has no such box:
        // the red stand-in showed at a zoning, before the new playfield's full update; the others keep theirs)
        if id == world.own {
            continue;
        }
        model.instances.push((if player { 3 } else { 1 }, place));
        model.instances.push((2, place));
    }
    // The machines (shop booths): one copy of each model's parts, an instance of each per machine.
    if let Some(chars) = characters.as_mut() {
        let mut copies: std::collections::HashMap<(u32, Option<u32>), Option<std::ops::Range<usize>>> = std::collections::HashMap::new();
        // (the doors that were used and have not closed again: a door with an animation swings, one without is not drawn)
        let door_of = world.door_of();
        let now = Instant::now();
        let open: std::collections::HashSet<u32> = door_of.iter().filter(|(_, n)| world.doors_open.get(n).is_some_and(|until| *until > now)).map(|(id, _)| *id).collect();
        for (&id, &(mesh, position, q)) in props {
            if !include(id) {
                continue;
            }
            let skin = world.prop_textures.get(&id).copied();
            let animated = chars.prop_parts(mesh).is_some_and(|(_, a)| a.iter().any(Option::is_some));
            if open.contains(&id) && !animated {
                continue;
            }
            let time = prop_pose_time(world, chars, &door_of, id, mesh);
            if let Some(time) = time {
                // (a moving machine or door: its own copy of the parts at its time)
                let Some((parts, anims)) = chars.prop_parts(mesh) else { continue };
                let place = model::multiply(&model::trs_matrix(position, q, [1.0; 3]), &swap);
                for (p, a) in parts.iter().zip(anims) {
                    let mut p = p.clone();
                    if let Some(a) = a {
                        let (w, visible) = a.world_at(time);
                        if !visible {
                            continue;
                        }
                        p.world = w;
                        if let Some(t) = a.texture_at(time) {
                            shift_uv(&mut p, t);
                        }
                    }
                    outer_texture(&mut p, skin);
                    model.parts.push(p);
                    model.instances.push((model.parts.len() - 1, place));
                }
                continue;
            }
            let range = copies
                .entry((mesh, skin))
                .or_insert_with(|| {
                    let (parts, _) = chars.prop_parts(mesh)?;
                    let start = model.parts.len();
                    model.parts.extend(parts.iter().cloned().map(|mut p| {
                        outer_texture(&mut p, skin);
                        p
                    }));
                    Some(start..model.parts.len())
                })
                .clone();
            let Some(range) = range else { continue };
            let place = model::multiply(&model::trs_matrix(position, q, [1.0; 3]), &swap);
            model.instances.extend(range.map(|i| (i, place)));
        }
    }
    // The statels' moving parts near the character, at the clock's time.
    if statels {
        let time = animation_clock();
        let own = world.position_of(world.own);
        for a in world.animated_statels.iter() {
            let (part, anim) = &*a.part;
            // (Z-up place: x, z, y)
            if let Some(o) = own {
                let (dx, dz) = (a.place[12] - o[0], a.place[13] - o[2]);
                if dx * dx + dz * dz > STATEL_ANIMATION_RANGE * STATEL_ANIMATION_RANGE {
                    continue;
                }
            }
            let (w, visible) = anim.world_at(time);
            if !visible {
                continue;
            }
            let mut p = part.clone();
            p.world = w;
            if let Some(t) = anim.texture_at(time) {
                shift_uv(&mut p, t);
            }
            model.parts.push(p);
            model.instances.push((model.parts.len() - 1, a.place));
        }
    }
    (model, casters, ranges)
}

/// The moment of its animation a machine or door is drawn at, and met by the mouse at: a door's is its state's; another
/// thing's what its `AnimPlay` and `AnimPos` say, and without them it stands in its first pose like a thing that has no
/// animation (None, as for a model with none).
fn prop_pose_time(world: &World, chars: &mut Characters, door_of: &BTreeMap<u32, u8>, id: u32, mesh: u32) -> Option<f32> {
    let anims = &chars.prop_parts(mesh)?.1;
    if !anims.iter().any(Option::is_some) {
        return None;
    }
    let length = anims.iter().flatten().map(|a| a.length()).fold(0.0, f32::max);
    match door_of.get(&id) {
        Some(&n) => Some(world.door_time(n, length)),
        None => world.prop_anim.get(&id).and_then(|&(play, pos, since)| prop_anim_time(play, pos, since.elapsed().as_secs_f32(), animation_clock(), length)),
    }
}

/// How far from the character the statels' moving parts are drawn.
const STATEL_ANIMATION_RANGE: f32 = 250.0;

/// The time a thing's model is shown at, or `None` for its first pose, as Gamecode steps it each frame (FUN_10088970,
/// called from the things' frame step FUN_10089f0a) from its `AnimPlay` (stat 501): 2 goes forward for ever and 4 backward
/// (the mesh's loop wraps the time); 3 goes forward once and stays at the end, 5 backward once and stays at the start (the
/// original then sets `AnimPlay` to 1; opening a thing is `AnimPos` 1 with `AnimPlay` 3, closing it `AnimPos` 2 with
/// `AnimPlay` 5: FUN_1008563d, FUN_10085684); any other value leaves the time alone: at the start, or at the end with
/// `AnimPos` (stat 500) 2 (FUN_100877ec). `elapsed`: the seconds since the stats were told; `clock`: the looping time.
pub(crate) fn prop_anim_time(play: u32, pos: u32, elapsed: f32, clock: f32, length: f32) -> Option<f32> {
    if length <= 0.0 {
        return None;
    }
    match play {
        2 => Some(clock),
        4 => Some(length - clock % length),
        3 => Some(elapsed.min(length)),
        5 => Some((length - elapsed).max(0.0)),
        _ => (pos == 2).then_some(length),
    }
}

/// The seconds the looping animations (the statels', the machines') are at.
fn animation_clock() -> f32 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f32()
}

/// A part's texture coordinates through its animation's texture transform (randy31's `rasterize`: the texture matrix
/// `u * a + c`, `v * b + d` on stages 0 and 1).
fn shift_uv(p: &mut Part, [a, b, c, d]: [f32; 4]) {
    for v in &mut p.vertices {
        v.uv = [v.uv[0] * a + c, v.uv[1] * b + d];
    }
}

/// `ChangeOuterTexture`: DisplaySystem's FUN_10071064 puts the outer request's texture on each material whose name has
/// neither "face" nor "under" in it (FUN_10070f1f).
fn outer_texture(p: &mut Part, skin: Option<u32>) {
    if let Some(t) = skin.filter(|_| !p.material.name.contains("face") && !p.material.name.contains("under")) {
        p.material.textures.fill((0xf6954, t));
    }
}

/// The playfield with a marker at each entity (the character in red, the
/// others in blue).
fn show_world(game: &str, playfield: u32, world: &World, image: Option<&str>) -> Result<(), String> {
    let db = Arc::new(ResourceDatabase::open_game(Path::new(game)).map_err(|e| e.to_string())?);
    let mut scene: Model = crate::load_terrain(&db, playfield).unwrap_or_default();
    let part_mesh = crate::add_props(game, &db, playfield, &mut scene);
    if scene.instances.is_empty() {
        let ground = scene.parts.len();
        scene.instances.extend((0..ground).map(|i| (i, model::IDENTITY)));
    }
    if let Some(shell) = crate::load_room_shell(&db, playfield) {
        let base = scene.parts.len();
        scene.instances.extend((0..shell.parts.len()).map(|i| (base + i, model::IDENTITY)));
        scene.parts.extend(shell.parts);
    }
    if let Ok(t) = crate::load_terrain_data(&db, playfield) {
        let started = Instant::now();
        let ground_parts = crate::load_terrain(&db, playfield).map(|m| m.parts.len()).unwrap_or(0);
        let collision = surface_collision(&db, playfield).unwrap_or_else(|| build_collision(&scene, ground_parts, &crate::Textures::new(db.clone()), &passable_parts(&db, &part_mesh)));
        eprintln!("collision: {} triangles in {:?}", collision.len(), started.elapsed());
        for (id, (p, _)) in world.entities.iter().take(6) {
            eprintln!("entity {id}: server y {:.2}, ground model {:.2}", p[1], t.height_at(p[0], p[2], t.height_scale));
        }
    }
    let started_characters = Instant::now();
    let mut characters = Characters::new(db.clone()).ok();
    profile!("[profile] Characters::new {:?}", started_characters.elapsed());
    let mut world_props = world.props.clone();
    world_props.extend(crate::static_props(&db, playfield).into_iter().map(|(k, p, _)| (k, p)));
    eprintln!("{} machines with a model", world_props.len());
    let (overlay, _, _) = overlay_model(world, &world_props, &mut characters, &|_| true, true, None);
    let offset = scene.parts.len();
    scene.parts.extend(overlay.parts);
    scene.instances.extend(overlay.instances.into_iter().map(|(i, m)| (i + offset, m)));
    let textures = crate::Textures::new(db);
    match image {
        Some(out) => crate::viewer::headless(&scene, &textures, out),
        None => crate::viewer::window(scene, textures, None),
    }
}

/// What blocks a walking character as the original has it: the playfield's zones' collision surfaces (database type
/// 0xf424d, the zone's id the instance, which `n3Zone_t::LoadSurface` 0x1001a947 loads into each cell). None when the
/// playfield has none (a generated dungeon) or `MAO_VISUAL_COLLISION=1` asks for the props' meshes instead.
fn surface_collision(db: &ResourceDatabase, playfield: u32) -> Option<mao_formats::collision::Collision> {
    if std::env::var("MAO_VISUAL_COLLISION").is_ok_and(|v| v == "1") {
        return None;
    }
    zone_surfaces(db, playfield).0
}

/// The playfield's zones' surfaces: the collision built from their triangles (none without any surface) and their ways out
/// (the teleportals, `n3SurfaceResource_t::GetTeleportalArea`).
fn zone_surfaces(db: &ResourceDatabase, playfield: u32) -> (Option<mao_formats::collision::Collision>, Vec<mao_formats::surface::Teleportal>, Option<Arc<mao_formats::zones::Zones>>) {
    let mut teleportals = Vec::new();
    let mut collision = mao_formats::collision::Collision::default();
    let mut records = mao_formats::zones::Zones::default();
    let (mut zones, mut failed) = (0, 0);
    let Ok(ids) = db.ids() else { return (None, teleportals, None) };
    // (a generated building: each room's surfaces are its template room's zone's, moved from the template's layout to the room)
    let generated = crate::generated_rooms(db, playfield).zip(crate::template_rooms(db, playfield));
    let ids: Vec<mao_formats::resource::Id> = ids.flatten().filter(|i| i.kind == mao_formats::surface::KIND && i.instance >> 16 == playfield).collect();
    let copies: Vec<(mao_formats::resource::Id, Option<(mao_formats::rooms::Room, mao_formats::rooms::Room)>)> = match &generated {
        Some(((rooms, sources), template)) => rooms
            .rooms
            .iter()
            .zip(sources)
            .filter_map(|(room, &source)| {
                let id = *ids.iter().find(|i| (i.instance & 0xffff) as usize == source)?;
                Some((id, Some((template.rooms.get(source)?.clone(), room.clone()))))
            })
            .collect(),
        None => ids.into_iter().map(|i| (i, None)).collect(),
    };
    let began = Instant::now();
    // The zones read and parsed on several cores, each kept in the list's order; then their triangles added to the
    // vehicle's records and to the camera's collision, each on a thread of its own (the same records and collision, in
    // the same order, as one after another: a zoning into Jobe Research spent 0.9 s on it).
    let workers = std::thread::available_parallelism().map_or(2, |n| n.get()).min(8).min(copies.len()).max(1);
    let parsed: Vec<Option<mao_formats::surface::Surface>> = std::thread::scope(|scope| {
        let handles: Vec<_> = copies.chunks(copies.len().div_ceil(workers).max(1)).map(|chunk| scope.spawn(move || chunk.iter().map(|(id, _)| db.get(*id).ok().flatten().and_then(|o| mao_formats::surface::parse(&o))).collect::<Vec<_>>())).collect();
        handles.into_iter().flat_map(|h| h.join().expect("a surfaces' thread")).collect()
    });
    let mut kept = Vec::new();
    for ((_, moved), parsed) in copies.iter().zip(parsed) {
        let Some(mut surface) = parsed else {
            failed += 1;
            continue;
        };
        if let Some((from, to)) = moved {
            for t in &mut surface.triangles {
                for v in t.iter_mut() {
                    *v = mao_formats::rooms::move_between(from, to, *v);
                }
            }
            surface.teleportal = None;
        }
        zones += 1;
        teleportals.extend(surface.teleportal);
        kept.push(surface.triangles);
    }
    if failed > 0 {
        eprintln!("playfield {playfield}: {failed} collision surfaces could not be read");
    }
    // (an interior's floors are its rooms' tile-map heights, not in the surfaces: `n3RoomSurface_t`)
    let floors = if zones > 0 { crate::room_floors(db, playfield) } else { None };
    std::thread::scope(|scope| {
        scope.spawn(|| {
            // (as they are for the vehicle)
            for triangles in &kept {
                records.add(triangles);
            }
            if let Some((floors, cells)) = &floors {
                records.add(floors);
                records.add_rooms(cells);
            }
        });
        // (the game's y up, the viewer's z, for the old tests)
        for triangles in &kept {
            for t in triangles {
                collision.add(t.map(|v| [v[0], v[2], v[1]]));
            }
        }
    });
    profile!("[profile] surfaces of {playfield}: {:?}", began.elapsed());
    ((zones > 0).then_some(collision), teleportals, (zones > 0).then(|| Arc::new(records)))
}

/// What blocks a walking character: the props' opaque triangles (a part
/// whose texture has see-through pixels, such as foliage, is left out).
fn build_collision(scene: &Model, ground_parts: usize, textures: &crate::Textures, passable: &std::collections::HashSet<usize>) -> mao_formats::collision::Collision {
    let mut texture_opaque: std::collections::HashMap<(u32, u32), bool> = std::collections::HashMap::new();
    let mut part_opaque: std::collections::HashMap<usize, bool> = std::collections::HashMap::new();
    let mut collision = mao_formats::collision::Collision::default();
    for &(i, m) in &scene.instances {
        if i < ground_parts || passable.contains(&i) {
            continue;
        }
        let part = &scene.parts[i];
        let opaque = *part_opaque.entry(i).or_insert_with(|| {
            part.material.opacity >= 0.99
                && part.material.textures.first().is_none_or(|&(kind, instance)| {
                    *texture_opaque.entry((kind, instance)).or_insert_with(|| textures.is_opaque(kind, instance))
                })
        });
        if !opaque {
            continue;
        }
        let w = model::multiply(&part.world, &m);
        let at = |k: u16| {
            let p = part.vertices[k as usize].position;
            [p[0] * w[0] + p[1] * w[4] + p[2] * w[8] + w[12], p[0] * w[1] + p[1] * w[5] + p[2] * w[9] + w[13], p[0] * w[2] + p[1] * w[6] + p[2] * w[10] + w[14]]
        };
        for t in part.indices.chunks_exact(3) {
            collision.add([at(t[0]), at(t[1]), at(t[2])]);
        }
    }
    collision
}

/// A map that can be emptied (to clear several of different types at once).
trait ClearMap {
    fn clear_all(&mut self);
}

impl<V> ClearMap for BTreeMap<u32, V> {
    fn clear_all(&mut self) {
        self.clear();
    }
}

/// The prop parts that are not solid: the meshes whose names say they are
/// whompah entrances, doors or gates (the server zones a character that
/// walks into them).
fn passable_parts(db: &ResourceDatabase, part_mesh: &std::collections::HashMap<usize, u32>) -> std::collections::HashSet<usize> {
    let object = db.get(mao_formats::resource::Id { kind: 0xf424a, instance: 1 }).ok().flatten();
    let Some(index) = object.and_then(|o| mao_formats::instances::Instances::parse(&o).ok()) else { return Default::default() };
    let names: std::collections::HashMap<u32, String> = index.iter().filter(|(kind, _, _)| *kind == 0xf6951).map(|(_, name, instance)| (instance, name.to_lowercase())).collect();
    part_mesh
        .iter()
        .filter(|(_, mesh)| names.get(mesh).is_some_and(|n| n.contains("whompa_entrance") || n.contains("_door") || n.contains("wallgate")))
        .map(|(&part, _)| part)
        .collect()
}

/// A playfield loaded for walking in: what to draw, the ground's heights (when
/// its tile-map is of a layout we can read) and what blocks.
pub(crate) struct Area {
    pub(crate) scene: Model,
    pub(crate) terrain: Option<Arc<mao_formats::terrain::Terrain>>,
    pub(crate) collision: mao_formats::collision::Collision,
    /// The whompah booths (x, height, z).
    pub(crate) booths: Vec<[f32; 3]>,
    /// Their signs: where each says its booth leads (`whompah::signs`).
    pub(crate) booth_signs: Vec<([f32; 3], crate::whompah::Sign)>,
    /// The playfield's areas and their environments (light and fog by where the character stands), and the playfield's
    /// own environment bytes (the base the areas blend into).
    pub(crate) areas: Vec<mao_formats::areas::Area>,
    pub(crate) base_environment: Option<[u8; 26]>,
    /// The zones' ways out (standing in one starts a teleport try).
    pub(crate) teleportals: Vec<mao_formats::surface::Teleportal>,
    /// The zones' surfaces for the vehicle (none without any).
    pub(crate) zones: Option<Arc<mao_formats::zones::Zones>>,
    /// The statels' moving parts, drawn each frame.
    pub(crate) animated: Vec<crate::AnimatedPart>,
    /// An interior's rooms (their doorways and which parts are each room's), when the playfield is made of rooms.
    pub(crate) interior: Option<Arc<crate::interior::Interior>>,
    /// The feet of the waterfalls (x, height, z), for the fall effect (`liquid::fall_effects`).
    pub(crate) falls: Vec<[f32; 3]>,
    /// The statels' own effects (`crate::statel_effects`): each one's template, with the colour and size its
    /// connector's name gives it, and its place in the viewer's world.
    pub(crate) statel_effects: Vec<(mao_formats::attractors::Effect, crate::effects::Stand)>,
    /// The lamps, for the client's own lighting (`crate::lamps`).
    pub(crate) lamps: Vec<mao_render::PointLight>,
}

/// The statels' effects grouped for the viewer: one effect for each template in each colour and size, with its places.
/// (An effect whose template the client cannot play is dropped. The Whom-Pah pillars' 96003, the beam of light over
/// each pillar, has been played since the veins were, kind 3014.)
pub(crate) fn group_statel_effects(list: Vec<(mao_formats::attractors::Effect, crate::effects::Stand)>, gfx: Option<&mao_formats::gfx::Gfx>) -> Vec<(mao_formats::gfx::Visual, Vec<crate::effects::Stand>)> {
    type Key = (i32, Option<[u32; 4]>, Option<u32>);
    let mut groups: std::collections::BTreeMap<Key, (mao_formats::attractors::Effect, Vec<crate::effects::Stand>)> = std::collections::BTreeMap::new();
    for (effect, at) in list {
        let key = (effect.id, effect.colour.map(|c| c.map(f32::to_bits)), effect.radius.map(f32::to_bits));
        groups.entry(key).or_insert_with(|| (effect, Vec::new())).1.push(at);
    }
    groups.into_values().filter_map(|(effect, places)| Some((crate::effects::statel_visual(gfx?, &effect)?, places))).collect()
}

pub(crate) fn load_area(game: &str, db: &Arc<ResourceDatabase>, playfield: u32) -> Result<Area, String> {
    load_area_with(game, db, playfield, None)
}

/// [`load_area`] that also decodes the textures the scene uses into `prefetch` while the collision is built (the two are independent,
/// so the playfield is ready after the longer of them, not both).
pub(crate) fn load_area_with(game: &str, db: &Arc<ResourceDatabase>, playfield: u32, prefetch: Option<&crate::Textures>) -> Result<Area, String> {
    let started = Instant::now();
    // An interior has no ground at all (only props).
    let mut scene = crate::load_terrain(db, playfield).unwrap_or_default();
    let terrain = crate::load_terrain_data(db, playfield).ok().map(Arc::new);
    let ground_parts = scene.parts.len();
    profile!("[profile] area {playfield}: terrain {:?}", started.elapsed());
    let mut animated = Vec::new();
    let part_mesh = crate::add_props_with(game, db, playfield, &mut scene, Some(&mut animated));
    profile!("[profile] area {playfield}: props {:?} ({} parts, {} moving)", started.elapsed(), scene.parts.len(), animated.len());
    if scene.instances.is_empty() {
        scene.instances.extend((0..ground_parts).map(|i| (i, model::IDENTITY)));
    }
    // An interior made of rooms (a shop instance): their floors and walls.
    let mut interior = None;
    let ground_parts = if terrain.is_none() {
        let before = scene.parts.len();
        if let Some((shell, mut rooms)) = crate::load_room_shell_parts(db, playfield) {
            let base = scene.parts.len();
            scene.instances.extend((0..shell.parts.len()).map(|i| (base + i, model::IDENTITY)));
            scene.parts.extend(shell.parts);
            for range in &mut rooms.parts {
                *range = range.start + base..range.end + base;
            }
            interior = Some(Arc::new(rooms));
        }
        // (the shell is solid ground, not a prop: collision counts it with the ground)
        let _ = before;
        ground_parts
    } else {
        ground_parts
    };
    let before_collision = started.elapsed();
    // (the textures are decoded once, on every core, for the upload and for the collision's opacity check)
    let own_textures;
    let textures = match prefetch {
        Some(textures) => textures,
        None => {
            own_textures = crate::Textures::new(db.clone());
            &own_textures
        }
    };
    // The zones' surfaces are read on a thread of their own while the textures are decoded: neither needs the other, and
    // each was a large part of a zoning in turn (Nascense Frontier: 0.45 s of surfaces after 0.8 s of textures).
    // Trigger areas are walked into, not blocked by: whompah entrances, doors and gates.
    let ((surfaces, teleportals, zones), passable) = std::thread::scope(|scope| {
        let surfaces = scope.spawn(|| zone_surfaces(db, playfield));
        let passable = scope.spawn(|| passable_parts(db, &part_mesh));
        if prefetch.is_some() {
            textures.prefetch(&scene);
            profile!("[profile] area {playfield}: textures decoded {:?} (thread ms: decode, levels, blocks {:?})", started.elapsed(), crate::Textures::decode_times());
        }
        (surfaces.join().expect("the surfaces' thread"), passable.join().expect("the passable parts' thread"))
    });
    let surfaces = surfaces.filter(|_| !std::env::var("MAO_VISUAL_COLLISION").is_ok_and(|v| v == "1"));
    let collision = match surfaces {
        Some(c) => {
            if std::env::var("MAO_COMPARE_COLLISION").is_ok() {
                let visual = build_collision(&scene, ground_parts, textures, &passable);
                eprintln!("collision: surfaces {} triangles {:?}; visual meshes {} triangles {:?}", c.len(), c.bounds(), visual.len(), visual.bounds());
            }
            c
        }
        None => build_collision(&scene, ground_parts, textures, &passable),
    };
    profile!("[profile] area {playfield}: collision {:?} (after {before_collision:?})", started.elapsed());
    eprintln!("playfield {playfield}: collision {} triangles", collision.len());
    let mut booths = crate::whompah_booths(game, db, playfield);
    let booth_signs = crate::whompah::signs(game, db, playfield);
    if terrain.is_none() {
        // An interior's way out is marked by its door blocker: offer it like a booth (labelled, and the Go button walks there).
        booths.extend(crate::door_markers(game, db, playfield));
    }
    let areas = mao_formats::areas::load(db, playfield);
    if !areas.is_empty() {
        eprintln!("playfield {playfield}: {} areas ({} with an environment)", areas.len(), areas.iter().filter(|a| a.takes_part()).count());
    }
    let anarchy = mao_formats::playfield::load_anarchy(db, playfield);
    // (the playfield's liquid, for the effects that ask for it: `liquid.rs`)
    let liquid = anarchy.as_ref().map(|a| std::sync::Arc::new(crate::liquid::Liquid::new(&a.water)));
    crate::liquid::set_current(liquid.clone());
    // (the feet of its waterfalls, for the fall effect: `liquid::fall_effects` over the playfield's surface as the vehicle has it,
    // or without surfaces the tile-map ground held 1.2 under the liquid)
    let ground = zones.clone().map(|z| crate::vehicle::Ground { zones: z, terrain: terrain.as_ref().map(|t| (t.clone(), t.height_scale)), offset: 0.0 });
    let closest = |p: [f32; 3]| -> Option<f32> {
        match &ground {
            Some(g) => {
                let mut q = p;
                if g.veto(&mut q, None) {
                    return None;
                }
                Some(g.closest(p).0[1])
            }
            None => {
                let h = terrain.as_ref()?.height_at(p[0], p[2], terrain.as_ref()?.height_scale);
                Some(liquid.as_ref().and_then(|l| l.at(p)).map_or(h, |s| h.max(s.height - 1.2)))
            }
        }
    };
    let falls = anarchy.as_ref().map_or(Vec::new(), |a| crate::liquid::fall_effects(&a.water, &closest));
    // (the statels' own effects: a campfire's fire, a chimney's smoke, a lamp's halo; the ones whose name gives them a
    // colour or a size of their own with it, `Visual::with_overrides`)
    let statel_effects: Vec<(mao_formats::attractors::Effect, crate::effects::Stand)> = crate::statel_effects(game, db, playfield);
    if !statel_effects.is_empty() {
        eprintln!("playfield {playfield}: {} statel effects", statel_effects.len());
    }
    if !falls.is_empty() {
        eprintln!("playfield {playfield}: the fall effect at {} places", falls.len());
    }
    let base_environment = anarchy.and_then(|a| a.environment);
    if let Some(e) = &base_environment {
        eprintln!("playfield {playfield}: environment weather {:?} ambient {:?} fog {:?} density {}", &e[..8], &e[19..22], &e[22..25], e[25]);
    }
    // (the lamps, for the client's own lighting)
    let lamps = crate::lamps::lights(game, db, playfield);
    // (the snowy statels, for the client's own breath in the cold)
    crate::breath::note_playfield(game, db, playfield);
    // (the statels of snow or ice, where the footprints are left on the snow's meshes: `footprints.rs`)
    crate::footprints::note_playfield(game, db, playfield);
    let mut area = Area { scene, terrain, collision, booths, booth_signs, areas, base_environment, teleportals, zones, animated, interior, falls, statel_effects, lamps };
    // (`MAO_HOUSES=<hex>`: a city's houses for the offline views, `crate::houses::from_env`)
    if let Some(houses) = crate::houses::from_env() {
        crate::houses::add(db, &houses, &mut area.scene, &mut area.collision, area.zones.as_mut().and_then(Arc::get_mut));
    }
    Ok(area)
}

/// The label of each whompah booth (the Whom-Pah window's list and the map's dots): where it leads, as the server
/// showed when the booth was taken, else as the booth's sign says (with the station's own name where the sign has
/// one), else nothing.
pub(crate) fn booth_labels(playfield: u32, booths: &[[f32; 3]], signs: &[([f32; 3], crate::whompah::Sign)], destinations: &crate::whompah::Destinations, names: &std::collections::HashMap<u32, String>) -> Vec<([f32; 3], String)> {
    let named = |to: u32| names.get(&to).cloned().unwrap_or_else(|| format!("playfield {to}"));
    booths
        .iter()
        .map(|b| {
            let sign = crate::whompah::sign_at(signs, b[0], b[2]);
            let text = match (destinations.get(playfield, b[0], b[2]), sign) {
                (Some(to), Some(crate::whompah::Sign { playfield: signed, station: Some(station) })) if signed == to => format!("Whom-Pah  >  {station} ({})", named(to)),
                (Some(to), _) => format!("Whom-Pah  >  {}", named(to)),
                (None, Some(crate::whompah::Sign { playfield: to, station: Some(station) })) => format!("Whom-Pah  >  {station} ({})", named(to)),
                (None, Some(sign)) => format!("Whom-Pah  >  {}", named(sign.playfield)),
                (None, None) => "Whom-Pah".to_string(),
            };
            // Over the booth, Z-up.
            ([b[0], b[2], b[1] + 3.4], text)
        })
        .collect()
}

/// The window with the world updating in it: a thread reads the game
/// server and sends the entities' markers over.
fn live(game: &str, playfield: u32, mut connection: Connection, mut state: World, session_key: [u8; 8]) -> Result<(), String> {
    // (the windows start where the original client's layout for this character has them: `layout.rs`, `aoprefs.rs`;
    // known before the first frame draws a window)
    crate::layout::set_character(state.own);
    crate::damage::set_own(state.own);
    crate::theme::set_game_dir(game);
    if let Some(db) = ITEM_DB.get() {
        state.no_flying = playfield_forbids_flying(db, playfield);
    }
    // The sound module (made and started once) and the game's sources, as `PlayfieldInit` (0x10016e94) asks with
    // `ActivateGameZone`.
    crate::audio::start(Path::new(game));
    crate::audio::with(|m| m.activate_game_zone());
    // (GUI.dll's `CharacterLoggedInMessage` (0x10016f8f) starts the music: `PlayStartupMusic`)
    if !MUSIC_STARTED.swap(true, std::sync::atomic::Ordering::SeqCst) {
        crate::audio::with(|m| m.play_startup_music());
    }
    let db = Arc::new(ResourceDatabase::open_game(Path::new(game)).map_err(|e| e.to_string())?);
    // (before the first message is read: the things the server announces on entering are named and drawn by their item
    // templates. Set after the entering, as it was, the first ones announced in a run had neither name nor model and could
    // not be used: Arete Landing's cargo box and the junk about it, until the next zoning.)
    let _ = ITEM_DB.set(db.clone());
    crate::effects::load_calibration(game);
    let textures = crate::Textures::new(db.clone());
    let Area { scene, terrain, collision, booths, booth_signs, areas, base_environment, teleportals, zones, animated, interior, falls, statel_effects, lamps } = load_area_with(game, &db, playfield, Some(&textures))?;
    state.animated_statels = Arc::new(animated);
    state.grid = is_grid(&areas);
    let thread_textures = textures.clone_handle();
    let started_props = Instant::now();
    state.set_static_props(crate::static_props(&db, playfield));
    state.prop_textures.extend(crate::static_prop_textures(&db, playfield));
    state.prop_anim.extend(crate::static_prop_anims(&db, playfield).into_iter().map(|(k, (play, pos))| (k, (play, pos, Instant::now()))));
    state.approach_doors = crate::approach_doors(&db, playfield);
    state.door_stats = crate::door_stats(&db, playfield);
    state.door_sounds = table_door_sounds(&db, playfield);
    state.table = crate::table_dynels(&db, playfield);
    state.table_meshes = crate::table_pick_meshes(&db, playfield);
    state.mission_kinds = crate::mission_terminals(&db, playfield);
    profile!("[profile] static_props {:?}", started_props.elapsed());
    let land = play::Land { playfield, terrain, collision: Arc::new(collision), zones, teleportals, areas, base_environment, booths, booth_signs };
    // The interface: the names of the playfields, and where the booths lead.
    let names: std::collections::HashMap<u32, String> = mao_formats::playfield::all(&db).into_iter().map(|p| (p.number, p.name.trim().to_string())).collect();
    let _ = PLAYFIELD_NAMES.set(names.clone());
    let destinations = crate::whompah::Destinations::load();
    state.playfield = playfield;
    // (a new login starts with no stat held for a while: the skills window's list is the new character's, from its own
    // lists, not what the last session left)
    crate::skillwindow::TEMPORARY.lock().unwrap_or_else(|e| e.into_inner()).clear();
    connection.set_timeout(Duration::from_millis(12)).map_err(|e| e.to_string())?;
    // The first couple of seconds say where the character is.
    let until = Instant::now() + Duration::from_secs(3);
    while Instant::now() < until && !state.entities.contains_key(&state.own) {
        match connection.receive() {
            Ok(frame) => state.add(&frame),
            Err(session::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    // The world has loaded: now the server may move us.
    connection.send(&n3::ready(state.own)).map_err(|e| e.to_string())?;
    // (and nothing more: the original asks no stand-up at the login. One logged off by `/camp` comes in sitting, as its
    // full update says (`own_seat`), and stays so until the sit key asks the server's leave, `CharacterAction` 0x57. Until
    // 2026-12-05 this client sent 0x57 here, taken for the original's way on 2026-10-22, and the server stood every
    // character up as it came: the captures' logins send their first 0x57 11 and 27 s later, after the sit key.)
    let focus = state.entities.get(&state.own).map(|&([x, y, z], _)| [x, z, y]);
    let characters = Characters::new(db.clone()).ok();
    let (tx, rx) = std::sync::mpsc::channel();
    let (input_tx, input_rx) = std::sync::mpsc::channel::<crate::viewer::Input>();
    let (mail_tx, mail_rx) = std::sync::mpsc::channel::<crate::mailbox::MailCommand>();
    let (shop_tx, shop_rx) = std::sync::mpsc::channel::<crate::shop::ShopCommand>();
    let (npc_chat_tx, npc_chat_rx) = std::sync::mpsc::channel::<crate::npcchat::Command>();
    let (mission_log_tx, mission_log_rx) = std::sync::mpsc::channel::<crate::missionlog::Command>();
    let own = state.own;
    let start = state.entities.get(&own).map(|e| e.0).unwrap_or([0.0; 3]);
    if std::env::var_os("MAO_COMBAT_LOG").is_some() {
        eprintln!("start: the entity's place {start:?}, the playfield message's {:?}", state.arrival.map(|a| a.1));
    }
    let heading = state.rotations.get(&own).map(|q| 2.0 * q[1].atan2(q[3])).unwrap_or(0.0);
    let gear_textures = crate::Textures::new(db.clone());
    {
        // (the icons of the text markup's pictures)
        let icons = gear_textures.clone_handle();
        crate::gui::pictures::set_icons(move |id| icons.get(mao_formats::item::ICON_TYPE, id).map(|t| (t.width as usize, t.height as usize, t.rgba)));
    }
    chat_link::start(own);
    let start = play::Start {
        connection,
        session_key,
        state,
        game_dir: game.to_string(),
        db,
        textures: thread_textures,
        gear_textures,
        characters,
        land,
        interior,
        falls,
        statel_effects,
        lamps,
        names,
        destinations,
        position: start,
        heading,
        tx,
        from_window: play::FromWindow { input: input_rx, mail: mail_rx, shop: shop_rx, npc_chat: npc_chat_rx, mission_log: mission_log_rx },
    };
    let thread = std::thread::Builder::new().name("connection".into()).spawn(move || play::Play::new(start).run());
    let thread = thread.map_err(|e| format!("the game's connection thread could not be started: {e}"))?;
    crate::viewer::window(scene, textures, Some(crate::viewer::Live { overlays: rx, connection: Some(thread), input: input_tx, mail: mail_tx, shop: shop_tx, npc_chat: npc_chat_tx, mission_log: mission_log_tx, focus, distance: 6.0 }))
}

pub fn run(args: &[String]) -> Result<(), String> {
    match args {
        [game, word] if word == "chars" => {
            show(&login(game)?.1);
            Ok(())
        }
        // `net <game> action <name> <hex code> [seconds]`: enter, stand, send one action and show what the server does (an experiment for action codes).
        [game, word, who, code, rest @ ..] if word == "action" => {
            let code = u8::from_str_radix(code.trim_start_matches("0x"), 16).map_err(|_| "bad action code")?;
            let seconds: u64 = rest.first().and_then(|s| s.parse().ok()).unwrap_or(6);
            let (mut chat, list) = login(game)?;
            let character = list.iter().find(|c| c.name.eq_ignore_ascii_case(who) || c.id.to_string() == *who).ok_or("no such character")?;
            let ticket = session::login_character(&mut chat, character.id).map_err(|e| e.to_string())?;
            let mut world = session::enter_world(&ticket).map_err(|e| e.to_string())?;
            world.set_timeout(Duration::from_millis(50)).map_err(|e| e.to_string())?;
            let mut state = World { own: character.id, ..World::default() };
            let clock = Instant::now();
            let mut phase = 0;
            let mut sent_at = Instant::now();
            loop {
                let t = clock.elapsed().as_secs_f32();
                if phase == 0 && t > 3.0 {
                    world.send(&n3::ready(character.id)).map_err(|e| e.to_string())?;
                    world.send(&n3::action(character.id, n3::STAND)).map_err(|e| e.to_string())?;
                    eprintln!("[{t:5.1}] ready + stand sent");
                    phase = 1;
                } else if phase == 1 && t > 6.0 {
                    if code == 0 {
                        // Code 0: use the nearest announced object instead.
                        let me = state.entities.get(&character.id).map(|e| e.0).unwrap_or([0.0; 3]);
                        let nearest = state.objects.iter().min_by(|a, b| ((a.1[0] - me[0]).powi(2) + (a.1[2] - me[2]).powi(2)).total_cmp(&((b.1[0] - me[0]).powi(2) + (b.1[2] - me[2]).powi(2))));
                        eprintln!("[{t:5.1}] {} usable objects announced; me at {me:?}", state.objects.len());
                        if let Some((id, p)) = nearest {
                            eprintln!("[{t:5.1}] USE object {id:#x} at {p:?}");
                            world.send(&n3::use_object(character.id, 1, (0xc76a, *id))).map_err(|e| e.to_string())?;
                        }
                    } else {
                        world.send(&n3::action(character.id, code)).map_err(|e| e.to_string())?;
                    }
                    eprintln!("[{t:5.1}] ACTION {code:#x} sent");
                    sent_at = Instant::now();
                    phase = 2;
                } else if phase == 2 && sent_at.elapsed() > Duration::from_secs(seconds) {
                    world.send(&n3::action(character.id, n3::STAND)).map_err(|e| e.to_string())?;
                    eprintln!("[{t:5.1}] STAND (0x57) sent again");
                    sent_at = Instant::now();
                    phase = 3;
                } else if phase == 3 && sent_at.elapsed() > Duration::from_secs(4) {
                    break;
                }
                match world.receive() {
                    Ok(frame) => {
                        if let Some(reply) = frame::ping_reply(&frame, character.id, 70_000_000 + clock.elapsed().as_millis() as u32) {
                            let _ = world.send(&reply);
                        }
                        if phase >= 1 {
                            if let Some(m) = Message::parse(&frame) {
                                if ![0x54111123, 0x2b333d6e, 0x271b3a6b, 0x3b1d2268, 0x36510078, 0x4c7d403b, 0x3b11256f, 0x46002f16, 0x465a5d73, 0x260f3671, 0x195e496e, 0x1d3c0f1c].contains(&m.kind) {
                                    eprintln!("[{:5.1}] <- {:08x} identity ({:x},{:x}) {} bytes: {}", t, m.kind, m.identity.0, m.identity.1, m.data.len(), m.data.iter().take(40).map(|b| format!("{b:02x}")).collect::<String>());
                                }
                            }
                        }
                        state.add(&frame);
                    }
                    Err(session::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
                    Err(e) => {
                        eprintln!("[{t:5.1}] connection ended: {e}");
                        break;
                    }
                }
            }
            state.print();
            Ok(())
        }
        // `net <game dir> talk <name> [npc name part]`: log in, open a chat with the nearest NPC (named so, if given), print
        // the server's NPC chat messages, answer the first answer once, then close the chat; a plain use instead when the
        // open draws no answer.
        [game, word, who, rest @ ..] if word == "talk" => {
            let wanted = rest.first().map(|s| s.to_ascii_lowercase());
            let (mut chat, list) = login(game)?;
            let character = list.iter().find(|c| c.name.eq_ignore_ascii_case(who)).ok_or("no such character")?;
            let ticket = session::login_character(&mut chat, character.id).map_err(|e| e.to_string())?;
            let mut world = session::enter_world(&ticket).map_err(|e| e.to_string())?;
            world.set_timeout(Duration::from_millis(50)).map_err(|e| e.to_string())?;
            let own = character.id;
            let mut state = World { own, ..World::default() };
            let clock = Instant::now();
            let (mut phase, mut at, mut npc, mut answered) = (0, Instant::now(), None::<(u32, u32)>, false);
            loop {
                let t = clock.elapsed().as_secs_f32();
                if phase == 0 && t > 3.0 {
                    world.send(&n3::ready(own)).map_err(|e| e.to_string())?;
                    world.send(&n3::action(own, n3::STAND)).map_err(|e| e.to_string())?;
                    phase = 1;
                } else if phase == 1 && t > 6.0 {
                    let me = state.entities.get(&own).map(|e| e.0).unwrap_or([0.0; 3]);
                    let d = |p: [f32; 3]| (p[0] - me[0]).powi(2) + (p[2] - me[2]).powi(2);
                    let found = state
                        .infos
                        .iter()
                        .filter(|(id, i)| **id != own && !i.is_player() && wanted.as_ref().is_none_or(|w| i.name.to_ascii_lowercase().contains(w)))
                        .filter_map(|(id, i)| Some((*id, i.name.clone(), d(state.entities.get(id)?.0))))
                        .min_by(|a, b| a.2.total_cmp(&b.2));
                    let Some((id, name, d2)) = found else { return Err("no NPC near".into()) };
                    eprintln!("[{t:5.1}] OPEN chat with {name} ({id:#x}), {:.1} m away", d2.sqrt());
                    npc = Some((n3::CHARACTER, id));
                    world.send(&n3::npc_chat_open(own, (n3::CHARACTER, id))).map_err(|e| e.to_string())?;
                    at = Instant::now();
                    phase = 2;
                } else if phase == 2 && at.elapsed() > Duration::from_secs(4) {
                    eprintln!("[{t:5.1}] no answer to the open: USE instead");
                    world.send(&n3::use_object(own, 1, npc.unwrap())).map_err(|e| e.to_string())?;
                    at = Instant::now();
                    phase = 3;
                } else if (phase == 3 || phase == 4) && at.elapsed() > Duration::from_secs(6) {
                    world.send(&n3::npc_chat_close(own, npc.unwrap())).map_err(|e| e.to_string())?;
                    eprintln!("[{t:5.1}] CLOSE sent");
                    at = Instant::now();
                    phase = 5;
                } else if phase == 5 && at.elapsed() > Duration::from_secs(2) {
                    break;
                }
                match world.receive() {
                    Ok(frame) => {
                        if let Some(reply) = frame::ping_reply(&frame, own, 70_000_000 + clock.elapsed().as_millis() as u32) {
                            let _ = world.send(&reply);
                        }
                        if let Some(m) = Message::parse(&frame) {
                            if let Some(e) = crate::npcchat::event(m.kind, &m.data) {
                                eprintln!("[{t:5.1}] <- {:08x} from ({:x},{:x}): {e:?} raw {}", m.kind, m.identity.0, m.identity.1, m.data.iter().take(48).map(|b| format!("{b:02x}")).collect::<String>());
                                if phase == 2 {
                                    phase = 4;
                                    at = Instant::now();
                                }
                                if let crate::npcchat::Event::Answers(n, list) = &e
                                    && !answered
                                    && !list.is_empty()
                                {
                                    answered = true;
                                    eprintln!("[{t:5.1}] ANSWER 0 ({:?})", list[0]);
                                    world.send(&n3::npc_chat_answer(own, *n, 0)).map_err(|e| e.to_string())?;
                                    at = Instant::now();
                                }
                            } else if phase >= 2 && [0x52526858, 0x0a0c5a, 0x5e477770].contains(&m.kind) {
                                eprintln!("[{t:5.1}] <- {:08x} from ({:x},{:x}) {}", m.kind, m.identity.0, m.identity.1, m.data.iter().take(40).map(|b| format!("{b:02x}")).collect::<String>());
                            }
                        }
                        state.add(&frame);
                    }
                    Err(session::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
                    Err(e) => {
                        eprintln!("[{t:5.1}] connection ended: {e}");
                        break;
                    }
                }
            }
            Ok(())
        }
        // `net <game dir> relogin <name> [chat]`: log in, enter the world, leave and log in again (what a zoning needs), to see what the server refuses.
        [game, word, who, rest @ ..] if word == "relogin" => {
            let (mut first, list) = login(game)?;
            let character = list.iter().find(|c| c.name.eq_ignore_ascii_case(who)).ok_or("no such character")?;
            let ticket = session::login_character(&mut first, character.id).map_err(|e| e.to_string())?;
            let world = session::enter_world(&ticket).map_err(|e| e.to_string())?;
            let (user, password) = credentials()?;
            let mut chat = None;
            if rest.iter().any(|a| a == "chat") {
                let mut c = mao_net::chat::Chat::connect(mao_net::chat::SERVER).map_err(|e| e.to_string())?;
                c.login(character.id, &user, &password).map_err(|e| e.to_string())?;
                eprintln!("chat session open");
                chat = Some(c);
            }
            std::thread::sleep(Duration::from_secs(4));
            if !rest.iter().any(|a| a == "keep-login") {
                first.close();
                drop(first);
            }
            if !rest.iter().any(|a| a == "keep-game") {
                world.close();
                drop(world);
            }
            for n in 0..4 {
                std::thread::sleep(Duration::from_secs(2));
                match login(game) {
                    Ok(_) => {
                        eprintln!("login {n}: accepted");
                        break;
                    }
                    Err(e) => eprintln!("login {n}: {e}"),
                }
            }
            drop(chat);
            Ok(())
        }
        [game, word, who, rest @ ..] if word == "enter" => {
            let seconds: u64 = rest.first().and_then(|s| s.parse().ok()).unwrap_or(10);
            let (mut chat, list) = login(game)?;
            let character = list
                .iter()
                .find(|c| c.name.eq_ignore_ascii_case(who) || c.id.to_string() == *who)
                .ok_or_else(|| format!("no character {who:?} on the account (try `chars`)"))?;
            eprintln!("logging in {} ({})", character.name, character.id);
            let ticket = session::login_character(&mut chat, character.id).map_err(|e| {
                // (started from the character list: a refusal goes back to it, which shows its error page as the
                // original's `SlotLoginReply` does for 0x10 and 0x21)
                if let (Some(file), session::Error::Refused { kind, code, .. }) = (std::env::var_os("MAO_TICKET_UP"), &e) {
                    let _ = std::fs::write(file, crate::launcher::TicketNote::Refused(*kind, code.unwrap_or(0)).to_text());
                }
                e.to_string()
            })?;
            eprintln!("game server {}", ticket.host());
            // (started from the character list: its progress window gives way to the loading screen now, as the
            // original's `Show(4)` does once the ticket has come; `MAO_TICKET_UP=<file>` is told the clock then, and the
            // game's own loading screen goes on from the same moment)
            if let Some(file) = std::env::var_os("MAO_TICKET_UP") {
                let now = crate::loading::clock_millis();
                crate::loading::set_since(now);
                let _ = std::fs::write(file, crate::launcher::TicketNote::At(now).to_text());
            }
            let mut world = session::enter_world(&ticket).map_err(|e| e.to_string())?;
            // The login connection must go: while it is open the server refuses the login a zoning needs.
            chat.close();
            drop(chat);
            let mut state = World { own: character.id, ..World::default() };
            if rest.iter().any(|a| a == "--live") {
                return live(game, character.proxy[1], world, state, ticket.key);
            }
            let until = Instant::now() + Duration::from_secs(seconds);
            while Instant::now() < until {
                match world.receive() {
                    Ok(frame) => state.add(&frame),
                    Err(session::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => break,
                    Err(e) => return Err(e.to_string()),
                }
            }
            state.own = character.id;
            crate::layout::set_character(character.id);
            state.print();
            if let Some(i) = rest.iter().position(|a| a == "--show") {
                let image = rest.get(i + 1).filter(|a| a.as_str() == "--image").and(rest.get(i + 2)).map(String::as_str);
                return show_world(game, character.proxy[1], &state, image);
            }
            Ok(())
        }
        // `net <game> suggest <breed choice 1-7> <profession choice 1-14>`: the login server's suggested name.
        [game, word, breed, prof] if word == "suggest" => {
            let (b, s) = crate::charcreate::breed_and_sex(breed.parse().map_err(|_| "bad breed")?).ok_or("the breed choice is 1 to 7")?;
            let (mut connection, _) = login(game)?;
            let reply = session::ask_creation(&mut connection, &mao_net::create::suggest_name(b, s, crate::charcreate::profession(prof.parse().map_err(|_| "bad profession")?))).map_err(|e| e.to_string())?;
            connection.close();
            println!("{reply:?}");
            Ok(())
        }
        // `net <game> create <name> <breed 1-7> <profession 1-14> <head n> <height 0-2> <build 0-2>`: makes a character (the
        // original's `CreateCharacter`), the head the n-th the breed may have.
        [game, word, name, breed, prof, head, height, width] if word == "create" => {
            let (b, s) = crate::charcreate::breed_and_sex(breed.parse().map_err(|_| "bad breed")?).ok_or("the breed choice is 1 to 7")?;
            let name = crate::charcreate::checked_name(name).map_err(crate::charcreate::text)?;
            let db = Arc::new(ResourceDatabase::open_game(Path::new(game)).map_err(|e| e.to_string())?);
            let index = mao_formats::instances::Instances::parse(&db.get(mao_formats::resource::Id { kind: 0xf424a, instance: 1 }).map_err(|e| e.to_string())?.ok_or("no instance index")?).map_err(|_| "the instance index is cut short")?;
            // (every head the game has for the breed: the server says whether the account may have it)
            let heads = crate::charcreate::heads(b, s, true, &|n| index.find(0xf6951, n));
            let n: usize = head.parse().map_err(|_| "bad head")?;
            let (mesh, race, file) = heads.get(n).cloned().ok_or_else(|| format!("{} heads for that breed", heads.len()))?;
            let c = mao_net::create::NewCharacter { name, breed: b, sex: s, profession: crate::charcreate::profession(prof.parse().map_err(|_| "bad profession")?), head: mesh as i32, height: crate::charcreate::height(height.parse().map_err(|_| "bad height")?), width: width.parse().map_err(|_| "bad build")? };
            println!("making {c:?} (head {file}, race {race})");
            let (mut connection, _) = login(game)?;
            let reply = session::ask_creation(&mut connection, &mao_net::create::create_character(&c)).map_err(|e| e.to_string())?;
            connection.close();
            match reply {
                mao_net::create::Reply::Refused(code) => println!("refused: {code} {}", crate::charcreate::refusal(code).map(crate::charcreate::text).unwrap_or_default()),
                other => println!("{other:?}"),
            }
            Ok(())
        }
        [game, word, who, rest @ ..] if word == "attack" => fight(game, who, rest.first().and_then(|s| s.parse().ok()).unwrap_or(40), rest.get(1..).unwrap_or(&[]).chunks_exact(2).filter_map(|c| Some((c[0].parse().ok()?, c[1].parse().ok()?))).collect()),
        [game, word, who, target] if word == "hop" => {
            // Log the character in at a redirect's address and say where the world puts it.
            let (_, list) = login(game)?;
            let character = list.iter().find(|c| c.name.eq_ignore_ascii_case(who) || c.id.to_string() == *who).ok_or("no such character")?;
            let mut connection = hop(game, target, character.id, &|t| eprintln!("{t}"))?;
            connection.set_timeout(Duration::from_millis(50)).map_err(|e| e.to_string())?;
            let mut state = World { own: character.id, ..World::default() };
            let until = Instant::now() + Duration::from_secs(6);
            while Instant::now() < until {
                match connection.receive() {
                    Ok(f) => state.add(&f),
                    Err(session::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
                    Err(e) => return Err(e.to_string()),
                }
            }
            match state.arrival {
                Some((pf, at)) => eprintln!("IN the new area: playfield {pf}, arrival ({:.1}, {:.1}, {:.1}), {} entities", at[0], at[1], at[2], state.entities.len()),
                None => eprintln!("the server sent no playfield"),
            }
            Ok(())
        }
        [game, word, who, x, z, rest @ ..] if word == "walk" => walk(game, who, x.parse().map_err(|_| "bad x")?, z.parse().map_err(|_| "bad z")?, rest.first().and_then(|s| s.parse().ok()).unwrap_or(90)),
        [word, log] if word == "parse-capture" => parse_capture(log),
        [word, log] if word == "msg-stats" => msg_stats(log),
        [word, log] if word == "msg-check" => msg_check(log, None, 0),
        [word, log, kind, rest @ ..] if word == "msg-parse" => msg_check(log, u32::from_str_radix(kind, 16).ok(), rest.first().and_then(|n| n.parse().ok()).unwrap_or(2)),
        // `net <game dir> caught <playfield> <x> <y> <z>`: where a body standing there gets to in a second's run each of eight
        // ways (to see a place a character is caught in).
        [game, word, pf, x, y, z] if word == "caught" => {
            let db = Arc::new(ResourceDatabase::open_game(Path::new(game)).map_err(|e| e.to_string())?);
            let area = load_area(game, &db, pf.parse().map_err(|_| "bad playfield")?)?;
            let from: [f32; 3] = [x.parse().map_err(|_| "bad x")?, y.parse().map_err(|_| "bad y")?, z.parse().map_err(|_| "bad z")?];
            let ground = crate::vehicle::Ground { zones: area.zones.clone().unwrap_or_default(), terrain: area.terrain.clone().map(|t| { let s = t.height_scale; (t, s) }), offset: 0.0 };
            println!("closest from there: {:?}", ground.closest(from));
            // MAO_HUNT=<half-width>,<speed>: bodies run from a grid of places round the point, every way, at several frame
            // times; any run that takes one further than its speed allows is printed (a hunt for a step that overshoots).
            if let Some([half, speed]) = std::env::var("MAO_HUNT").ok().and_then(|v| <[f32; 2]>::try_from(v.split(',').filter_map(|p| p.parse().ok()).collect::<Vec<f32>>()).ok()) {
                let mut found = 0;
                let mut runs = 0u64;
                let mut gx = -half;
                while gx <= half {
                    let mut gz = -half;
                    while gz <= half {
                        for k in 0..16 {
                            let a = k as f32 * std::f32::consts::FRAC_PI_8 + 0.07;
                            for dt in [1.0 / 240.0, 1.0 / 144.0, 1.0 / 60.0, 1.0 / 30.0, 0.1, 0.25, 0.4, 0.9] {
                                let start = [from[0] + gx, from[1] + 3.0, from[2] + gz];
                                let (mut body, mut pos, mut events) = (crate::vehicle::Body::default(), start, Vec::new());
                                // (let it land first)
                                for _ in 0..40 {
                                    body.run(&ground, &mut pos, [0.0, 0.0], 0.05, &mut events);
                                }
                                let mut t = 0.0;
                                while t < 3.0 {
                                    let before = pos;
                                    body.run(&ground, &mut pos, [a.cos() * speed, a.sin() * speed], dt, &mut events);
                                    runs += 1;
                                    let went = ((pos[0] - before[0]).powi(2) + (pos[2] - before[2]).powi(2)).sqrt();
                                    if went > speed * dt * 1.5 + 0.5 || !pos.iter().all(|v| v.is_finite()) {
                                        found += 1;
                                        if found <= 40 {
                                            println!("overshoot: from {before:?} to {pos:?} ({went:.1} m in {dt:.4} s at {speed}), heading ({:.2}, {:.2}), falling {}", a.cos(), a.sin(), body.falling);
                                        }
                                        break;
                                    }
                                    t += dt;
                                }
                            }
                        }
                        gz += 1.0;
                    }
                    gx += 1.0;
                }
                println!("{found} overshoots in {runs} runs");
                return Ok(());
            }
            for k in 0..8 {
                let a = k as f32 * std::f32::consts::FRAC_PI_4;
                let (mut body, mut pos, mut events) = (crate::vehicle::Body::default(), from, Vec::new());
                for _ in 0..30 {
                    body.run(&ground, &mut pos, [a.cos() * 5.0, a.sin() * 5.0], 1.0 / 30.0, &mut events);
                }
                println!("towards ({:+.1}, {:+.1}): to ({:.2}, {:.2}, {:.2}), {:.2} m", a.cos(), a.sin(), pos[0], pos[1], pos[2], ((pos[0] - from[0]).powi(2) + (pos[2] - from[2]).powi(2)).sqrt());
            }
            Ok(())
        }
        // `net <game dir> ground <playfield> <x> <z> [y]`: the vehicle's ground there (the tile-map's, the closest point from
        // y, 100 by default, and a ray straight down), against the old bilinear height.
        [game, word, pf, x, z, rest @ ..] if word == "ground" => {
            let db = Arc::new(ResourceDatabase::open_game(Path::new(game)).map_err(|e| e.to_string())?);
            let area = load_area(game, &db, pf.parse().map_err(|_| "bad playfield")?)?;
            let (x, z): (f32, f32) = (x.parse().map_err(|_| "bad x")?, z.parse().map_err(|_| "bad z")?);
            let y: f32 = rest.first().and_then(|v| v.parse().ok()).unwrap_or(100.0);
            let ground = crate::vehicle::Ground { zones: area.zones.clone().unwrap_or_default(), terrain: area.terrain.clone().map(|t| { let s = t.height_scale; (t, s) }), offset: 0.0 };
            eprintln!("zone triangles: {}", ground.zones.len());
            eprintln!("tile-map ground: {:?}", ground.terrain_at(x, z));
            eprintln!("bilinear ground: {:?}", area.terrain.as_ref().map(|t| t.height_at(x, z, t.height_scale)));
            eprintln!("closest from {y}: {:?}", ground.closest([x, y, z]));
            eprintln!("ray down from {y}: {:?}", ground.line([x, y, z], [x, 0.0, z]));
            // MAO_POINTS=<file of "x y z" lines> (a capture's reported places): each one with the ground under it, a line down
            // from 3 above, and the height map's own
            if let Ok(path) = std::env::var("MAO_POINTS") {
                for line in std::fs::read_to_string(&path).map_err(|e| e.to_string())?.lines() {
                    let v: Vec<f32> = line.split_whitespace().filter_map(|n| n.parse().ok()).collect();
                    let [px, py, pz, ..] = v[..] else { continue };
                    let line_hit = ground.line([px, py + 3.0, pz], [px, py - 30.0, pz]).map_or(f32::NAN, |(h, _)| h[1]);
                    let map = area.terrain.as_ref().map_or(f32::NAN, |t| t.height_at(px, pz, t.height_scale));
                    println!("{px:.2} {py:.2} {pz:.2} {line_hit:.2} {map:.2}");
                }
            }
            // MAO_GRID=<x1>,<z1>,<step>: the heights from (x, z) to (x1, z1), a row per z, from y down
            if let Some([x1, z1, step]) = std::env::var("MAO_GRID").ok().and_then(|v| <[f32; 3]>::try_from(v.split(',').filter_map(|p| p.parse().ok()).collect::<Vec<f32>>()).ok()) {
                let mut zz = z;
                while zz <= z1 {
                    let mut row = format!("z {zz:6.1}:");
                    let mut xx = x;
                    while xx <= x1 {
                        row += &match ground.line([xx, y, zz], [xx, 0.0, zz]) {
                            Some((h, _)) => format!(" {:5.1}", h[1]),
                            None => "     -".into(),
                        };
                        xx += step;
                    }
                    println!("{row}");
                    zz += step;
                }
            }
            Ok(())
        }
        // `net <game dir> simwalk <playfield> <x> <z> <heading> <seconds>`: the vehicle run offline at 5 a second from the
        // ground at (x, z) along the heading (radians, 0 north): where it is each half second, and what happened.
        [game, word, pf, x, z, heading, seconds] if word == "simwalk" => {
            let db = Arc::new(ResourceDatabase::open_game(Path::new(game)).map_err(|e| e.to_string())?);
            let area = load_area(game, &db, pf.parse().map_err(|_| "bad playfield")?)?;
            let ground = crate::vehicle::Ground { zones: area.zones.clone().unwrap_or_default(), terrain: area.terrain.clone().map(|t| { let s = t.height_scale; (t, s) }), offset: 0.0 };
            let (x, z, heading, seconds): (f32, f32, f32, f32) = (x.parse().map_err(|_| "bad x")?, z.parse().map_err(|_| "bad z")?, heading.parse().map_err(|_| "bad heading")?, seconds.parse().map_err(|_| "bad seconds")?);
            // (`MAO_SIM_Y`: the height to look down from, the highest face under it the start; 1000 by default)
            let (start, _, _) = ground.closest([x, std::env::var("MAO_SIM_Y").ok().and_then(|v| v.parse().ok()).unwrap_or(1000.0), z]);
            let mut pos = [x, start[1] + 0.01, z];
            let mut body = crate::vehicle::Body::default();
            let velocity = [heading.sin() * 5.0, heading.cos() * 5.0];
            let started = Instant::now();
            for frame in 0..(seconds * 60.0) as usize {
                let mut events = Vec::new();
                body.run(&ground, &mut pos, velocity, 1.0 / 60.0, &mut events);
                if frame % 30 == 0 || !events.is_empty() {
                    eprintln!("{:5.2} s ({:.2}, {:.2}, {:.2}){}{}", frame as f32 / 60.0, pos[0], pos[1], pos[2], if body.falling { " falling" } else { "" }, if events.is_empty() { String::new() } else { format!(" {events:?}") });
                }
            }
            eprintln!("{} frames in {:?}", (seconds * 60.0) as usize, started.elapsed());
            Ok(())
        }
        // `net <game dir> crowdtime <capture dump>[;<dump>...] <count>...`: what a crowd costs, offline (`crowdtime.rs`).
        [game, word, dumps, counts @ ..] if word == "crowdtime" && !counts.is_empty() => {
            let counts = counts.iter().map(|c| c.parse::<usize>().map_err(|_| format!("{c}: not a count"))).collect::<Result<Vec<_>, _>>()?;
            crowdtime::run(game, dumps, &counts)
        }
        // `net <game dir> zonetime <playfield>...`: zone changes timed stage by stage, offline (`zonetime.rs`).
        [game, word, playfields @ ..] if word == "zonetime" && !playfields.is_empty() => {
            let list: Vec<u32> = playfields.iter().map(|p| p.parse().map_err(|_| format!("bad playfield {p}"))).collect::<Result<_, _>>()?;
            crate::zonetime::run(game, &list).map(|_| ())
        }
        // `net <game dir> area <playfield>`: load a playfield as the live client does on zoning, and time it.
        [game, word, pf] if word == "area" => {
            let db = Arc::new(ResourceDatabase::open_game(Path::new(game)).map_err(|e| e.to_string())?);
            let start = Instant::now();
            let textures = crate::Textures::new(db.clone());
            let area = load_area_with(game, &db, pf.parse().map_err(|_| "bad playfield")?, Some(&textures))?;
            eprintln!("loaded in {:.1}s: {} parts, {} booths", start.elapsed().as_secs_f32(), area.scene.parts.len(), area.booths.len());
            // MAO_COLLISION_PNG=out.png: the collision from above, two pixels a metre: red where a character standing on the
            // ground would be blocked, blue where the liquid is deep enough to swim (light blue: wading), the ground's height
            // in grey.
            if let Ok(out) = std::env::var("MAO_COLLISION_PNG")
                && let Some((lo, hi)) = area.collision.bounds()
            {
                let (w, h) = (((hi[0] - lo[0]) * 2.0) as u32 + 1, ((hi[1] - lo[1]) * 2.0) as u32 + 1);
                let mut image = image::RgbImage::new(w, h);
                for py in 0..h {
                    for px in 0..w {
                        let (x, z) = (lo[0] + px as f32 * 0.5, lo[1] + py as f32 * 0.5);
                        let ground = area.terrain.as_deref().map_or(lo[2], |t| t.height_at(x, z, t.height_scale));
                        let shade = (ground.rem_euclid(50.0) * 3.0) as u8 + 40;
                        // (blue where the liquid is deep enough to swim in, light blue where it is waded)
                        let water = crate::liquid::current().and_then(|l| l.at([x, ground, z])).map(|l| l.height - ground);
                        let colour = if area.collision.blocked(x, z, ground, 0.25, 1.8, 0.5) {
                            [230, 30, 30]
                        } else if water.is_some_and(|d| d > SWIM_DEPTH) {
                            [30, 60, 200]
                        } else if water.is_some() {
                            [120, 170, 230]
                        } else {
                            [shade; 3]
                        };
                        image.put_pixel(px, h - 1 - py, image::Rgb(colour));
                    }
                }
                image.save(&out).map_err(|e| e.to_string())?;
                eprintln!("collision picture {out}: {w} by {h}, x {:.0}..{:.0}, z {:.0}..{:.0} (north up)", lo[0], hi[0], lo[1], hi[1]);
            }
            for b in &area.booths {
                eprintln!("booth at ({:.1}, {:.1}, {:.1})", b[0], b[1], b[2]);
            }
            let t = Instant::now();
            let props = crate::static_props(&db, pf.parse().unwrap_or(0));
            eprintln!("static props: {} in {:?}", props.len(), t.elapsed());
            for (_, (mesh, at, _), door) in &props {
                if let Some(n) = door {
                    eprintln!("door {n} (mesh {mesh:#x}) at ({:.1}, {:.1}, {:.1})", at[0], at[1], at[2]);
                }
            }
            let t = Instant::now();
            let _ = Characters::new(db.clone());
            eprintln!("Characters::new in {:?}", t.elapsed());
            Ok(())
        }
        // `net <game dir> chat [seconds]`: log in on the chat server as the first character and print what arrives.
        [game, word, rest @ ..] if word == "chat" => {
            let (conn, list) = login(game)?;
            let character = list.first().ok_or("no characters")?;
            conn.close();
            drop(conn);
            let (user, password) = credentials()?;
            let mut chat = mao_net::chat::Chat::connect(std::env::var("MAO_CHAT_SERVER").unwrap_or_else(|_| mao_net::chat::SERVER.to_string()).as_str()).map_err(|e| e.to_string())?;
            chat.login(character.id, &user, &password).map_err(|e| e.to_string())?;
            eprintln!("chat login ok for {}", character.name);
            chat.set_timeout(Duration::from_secs(2)).map_err(|e| e.to_string())?;
            let end = Instant::now() + Duration::from_secs(rest.first().and_then(|n| n.parse().ok()).unwrap_or(10));
            while Instant::now() < end {
                match chat.receive() {
                    Ok(p) => println!("{p:?}"),
                    Err(mao_net::chat::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
                    Err(e) => return Err(e.to_string()),
                }
            }
            Ok(())
        }
        // `net <game dir> chat-tell <from> <to> <text>`: log in on the chat server as <from>, look <to> up and send it a tell, and print what comes
        // back for a few seconds (a tell to oneself proves the packet layouts both ways).
        [game, word, from, to, text] if word == "chat-tell" => {
            let (conn, list) = login(game)?;
            let character = list.iter().find(|c| c.name.eq_ignore_ascii_case(from)).ok_or_else(|| format!("no character {from:?} on the account"))?;
            conn.close();
            drop(conn);
            let (user, password) = credentials()?;
            let mut chat = mao_net::chat::Chat::connect(std::env::var("MAO_CHAT_SERVER").unwrap_or_else(|_| mao_net::chat::SERVER.to_string()).as_str()).map_err(|e| e.to_string())?;
            chat.login(character.id, &user, &password).map_err(|e| e.to_string())?;
            chat.set_timeout(Duration::from_millis(500)).map_err(|e| e.to_string())?;
            chat.send(&mao_net::chat::lookup_packet(to)).map_err(|e| e.to_string())?;
            let end = Instant::now() + Duration::from_secs(8);
            let mut sent = false;
            while Instant::now() < end {
                match chat.receive() {
                    Ok(p) => {
                        println!("{p:?}");
                        if let mao_net::chat::Packet::Name { id, name } = &p {
                            if !sent && name.eq_ignore_ascii_case(to) {
                                chat.send(&mao_net::chat::tell_packet(*id, text)).map_err(|e| e.to_string())?;
                                println!("tell sent to {name} ({id})");
                                sent = true;
                            }
                        }
                    }
                    Err(mao_net::chat::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
                    Err(e) => return Err(e.to_string()),
                }
            }
            Ok(())
        }
        // `net <game dir> gear-preview <capture.log> <connection> <playfield> <out.png>`: the characters one connection of a capture
        // shows (with the clothes and meshes of their appearance updates) on a playfield's map.
        [game, word, log, wanted, pf, out] if word == "gear-preview" => {
            let pf: u32 = pf.parse().map_err(|_| "bad playfield")?;
            let text = std::fs::read_to_string(log).map_err(|e| e.to_string())?;
            let mut reader = Reader::default();
            let mut world = World::default();
            for line in text.lines() {
                let f: Vec<&str> = line.split_whitespace().collect();
                let (Some(tag), Some(connection)) = (f.get(1), f.last()) else { continue };
                if connection != wanted {
                    continue;
                }
                if *tag == "OPEN" {
                    reader = Reader::default();
                }
                if *tag != "S>C" || f.len() < 5 {
                    continue;
                }
                let bytes: Vec<u8> = (0..f[3].len() / 2).filter_map(|i| u8::from_str_radix(&f[3][2 * i..2 * i + 2], 16).ok()).collect();
                if reader.push(&bytes).is_err() {
                    continue;
                }
                while let Ok(Some(m)) = reader.next() {
                    if m.kind == frame::N3 {
                        world.add(&m);
                    }
                }
            }
            eprintln!("{} entities, {} with equipment", world.entities.len(), world.equipment.len());
            show_world(game, pf, &world, Some(out))
        }
        // `net <game dir> towers-preview <capture dump.txt> <playfield> <out.png>`: the playfield with the stand-ins of
        // the tower sites a capture's `PlayfieldAllTowers` lists for it, one's own character 60 m from the first
        // (`MAO_OWN_AT=x,y,z` for another place; `MAO_CAMERA` for the view).
        [game, word, dump, pf, out] if word == "towers-preview" => {
            let pf: u32 = pf.parse().map_err(|_| "bad playfield")?;
            let text = std::fs::read_to_string(dump).map_err(|e| e.to_string())?;
            let identity = format!("identity (9c50,{pf:x}) ");
            let hex = |h: &str| (0..h.len() / 2).filter_map(|i| u8::from_str_radix(h.get(2 * i..2 * i + 2)?, 16).ok()).collect::<Vec<u8>>();
            let towers = text.lines().filter(|l| l.contains(" kind 55220726 ") && l.contains(&identity)).find_map(|l| mao_net::landcontrol::all_towers(&hex(l.split("bytes: ").nth(1)?))).ok_or("no tower list for that playfield in the dump")?;
            let first = towers.first().ok_or("the list is empty")?.position;
            let at: Vec<f32> = std::env::var("MAO_OWN_AT").unwrap_or_default().split(',').filter_map(|n| n.trim().parse().ok()).collect();
            let own_at = if let [x, y, z] = at[..] { [x, y, z] } else { [first[0] + 60.0, first[1], first[2]] };
            let mut world = World { own: 1, playfield: pf, tower_playfield: pf, ..World::default() };
            world.entities.insert(1, (own_at, 0));
            eprintln!("{} sites, {} stand-ins from ({:.0}, {:.0}, {:.0}); the first site at ({:.0}, {:.0}, {:.0})", towers.len(), { world.towers.insert(pf, towers); world.tower_stand_ins().len() }, own_at[0], own_at[1], own_at[2], first[0], first[1], first[2]);
            show_world(game, pf, &world, Some(out))
        }
        [game, word, log] if word == "inventory" => inventory_from_capture(game, log),
        [word, log, kind, rest @ ..] if word == "msg-dump" => msg_dump(log, kind, rest.first().and_then(|n| n.parse().ok()).unwrap_or(3)),
        // `net <game dir> props-preview <capture.log> <playfield> <out.png>`: the machines a capture announces for that playfield, drawn on its map.
        [game, word, log, pf, out] if word == "props-preview" => {
            let pf: u32 = pf.parse().map_err(|_| "bad playfield")?;
            let text = std::fs::read_to_string(log).map_err(|e| e.to_string())?;
            let _ = ITEM_DB.set(Arc::new(ResourceDatabase::open_game(std::path::Path::new(game)).map_err(|e| e.to_string())?));
            let mut readers: BTreeMap<String, Reader> = BTreeMap::new();
            let mut world = World::default();
            for line in text.lines() {
                let f: Vec<&str> = line.split_whitespace().collect();
                let (Some(tag), Some(connection)) = (f.get(1), f.last()) else { continue };
                if *tag == "OPEN" {
                    readers.remove(*connection);
                }
                if *tag != "S>C" || f.len() < 5 {
                    continue;
                }
                let bytes: Vec<u8> = (0..f[3].len() / 2).filter_map(|i| u8::from_str_radix(&f[3][2 * i..2 * i + 2], 16).ok()).collect();
                let reader = readers.entry(connection.to_string()).or_default();
                if reader.push(&bytes).is_err() {
                    continue;
                }
                while let Ok(Some(m)) = reader.next() {
                    // (the machines, and the items the server announces with a place: the Shadowlands' portal statues)
                    let Some(msg) = Message::parse(&m).filter(|x| m.kind == frame::N3 && (x.kind == 0x7f544905 || (x.kind == 0x3b11256f && x.identity.0 == 0xc73d))) else { continue };
                    let here = mao_net::schema::Schema::global().parse_n3(msg.kind, &msg.data).ok().and_then(|p| p.value.get("PlayfieldId").and_then(mao_net::schema::Value::as_int));
                    if here == Some(std::env::var("MAO_INSTANCE").ok().and_then(|v| v.parse().ok()).unwrap_or(pf as i64)) {
                        world.add(&m);
                    }
                }
            }
            show_world(game, pf, &world, Some(out))
        }
        [game, word, log, rest @ ..] if word == "capture-map" => {
            let world = parse_capture_world(log)?;
            show_world(game, 540, &world, rest.first().map(String::as_str))
        }
        _ => Err("usage: mao-client net <game dir> chars | net <game dir> enter <name or id> [seconds] | net parse-capture <capture.log> | net msg-stats <capture.log> | net <game dir> capture-map <capture.log> [out.png]".into()),
    }
}

/// `net <game> attack <name> [seconds]`: log in, find the nearest creature,
/// walk up to it, attack it as the original does (select, target, attack)
/// and print the combat the server reports.
fn fight(game: &str, who: &str, seconds: u64, waypoints: Vec<(f32, f32)>) -> Result<(), String> {
    use mao_net::n3::movement;
    let (mut chat, list) = login(game)?;
    let character = list.iter().find(|c| c.name.eq_ignore_ascii_case(who) || c.id.to_string() == who).ok_or_else(|| format!("no character {who:?} on the account"))?;
    let own = character.id;
    let ticket = session::login_character(&mut chat, own).map_err(|e| e.to_string())?;
    let mut connection = session::enter_world(&ticket).map_err(|e| e.to_string())?;
    connection.set_timeout(Duration::from_millis(50)).map_err(|e| e.to_string())?;
    let mut state = World { own, ..World::default() };
    let clock = Instant::now();
    let pump = |connection: &mut Connection, state: &mut World, millis: u64, print: bool| -> Result<(), String> {
        let until = Instant::now() + Duration::from_millis(millis);
        while Instant::now() < until {
            match connection.receive() {
                Ok(frame) => {
                    if let Some(reply) = frame::ping_reply(&frame, own, 70_000_000 + clock.elapsed().as_millis() as u32) {
                        connection.send(&reply).map_err(|e| e.to_string())?;
                    }
                    if print {
                        if let Some(m) = Message::parse(&frame) {
                            if !matches!(m.kind, 0x54111123 | 0x2b333d6e | 0x271b3a6b | 0x3b1d2268 | 0x36510078 | 0x4c7d403b | 0x3b11256f | 0x465a5d73 | 0x260f3671 | 0x195e496e | 0x7f544905) {
                                let head: String = m.data.iter().take(40).map(|b| format!("{b:02x}")).collect();
                                eprintln!("[{:6.1}] {:08x} from {:x}:{:x} {head}", clock.elapsed().as_secs_f32(), m.kind, m.identity.0, m.identity.1);
                            }
                        }
                    }
                    state.add(&frame);
                }
                Err(session::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
                Err(e) => return Err(e.to_string()),
            }
        }
        Ok(())
    };
    let until = Instant::now() + Duration::from_secs(4);
    while Instant::now() < until && !state.entities.contains_key(&own) {
        pump(&mut connection, &mut state, 100, false)?;
    }
    connection.send(&n3::ready(own)).map_err(|e| e.to_string())?;
    connection.send(&n3::action(own, n3::STAND)).map_err(|e| e.to_string())?;
    pump(&mut connection, &mut state, 1500, false)?;
    let mut position = state.entities.get(&own).map(|e| e.0).ok_or("the character's position never arrived")?;
    let friendly = |name: &str| ["Vanguard", "Watcher", "Commander", "Guard", "Merchant", "Trader", "Recruiter", "Helper"].iter().any(|w| name.contains(w));
    let dist = |a: [f32; 3], b: [f32; 3]| ((a[0] - b[0]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
    let hostile_near = |state: &World, position: [f32; 3]| state.infos.iter().any(|(id, i)| *id != own && !i.is_player() && !friendly(&i.name) && state.entities.get(id).is_some_and(|e| dist(position, e.0) < 60.0));
    for (gx, gz) in waypoints {
        if hostile_near(&state, position) {
            break;
        }
        // Walk to the next waypoint first (straight, at the starting height).
        eprintln!("walking to ({gx}, {gz})");
        let heading = (gx - position[0]).atan2(gz - position[2]);
        let mut since = clock;
        let mut last_tick = Instant::now();
        let mut last_send = Instant::now();
        let ms = |since: &mut Instant| {
            let m = since.elapsed().as_millis().min(u32::MAX as u128) as u32;
            *since = Instant::now();
            m
        };
        connection.send(&n3::position_update(own, movement::FORWARD_START, heading, position, ms(&mut since))).map_err(|e| e.to_string())?;
        loop {
            pump(&mut connection, &mut state, 50, false)?;
            let (dx, dz) = (gx - position[0], gz - position[2]);
            let left = (dx * dx + dz * dz).sqrt();
            let dt = last_tick.elapsed().as_secs_f32();
            last_tick = Instant::now();
            if left <= 1.0 {
                connection.send(&n3::position_update(own, movement::FORWARD_STOP, heading, position, ms(&mut since))).map_err(|e| e.to_string())?;
                break;
            }
            let step = (7.5 * dt).min(left);
            position[0] += dx / left * step;
            position[2] += dz / left * step;
            if last_send.elapsed() >= Duration::from_millis(400) {
                last_send = Instant::now();
                connection.send(&n3::position_update(own, movement::UPDATE, heading, position, ms(&mut since))).map_err(|e| e.to_string())?;
            }
        }
        pump(&mut connection, &mut state, 2500, false)?;
        let mut seen: Vec<String> = state.infos.iter().filter(|(id, i)| **id != own && !i.is_player()).filter_map(|(id, i)| Some(format!("{} ({:.0})", i.name, dist(position, state.entities.get(id)?.0)))).collect();
        seen.sort();
        eprintln!("  at ({:.0}, {:.0}): {} creatures: {}", position[0], position[2], seen.len(), seen.join(", "));
    }
    // The hostile creatures in view, nearest first.
    let mut mobs: Vec<(f32, u32, String)> = state.infos.iter().filter(|(id, i)| **id != own && !i.is_player() && !friendly(&i.name) && state.entities.contains_key(id)).map(|(id, i)| (dist(position, state.entities[id].0), *id, i.name.clone())).collect();
    mobs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    eprintln!("at ({:.1}, {:.1}, {:.1}); creatures in view:", position[0], position[1], position[2]);
    for (d, id, name) in mobs.iter().take(8) {
        eprintln!("  {d:7.1} {id:>10} {name}");
    }
    let Some(&(_, target, ref name)) = mobs.first() else { return Err("no creature in view".into()) };
    eprintln!("going for {name} ({target})");
    let mut since = clock;
    let send = |connection: &mut Connection, kind: u8, heading: f32, position: [f32; 3], since: &mut Instant| -> Result<(), String> {
        let ms = since.elapsed().as_millis().min(u32::MAX as u128) as u32;
        *since = Instant::now();
        connection.send(&n3::position_update(own, kind, heading, position, ms)).map_err(|e| e.to_string())
    };
    let (mut last_tick, mut last_send, mut started) = (Instant::now(), Instant::now(), false);
    let give_up = Instant::now() + Duration::from_secs(60);
    loop {
        pump(&mut connection, &mut state, 50, false)?;
        let goal = state.entities.get(&target).map(|e| e.0).ok_or("the creature went out of view")?;
        let (dx, dz) = (goal[0] - position[0], goal[2] - position[2]);
        let left = (dx * dx + dz * dz).sqrt();
        let heading = dx.atan2(dz);
        // (MAO_ATTACK_RANGE: stop this far off, to see what the server says about range)
        if left <= std::env::var("MAO_ATTACK_RANGE").ok().and_then(|v| v.parse().ok()).unwrap_or(2.5f32) {
            if started {
                send(&mut connection, movement::FORWARD_STOP, heading, position, &mut since)?;
            }
            break;
        }
        if Instant::now() > give_up {
            return Err("could not reach the creature".into());
        }
        let dt = last_tick.elapsed().as_secs_f32();
        last_tick = Instant::now();
        if !started {
            started = true;
            send(&mut connection, movement::FORWARD_START, heading, position, &mut since)?;
        }
        let step = (7.5 * dt).min(left);
        position[0] += dx / left * step;
        position[2] += dz / left * step;
        position[1] = goal[1];
        if last_send.elapsed() >= Duration::from_millis(400) {
            last_send = Instant::now();
            send(&mut connection, movement::UPDATE, heading, position, &mut since)?;
        }
    }
    eprintln!("[{:6.1}] next to it; attacking", clock.elapsed().as_secs_f32());
    connection.send(&n3::select_target(own, target)).map_err(|e| e.to_string())?;
    connection.send(&n3::set_target(own, target)).map_err(|e| e.to_string())?;
    connection.send(&n3::attack(own, target)).map_err(|e| e.to_string())?;
    pump(&mut connection, &mut state, seconds * 1000, true)?;
    connection.send(&n3::set_target(own, 0)).map_err(|e| e.to_string())?;
    eprintln!("[{:6.1}] done", clock.elapsed().as_secs_f32());
    Ok(())
}

/// `net <game> walk <name> <x> <z> [seconds]`: log in, walk in a straight
/// line to (x, z) the way the live window reports it, and say what the server
/// does (zoning, redirects). No window and no collision: a way to test
/// zone lines against the live server.
fn walk(game: &str, who: &str, target_x: f32, target_z: f32, seconds: u64) -> Result<(), String> {
    use mao_net::n3::movement;
    let (mut chat, list) = login(game)?;
    let character = list.iter().find(|c| c.name.eq_ignore_ascii_case(who) || c.id.to_string() == who).ok_or_else(|| format!("no character {who:?} on the account"))?;
    let own = character.id;
    let ticket = session::login_character(&mut chat, own).map_err(|e| e.to_string())?;
    let mut connection = session::enter_world(&ticket).map_err(|e| e.to_string())?;
    connection.set_timeout(Duration::from_millis(50)).map_err(|e| e.to_string())?;
    let mut state = World { own, ..World::default() };
    let clock = Instant::now();
    let until = Instant::now() + Duration::from_secs(4);
    while Instant::now() < until && !state.entities.contains_key(&own) {
        match connection.receive() {
            Ok(frame) => state.add(&frame),
            Err(session::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    let mut position = state.entities.get(&own).map(|e| e.0).ok_or("the character's position never arrived")?;
    state.arrival = None;
    connection.send(&n3::ready(own)).map_err(|e| e.to_string())?;
    if std::env::var("MAO_WALK_NOSTAND").is_err() {
        connection.send(&n3::action(own, n3::STAND)).map_err(|e| e.to_string())?;
    }
    std::thread::sleep(Duration::from_millis(std::env::var("MAO_WALK_DELAY").ok().and_then(|v| v.parse().ok()).unwrap_or(600)));
    let playfield = character.proxy[1];
    eprintln!("start at ({:.1}, {:.1}, {:.1}) in playfield {playfield}; walking to ({target_x}, {target_z})", position[0], position[1], position[2]);
    let (dx, dz) = (target_x - position[0], target_z - position[2]);
    let heading = dx.atan2(dz);
    // Heights follow the ground model, offset as the live window does.
    let db = Arc::new(ResourceDatabase::open_game(Path::new(game)).map_err(|e| e.to_string())?);
    let area = load_area(game, &db, playfield)?;
    // (MAO_WALK_ZONES=1: the height from the zone surfaces, a line down from just above the feet, as the live client's vehicle)
    let zones = std::env::var_os("MAO_WALK_ZONES").map(|_| crate::vehicle::Ground { zones: area.zones.clone().unwrap_or_default(), terrain: area.terrain.clone().map(|t| { let s = t.height_scale; (t, s) }), offset: 0.0 });
    let (terrain, collision) = (area.terrain, area.collision);
    let mut base = position[1];
    let ground = |p: [f32; 3]| terrain.as_ref().map_or(0.0, |t| t.height_at(p[0], p[2], t.height_scale));
    let offset = position[1] - ground(position);
    let mut since = clock;
    let send = |connection: &mut Connection, kind: u8, position: [f32; 3], since: &mut Instant| -> Result<(), String> {
        let ms = since.elapsed().as_millis().min(u32::MAX as u128) as u32;
        *since = Instant::now();
        let frame = n3::position_update(own, kind, heading, position, ms);
        if std::env::var("MAO_TRACE").is_ok() {
            eprintln!("  sent {}", frame.body.iter().map(|b| format!("{b:02x}")).collect::<String>());
        }
        connection.send(&frame).map_err(|e| e.to_string())
    };
    if std::env::var("MAO_WALK_NOHEAD").is_err() {
        send(&mut connection, movement::HEADING, position, &mut since)?;
    }
    send(&mut connection, movement::FORWARD_START, position, &mut since)?;
    let (mut last_tick, mut last_send, mut walking) = (Instant::now(), Instant::now(), true);
    let mut last_report = Instant::now();
    // MAO_WALK_USE=<text>: at the end of the walk, use the nearest table dynel whose name has the text (a bank terminal)
    // and print what the server answers.
    let use_wanted = std::env::var("MAO_WALK_USE").ok().map(|w| w.to_ascii_lowercase());
    let table = crate::table_dynels(&db, playfield);
    let mut used_at: Option<Instant> = None;
    let end = Instant::now() + Duration::from_secs(seconds);
    while Instant::now() < end {
        match connection.receive() {
            Ok(frame) => {
                if let Some(reply) = frame::ping_reply(&frame, own, 70_000_000 + clock.elapsed().as_millis() as u32) {
                    connection.send(&reply).map_err(|e| e.to_string())?;
                }
                if let Some(target) = system::redirect(&frame) {
                    eprintln!("[{:6.1}] the server redirects us to {target}", clock.elapsed().as_secs_f32());
                    // (as the original: straight to the new server with the same key; a new login only if that fails)
                    let mut next = hop_direct(&target, own, ticket.key).or_else(|_| hop(game, &target, own, &|t| eprintln!("{t}")))?;
                    next.set_timeout(Duration::from_millis(50)).map_err(|e| e.to_string())?;
                    let mut inside = World { own, ..World::default() };
                    let until = Instant::now() + Duration::from_secs(5);
                    while Instant::now() < until && inside.arrival.is_none() {
                        match next.receive() {
                            Ok(f) => inside.add(&f),
                            Err(session::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
                            Err(e) => return Err(format!("the shop connection ended: {e}")),
                        }
                    }
                    match inside.arrival {
                        Some((pf, at)) => eprintln!("[{:6.1}] IN the new area: playfield {pf}, arrival ({:.1}, {:.1}, {:.1})", clock.elapsed().as_secs_f32(), at[0], at[1], at[2]),
                        None => eprintln!("the new server sent no playfield"),
                    }
                    return Ok(());
                }
                trace(&frame, clock);
                if let (Some(m), Some(_)) = (Message::parse(&frame), used_at) {
                    if m.kind != n3::POSITION_UPDATE && m.kind != 0x5e477770 || m.identity.1 == own {
                        eprintln!("[{:6.1}] <- {:08x} ({:x},{:x}) {} bytes {}", clock.elapsed().as_secs_f32(), m.kind, m.identity.0, m.identity.1, m.data.len(), m.data.iter().take(48).map(|b| format!("{b:02x}")).collect::<String>());
                    }
                    if m.kind == BANK_MESSAGE {
                        let entries = mao_net::schema::Schema::global().parse_n3(m.kind, &m.data).map(|p| inventory_from_schema(p.value.get("BankSlots"))).unwrap_or_default();
                        eprintln!("  BANK: {} items, first {:?}", entries.len(), entries.iter().take(3).map(|e| (e.slot, e.container, e.low_id)).collect::<Vec<_>>());
                    }
                }
                if let Some(m) = Message::parse(&frame).filter(|m| m.kind == n3::POSITION_UPDATE && m.identity.1 == own) {
                    eprintln!("[{:6.1}] server says WE are at {:?}", clock.elapsed().as_secs_f32(), m.movement().map(|x| (x.0, x.2)));
                    if std::env::var("MAO_TRACE").is_ok() {
                        eprintln!("  echo {}", frame.body.iter().map(|b| format!("{b:02x}")).collect::<String>());
                    }
                }
                state.add(&frame);
                if let Some((pf, at)) = state.arrival.take() {
                    eprintln!("[{:6.1}] ZONED to playfield {pf}, arrival ({:.1}, {:.1}, {:.1}) (from {playfield} at ({:.1}, {:.1}))", clock.elapsed().as_secs_f32(), at[0], at[1], at[2], position[0], position[2]);
                    return Ok(());
                }
            }
            Err(session::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
            Err(e) => return Err(format!("connection ended: {e}")),
        }
        let dt = last_tick.elapsed().as_secs_f32();
        last_tick = Instant::now();
        if let (false, None, Some(w)) = (walking, used_at, use_wanted.as_ref()) {
            let near = |p: &[f32; 3]| ((p[0] - position[0]).powi(2) + (p[1] - position[1]).powi(2) + (p[2] - position[2]).powi(2)).sqrt();
            match table.iter().filter(|d| d.4.to_ascii_lowercase().contains(w)).min_by(|a, b| near(&a.2).total_cmp(&near(&b.2))) {
                Some(d) => {
                    eprintln!("[{:6.1}] USE {:?} ({:#x}, {:#x}) at {:?}, {:.2} m from us at {:?}", clock.elapsed().as_secs_f32(), d.4, d.0, d.1, d.2, near(&d.2), position);
                    connection.send(&n3::use_object(own, 1, (d.0, d.1))).map_err(|e| e.to_string())?;
                }
                None => eprintln!("no {w:?} in playfield {playfield}'s table"),
            }
            used_at = Some(Instant::now());
        }
        if used_at.is_some_and(|t| t.elapsed() > Duration::from_secs(8)) {
            break;
        }
        if walking {
            let (rx, rz) = (target_x - position[0], target_z - position[2]);
            let left = (rx * rx + rz * rz).sqrt();
            let step = std::env::var("MAO_WALK_SPEED").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(7.5) * dt;
            if left <= step {
                (position[0], position[2]) = (target_x, target_z);
                walking = false;
                if std::env::var("MAO_WALK_STEP").is_ok() {
                    // As the original at a door: stop just short, start again from there, stop at the spot.
                    let mut short = position;
                    short[0] -= heading.sin() * 1.1;
                    short[2] -= heading.cos() * 1.1;
                    send(&mut connection, movement::FORWARD_STOP, short, &mut since)?;
                    send(&mut connection, movement::FORWARD_START, short, &mut since)?;
                    std::thread::sleep(Duration::from_millis(440));
                }
                if std::env::var("MAO_WALK_JUMP").is_ok() {
                    // As the original: a jump at the spot, the apex height 2.78 above.
                    let mut apex = position;
                    apex[1] += 2.78;
                    send(&mut connection, movement::JUMP, apex, &mut since)?;
                    eprintln!("[{:6.1}] jumped at ({:.1}, {:.2}, {:.1})", clock.elapsed().as_secs_f32(), apex[0], apex[1], apex[2]);
                }
                send(&mut connection, movement::FORWARD_STOP, position, &mut since)?;
                eprintln!("[{:6.1}] arrived at ({target_x}, {:.1}, {target_z}); waiting for the server", clock.elapsed().as_secs_f32(), position[1]);
            } else {
                position[0] += rx / left * step;
                position[2] += rz / left * step;
                let floor = collision.floor(position[0], position[2], base, 0.6, 0.6).unwrap_or(f32::MIN);
                base = (ground(position) + offset).max(floor);
                if let Some(z) = zones.as_ref() {
                    if let Some((hit, _)) = z.line([position[0], position[1] + 1.5, position[2]], [position[0], position[1] - 8.0, position[2]]) {
                        base = hit[1];
                    }
                }
                position[1] = base;
                // MAO_WALK_RAMP="x0,y0,x1,y1": the height follows a ramp along x (as at a gate).
                if let Some([x0, y0, x1, y1]) = std::env::var("MAO_WALK_RAMP").ok().and_then(|v| { let n: Vec<f32> = v.split(',').filter_map(|p| p.parse().ok()).collect(); <[f32; 4]>::try_from(n).ok() }) {
                    let t = ((position[0] - x0) / (x1 - x0)).clamp(0.0, 1.0);
                    position[1] = y0 + (y1 - y0) * t;
                }
                if let Some(y) = std::env::var("MAO_WALK_Y").ok().and_then(|v| v.parse::<f32>().ok()) {
                    position[1] = y;
                }
                if last_send.elapsed() >= Duration::from_millis(400) {
                    last_send = Instant::now();
                    send(&mut connection, movement::UPDATE, position, &mut since)?;
                }
            }
            if last_report.elapsed() >= Duration::from_secs(5) {
                last_report = Instant::now();
                eprintln!("[{:6.1}] at ({:.1}, {:.1}, {:.1})", clock.elapsed().as_secs_f32(), position[0], position[1], position[2]);
            }
        }
    }
    eprintln!("no zone within {seconds} s; ended at ({:.1}, {:.1})", position[0], position[2]);
    Ok(())
}

/// The server's side of a `tools/capture_proxy.py` log: its messages, the
/// characters of any list among them and the world's traffic.
/// `net msg-stats <capture.log>`: every kind of N3 message in a proxy
/// capture, by direction: how many, their sizes, the identity types they
/// carry and the start of an example. A way to find the windows' traffic
/// (inventory, nano, missions) in a real client's session.
fn msg_stats(log: &str) -> Result<(), String> {
    let text = std::fs::read_to_string(log).map_err(|e| e.to_string())?;
    let mut readers: BTreeMap<(String, bool), Reader> = BTreeMap::new();
    // (direction, kind) -> (count, min size, max size, identity types, example)
    let mut stats: BTreeMap<(bool, u32), (usize, usize, usize, std::collections::BTreeSet<u32>, Vec<u8>)> = BTreeMap::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        let (Some(tag), Some(connection)) = (f.get(1), f.last()) else { continue };
        let server = match *tag {
            "S>C" => true,
            "C>S" => false,
            "OPEN" => {
                readers.remove(&(connection.to_string(), true));
                readers.remove(&(connection.to_string(), false));
                continue;
            }
            _ => continue,
        };
        if f.len() < 5 {
            continue;
        }
        let hex = f[3];
        let bytes: Vec<u8> = (0..hex.len() / 2).filter_map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok()).collect();
        let reader = readers.entry((connection.to_string(), server)).or_default();
        if reader.push(&bytes).is_err() {
            continue;
        }
        while let Ok(Some(m)) = reader.next() {
            if m.kind != frame::N3 {
                continue;
            }
            if let Some(msg) = Message::parse(&m) {
                let entry = stats.entry((server, msg.kind)).or_insert((0, usize::MAX, 0, Default::default(), msg.data.iter().take(48).copied().collect()));
                entry.0 += 1;
                entry.1 = entry.1.min(msg.data.len());
                entry.2 = entry.2.max(msg.data.len());
                entry.3.insert(msg.identity.0);
            }
        }
    }
    for ((server, kind), (count, min, max, types, example)) in &stats {
        println!("{} {kind:08x} x{count:<5} {min}..{max} bytes, identity types {:x?}  {}", if *server { "S>C" } else { "C>S" }, types, example.iter().map(|b| format!("{b:02x}")).collect::<String>());
    }
    Ok(())
}

/// `net msg-dump <capture.log> <kind hex | text | system> [count]`: the first
/// messages of a kind in full (an N3 kind as 8 hex digits, `text` for the
/// text frames, `system` for the system ones), with direction and identity.
fn msg_dump(log: &str, kind: &str, count: usize) -> Result<(), String> {
    let text = std::fs::read_to_string(log).map_err(|e| e.to_string())?;
    let want = u32::from_str_radix(kind, 16).ok();
    let mut readers: BTreeMap<(String, bool), Reader> = BTreeMap::new();
    let mut shown = 0;
    let mut ordinal = 0usize;
    for line in text.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        let (Some(tag), Some(connection)) = (f.get(1), f.last()) else { continue };
        let server = match *tag {
            "S>C" => true,
            "C>S" => false,
            "OPEN" => {
                readers.remove(&(connection.to_string(), true));
                readers.remove(&(connection.to_string(), false));
                continue;
            }
            _ => continue,
        };
        if f.len() < 5 {
            continue;
        }
        let bytes: Vec<u8> = (0..f[3].len() / 2).filter_map(|i| u8::from_str_radix(&f[3][2 * i..2 * i + 2], 16).ok()).collect();
        let reader = readers.entry((connection.to_string(), server)).or_default();
        if reader.push(&bytes).is_err() {
            continue;
        }
        while let Ok(Some(m)) = reader.next() {
            ordinal += 1;
            let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
            let matches = match kind {
                "text" => m.kind == frame::TEXT,
                "system" => m.kind == frame::SYSTEM,
                "all" => true,
                _ => m.kind == frame::N3 && Message::parse(&m).is_some_and(|x| Some(x.kind) == want),
            };
            if matches && shown < count {
                shown += 1;
                let dir = if server { "S>C" } else { "C>S" };
                match Message::parse(&m) {
                    Some(x) if m.kind == frame::N3 => println!("#{ordinal} {} {dir} {connection} kind {:08x} identity ({:x},{:x}) {} bytes: {}", f[0], x.kind, x.identity.0, x.identity.1, x.data.len(), hex(&x.data)),
                    _ => println!("{dir} {connection} frame kind {} src {:x} dst {:x} {} bytes: {}", m.kind, m.source, m.destination, m.body.len(), hex(&m.body)),
                }
            }
        }
    }
    Ok(())
}

/// The items in the first world-entry message of a proxy capture.
/// Every server-to-client N3 message of one type in a capture log, as (connection, parsed text).
pub(crate) fn capture_n3(log: &str, kind: u32) -> Result<Vec<String>, String> {
    let text = std::fs::read_to_string(log).map_err(|e| e.to_string())?;
    let mut readers: BTreeMap<String, Reader> = BTreeMap::new();
    let mut out = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        let (Some(tag), Some(connection)) = (f.get(1), f.last()) else { continue };
        if *tag == "OPEN" {
            readers.remove(*connection);
        }
        if *tag != "S>C" || f.len() < 5 {
            continue;
        }
        let bytes: Vec<u8> = (0..f[3].len() / 2).filter_map(|i| u8::from_str_radix(&f[3][2 * i..2 * i + 2], 16).ok()).collect();
        let reader = readers.entry(connection.to_string()).or_default();
        if reader.push(&bytes).is_err() {
            continue;
        }
        while let Ok(Some(m)) = reader.next() {
            if kind == 0 {
                if let Some(msg) = Message::parse(&m).filter(|_| m.kind == frame::N3) {
                    let name = mao_net::schema::Schema::global().n3_name(msg.kind).unwrap_or("?").to_string();
                    out.push(format!("{} {connection} {:08x} {name} from {:x}:{:x} len {}{}", f[0], msg.kind, msg.identity.0, msg.identity.1, msg.data.len(), std::env::var("MAO_FIND").ok().and_then(|h| { let pat: Vec<u8> = (0..h.len() / 2).filter_map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).ok()).collect(); let n = msg.data.windows(pat.len()).filter(|w| *w == &pat[..]).count(); (n > 0).then(|| format!(" HAS {h} x{n}")) }).unwrap_or_default()));
                }
                continue;
            }
            if let Some(msg) = Message::parse(&m).filter(|x| m.kind == frame::N3 && x.kind == kind) {
                let parsed = mao_net::schema::Schema::global().parse_n3(kind, &msg.data);
                out.push(match parsed {
                    Ok(p) => format!("{} on {connection} from {:x}:{:x} raw {}:{}", f[0], msg.identity.0, msg.identity.1, msg.data.iter().map(|b| format!("{b:02x}")).collect::<String>(), p.value.pretty()),
                    Err(e) => format!("{} on {connection}: parse error {e}: {}", f[0], msg.data.iter().map(|b| format!("{b:02x}")).collect::<String>()),
                });
            }
        }
    }
    Ok(out)
}

/// The `nth` non-empty `InventoryUpdate` of a capture: the container's identity type, its handle and its items (the loot preview).
pub(crate) fn capture_loot(log: &str, nth: usize) -> Result<(u32, u32, Vec<inventory::Entry>), String> {
    let text = std::fs::read_to_string(log).map_err(|e| e.to_string())?;
    let mut readers: BTreeMap<String, Reader> = BTreeMap::new();
    let mut seen = 0;
    for line in text.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        let (Some(tag), Some(connection)) = (f.get(1), f.last()) else { continue };
        if *tag == "OPEN" {
            readers.remove(*connection);
        }
        if *tag != "S>C" || f.len() < 5 {
            continue;
        }
        let bytes: Vec<u8> = (0..f[3].len() / 2).filter_map(|i| u8::from_str_radix(&f[3][2 * i..2 * i + 2], 16).ok()).collect();
        let reader = readers.entry(connection.to_string()).or_default();
        if reader.push(&bytes).is_err() {
            continue;
        }
        while let Ok(Some(m)) = reader.next() {
            let Some(msg) = Message::parse(&m).filter(|x| m.kind == frame::N3 && x.kind == INVENTORY_UPDATE) else { continue };
            let Ok(p) = mao_net::schema::Schema::global().parse_n3(msg.kind, &msg.data) else { continue };
            let entries = inventory_from_schema_items(p.value.get("Items"));
            let kind = p.value.get("InventoryIdentity").and_then(|v| v.get("Type")).and_then(mao_net::schema::Value::as_int).unwrap_or(0) as u32;
            if entries.is_empty() || kind == 0 {
                continue;
            }
            if seen == nth {
                return Ok((kind, p.value.get("Handle").and_then(mao_net::schema::Value::as_int).unwrap_or(0) as u32, entries));
            }
            seen += 1;
        }
    }
    Err(format!("fewer than {} containers in the capture", nth + 1))
}

/// The last world-entry message of the character `instance` in a capture: its items.
pub(crate) fn capture_entries_of(log: &str, instance: u32) -> Result<Vec<inventory::Entry>, String> {
    let text = std::fs::read_to_string(log).map_err(|e| e.to_string())?;
    let mut readers: BTreeMap<String, Reader> = BTreeMap::new();
    let mut found = None;
    for line in text.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        let (Some(tag), Some(connection)) = (f.get(1), f.last()) else { continue };
        if *tag == "OPEN" {
            readers.remove(*connection);
        }
        if *tag != "S>C" || f.len() < 5 {
            continue;
        }
        let bytes: Vec<u8> = (0..f[3].len() / 2).filter_map(|i| u8::from_str_radix(&f[3][2 * i..2 * i + 2], 16).ok()).collect();
        let reader = readers.entry(connection.to_string()).or_default();
        if reader.push(&bytes).is_err() {
            continue;
        }
        while let Ok(Some(m)) = reader.next() {
            if let Some(msg) = Message::parse(&m).filter(|x| m.kind == frame::N3 && x.kind == inventory::WORLD_ENTRY && x.identity.1 == instance) {
                found = Some(inventory::parse(&msg.data));
            }
        }
    }
    found.ok_or_else(|| "no world-entry message of that character in the capture".into())
}

pub(crate) fn capture_entries(log: &str) -> Result<Vec<inventory::Entry>, String> {
    let text = std::fs::read_to_string(log).map_err(|e| e.to_string())?;
    let mut readers: BTreeMap<String, Reader> = BTreeMap::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        let (Some(tag), Some(connection)) = (f.get(1), f.last()) else { continue };
        if *tag == "OPEN" {
            readers.remove(*connection);
        }
        if *tag != "S>C" || f.len() < 5 {
            continue;
        }
        let bytes: Vec<u8> = (0..f[3].len() / 2).filter_map(|i| u8::from_str_radix(&f[3][2 * i..2 * i + 2], 16).ok()).collect();
        let reader = readers.entry(connection.to_string()).or_default();
        if reader.push(&bytes).is_err() {
            continue;
        }
        while let Ok(Some(m)) = reader.next() {
            if let Some(msg) = Message::parse(&m).filter(|x| m.kind == frame::N3 && x.kind == inventory::WORLD_ENTRY) {
                return Ok(inventory::parse(&msg.data));
            }
        }
    }
    Err("no world-entry message in the capture".into())
}

/// The first server `QuestAlternative` (the offered missions) of a proxy capture, parsed.
pub(crate) fn capture_quest_alternative(log: &str) -> Option<mao_net::schema::Value> {
    capture_message(log, 0x5c436609)
}

/// The first server N3 message of this kind in a capture, parsed by the schema.
pub(crate) fn capture_message(log: &str, kind: u32) -> Option<mao_net::schema::Value> {
    capture_messages(log, kind, 1).into_iter().next()
}

/// The first `most` messages of a kind the server sent in a capture, parsed.
pub(crate) fn capture_messages(log: &str, kind: u32, most: usize) -> Vec<mao_net::schema::Value> {
    let mut found = Vec::new();
    let Ok(text) = std::fs::read_to_string(log) else { return found };
    let mut readers: BTreeMap<String, Reader> = BTreeMap::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        let (Some(tag), Some(connection)) = (f.get(1), f.last()) else { continue };
        if *tag == "OPEN" {
            readers.remove(*connection);
        }
        if *tag != "S>C" || f.len() < 5 {
            continue;
        }
        let bytes: Vec<u8> = (0..f[3].len() / 2).filter_map(|i| u8::from_str_radix(&f[3][2 * i..2 * i + 2], 16).ok()).collect();
        let reader = readers.entry(connection.to_string()).or_default();
        if reader.push(&bytes).is_err() {
            continue;
        }
        while let Ok(Some(m)) = reader.next() {
            if let Some(msg) = Message::parse(&m).filter(|x| m.kind == frame::N3 && x.kind == kind) {
                if let Ok(p) = mao_net::schema::Schema::global().parse_n3(msg.kind, &msg.data) {
                    found.push(p.value);
                    if found.len() >= most {
                        return found;
                    }
                }
            }
        }
    }
    found
}

/// `net <game dir> inventory <capture.log>`: the items in the first
/// world-entry message of a capture, with the names from the game's database.
fn inventory_from_capture(game: &str, log: &str) -> Result<(), String> {
    let db = Arc::new(ResourceDatabase::open_game(Path::new(game)).map_err(|e| e.to_string())?);
    let items = crate::gear::from_entries(&db, &crate::Textures::new(db.clone()), &capture_entries(log)?, 220);
    for i in &items {
        let place = match crate::gear::slot_name(i.slot) {
            Some(n) => n,
            None if i.slot >= inventory::BACKPACK_FIRST => format!("backpack {}", i.slot - inventory::BACKPACK_FIRST),
            None => format!("slot {}", i.slot),
        };
        println!("{place:<20} {} x{:<5} QL{:<4} {}  icon {}", if i.bag { "BAG" } else { "   " }, i.count, i.quality, i.name, if i.icon.is_some() { "yes" } else { "no" });
    }
    Ok(())
}

/// `net msg-check <capture.log>`: parses every N3 message of a capture with the protocol schema
/// and tells, per message kind and direction, how many parsed exactly, how many left bytes over
/// and how many failed (with the first error). `net msg-parse <log> <kind hex> [n]` prints the first
/// `n` messages of a kind as named fields.
fn msg_check(log: &str, only: Option<u32>, show: usize) -> Result<(), String> {
    use mao_net::schema::Schema;
    let schema = Schema::global();
    let text = std::fs::read_to_string(log).map_err(|e| e.to_string())?;
    let mut readers: BTreeMap<(String, bool), Reader> = BTreeMap::new();
    // (direction, kind) -> (ok, leftover, failed, undefined, first error)
    let mut stats: BTreeMap<(bool, u32), (usize, usize, usize, usize, String)> = BTreeMap::new();
    let mut shown = 0;
    for line in text.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        let (Some(tag), Some(connection)) = (f.get(1), f.last()) else { continue };
        let server = match *tag {
            "S>C" => true,
            "C>S" => false,
            "OPEN" => {
                readers.remove(&(connection.to_string(), true));
                readers.remove(&(connection.to_string(), false));
                continue;
            }
            _ => continue,
        };
        if f.len() < 5 {
            continue;
        }
        let bytes: Vec<u8> = (0..f[3].len() / 2).filter_map(|i| u8::from_str_radix(&f[3][2 * i..2 * i + 2], 16).ok()).collect();
        let reader = readers.entry((connection.to_string(), server)).or_default();
        if reader.push(&bytes).is_err() {
            continue;
        }
        while let Ok(Some(m)) = reader.next() {
            let Some(msg) = Message::parse(&m).filter(|_| m.kind == frame::N3) else { continue };
            let entry = stats.entry((server, msg.kind)).or_default();
            match schema.parse_n3(msg.kind, &msg.data) {
                Ok(p) => {
                    if p.left == 0 {
                        entry.0 += 1;
                    } else {
                        entry.1 += 1;
                        if entry.4.is_empty() {
                            entry.4 = format!("{} bytes left over of {}", p.left, msg.data.len());
                        }
                    }
                    if only == Some(msg.kind) && shown < show {
                        shown += 1;
                        println!("{} {} identity ({:x},{:x}), {} bytes, {} left over:{}", if server { "S>C" } else { "C>S" }, p.name, msg.identity.0, msg.identity.1, msg.data.len(), p.left, p.value.pretty());
                    }
                }
                Err(e) if e.starts_with("no definition") => entry.3 += 1,
                Err(e) => {
                    entry.2 += 1;
                    if entry.4.is_empty() {
                        entry.4 = e;
                    }
                }
            }
        }
    }
    if only.is_some() {
        return Ok(());
    }
    let (mut ok, mut all) = (0, 0);
    for ((server, kind), (good, left, failed, undefined, error)) in &stats {
        let name = schema.n3_name(*kind).unwrap_or("?");
        ok += good;
        all += good + left + failed + undefined;
        println!("{} {kind:08x} {name:<28} ok {good:<5} left {left:<4} failed {failed:<4} undefined {undefined:<4} {error}", if *server { "S>C" } else { "C>S" });
    }
    println!("{ok} of {all} messages parsed exactly");
    Ok(())
}

fn parse_capture(log: &str) -> Result<(), String> {
    parse_capture_world(log)?.print();
    Ok(())
}

fn parse_capture_world(log: &str) -> Result<World, String> {
    let text = std::fs::read_to_string(log).map_err(|e| e.to_string())?;
    let mut readers: BTreeMap<String, Reader> = BTreeMap::new();
    let mut world = World::default();
    for line in text.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        let (Some(tag), Some(connection)) = (f.get(1), f.last()) else { continue };
        match *tag {
            "OPEN" => {
                readers.insert(connection.to_string(), Reader::default());
            }
            "S>C" if f.len() > 4 => {
                let hex = f[3];
                let bytes: Vec<u8> = (0..hex.len() / 2).filter_map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok()).collect();
                let reader = readers.entry(connection.to_string()).or_default();
                reader.push(&bytes).map_err(|e| e.to_string())?;
                while let Some(m) = reader.next().map_err(|e| e.to_string())? {
                    if m.kind == frame::N3 {
                        world.add(&m);
                        continue;
                    }
                    let kind = system::split(&m).map(|(k, _)| k).unwrap_or(0);
                    println!("{connection} server: kind {} system type {kind:#x}, {} bytes", m.kind, m.body.len());
                    if kind == system::CHARACTER_LIST {
                        let (list, _) = system::character_list(&m).map_err(|e| e.to_string())?;
                        show(&list);
                    } else if kind == system::CHARACTER_TICKET {
                        println!("{:?}", system::ticket(&m).map_err(|e| e.to_string())?.host());
                    }
                }
            }
            _ => {}
        }
    }
    world.own = 598284;
    let _ = n3::CHARACTER;
    Ok(world)
}

#[cfg(test)]
mod door_tests {
    use super::*;

    /// The target's target is clickable as `N3Msg_CanClickTargetTarget` says: a monster's target (a player) and a
    /// player's target (a monster) are, a player fighting a player is not, nor a pet of one's own fighting a player.
    #[test]
    fn the_target_of_target_click_is_the_originals() {
        let mut world = World { own: 1, ..World::default() };
        world.names.insert(2, ("Friend".into(), true));
        world.names.insert(3, ("Rollerrat".into(), false));
        world.names.insert(4, ("My pet".into(), false));
        world.pets.insert(1, (0, 4));
        assert!(world.can_click_target_target(3, 2));
        assert!(world.can_click_target_target(2, 3));
        assert!(!world.can_click_target_target(2, 1));
        assert!(!world.can_click_target_target(4, 2));
        assert!(world.can_click_target_target(4, 3));
        // (a monster with a full update is still a monster; a tower's target is not to be had, and `/assist` on a
        // tower or on a player fighting a player does nothing)
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let base = Message { kind: n3::ENTITY_INFO, identity: (0xc350, 1), data: hex("003a04206aca0000021c43f5f0c7410028f643dc31c6000000003f38bec4000000003f31371600000741094d6f7068696e673400001812410001000100000f7e00000000") }.entity_info().unwrap();
        let info = |tower: u16| n3::EntityInfo { tower_type: Some(tower), ..base.clone() };
        world.infos.insert(3, info(0));
        world.infos.insert(5, info(1));
        world.infos.insert(2, base.clone());
        world.names.insert(5, ("Guardian Conductor".into(), false));
        assert!(world.can_click_target_target(3, 2) && !world.can_click_target_target(5, 2));
        assert!((world.is_tower(5), world.is_tower(3), world.is_tower(2), world.is_tower(99)) == (true, false, false, false));
        assert!(world.assist_is_nothing(5, 2) && world.assist_is_nothing(2, 1) && !world.assist_is_nothing(2, 3) && !world.assist_is_nothing(3, 2));
        // (an opponent that is not here: the assist goes on, as the original's does)
        assert!(!world.assist_is_nothing(5, 77));
    }

    /// One's own character with a place but no body yet (a zoning, before the new playfield's full update) is drawn as
    /// nothing, not as the red stand-in box; another character in the same state keeps its stand-in.
    #[test]
    fn ones_own_character_without_a_body_is_not_a_red_box() {
        let mut world = World { own: 7, ..World::default() };
        world.entities.insert(7, ([10.0, 0.0, 10.0], 0));
        world.entities.insert(8, ([12.0, 0.0, 10.0], 0));
        let (model, _, _) = overlay_model(&world, &BTreeMap::new(), &mut None, &|_| true, false, None);
        assert!(!model.instances.iter().any(|(part, _)| *part == 0));
        assert_eq!(model.instances.iter().filter(|(part, _)| *part == 1).count(), 1);
    }

    /// A worn mesh's place names its attractor by the whole name (AttractorMesh::GetName's table): the head's place
    /// (and a mesh standing in for the head) the head, 5 the back, 14 the left forearm; nothing past the table.
    #[test]
    fn worn_places_name_whole_attractors() {
        assert_eq!(attractor_name(0), Some("Attractor01_head"));
        assert_eq!(attractor_name(mao_net::n3::HEAD_REPLACED), Some("Attractor01_head"));
        assert_eq!(attractor_name(5), Some("Attractor06_back"));
        assert_eq!(attractor_name(14), Some("Attractor15_leftforearm"));
        assert_eq!(attractor_name(15), None);
    }

    #[test]
    fn nanos_join_and_leave_the_running_list() {
        let mut w = World::default();
        w.nano_duration(10, 5000);
        w.nano_duration(11, 300);
        assert_eq!(w.nanos, vec![10, 11]);
        // a second later the short one has run out, the long one has not
        w.nano_times_at = Some(Instant::now() - Duration::from_secs(1));
        w.prune_nanos();
        assert_eq!(w.nanos, vec![10]);
        assert_eq!(w.nano_times.len(), 1);
        // casting it again sets its time
        w.nano_duration(10, 9000);
        assert_eq!(w.nano_times, vec![(10, 9000)]);
    }

    /// The Arete Landing capture's `SpecialAttackWeapon` for the character: the plain attack (100), Dimach (144) and
    /// Brawl (142) are its listed specials; another character's list is not taken for one's own.
    #[test]
    fn the_servers_special_attacks_are_listed() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let own = 0x7b1a0021;
        let data = hex("0100000fc40000aac000023569000000644d4141540000a4310000a430000000904449495400011294000112950000008e425241570000000500000005000000050000000600000064");
        let mut w = World { own, ..World::default() };
        w.add(&Message { kind: SPECIAL_ATTACK_WEAPON, identity: (0xc350, own + 1), data: data.clone() }.frame(1));
        assert!(w.specials.is_none() && !w.specials_changed);
        w.add(&Message { kind: SPECIAL_ATTACK_WEAPON, identity: (0xc350, own), data: data.clone() }.frame(1));
        assert_eq!(w.specials.as_deref(), Some(&[100, 144, 142][..]));
        assert!(w.specials_changed);
        // (told again the same: nothing changed)
        w.specials_changed = false;
        w.add(&Message { kind: SPECIAL_ATTACK_WEAPON, identity: (0xc350, own), data }.frame(1));
        assert!(!w.specials_changed);
    }

    /// A held weapon's mesh goes to its hand's place, the right hand's for wear place 6 and the left's for 8, where the
    /// listed meshes leave the hand empty; a weapon without a mesh hangs nothing, and what is listed stays as it is.
    #[test]
    fn held_weapons_hang_in_the_empty_hands() {
        let mesh_of = |template: u32| (template != 9).then_some(template + 100);
        let listed = [(0u8, 40250u32, 0u32), (5, 0x2cff, 7)];
        assert_eq!(gear_with_weapons(&listed, [None, None], &mesh_of), listed.to_vec());
        assert_eq!(gear_with_weapons(&listed, [Some(1), None], &mesh_of), vec![(0, 40250, 0), (5, 0x2cff, 7), (1, 101, 0)]);
        assert_eq!(gear_with_weapons(&[], [Some(1), Some(2)], &mesh_of), vec![(1, 101, 0), (2, 102, 0)]);
        assert_eq!(gear_with_weapons(&[], [None, Some(2)], &mesh_of), vec![(2, 102, 0)]);
        // (a weapon with no mesh of its own)
        assert_eq!(gear_with_weapons(&[], [Some(9), Some(2)], &mesh_of), vec![(2, 102, 0)]);
        // (the hand the update already fills keeps what is listed there)
        assert_eq!(gear_with_weapons(&[(1, 555, 0)], [Some(1), Some(2)], &mesh_of), vec![(1, 555, 0), (2, 102, 0)]);
    }

    /// `MAO_GAME`: a creature the server told to hold a weapon is drawn with the weapon's mesh in its hand, as a person
    /// is: the original hangs it on whatever body the holder has (Gamecode FUN_1009cda2). The cyborgs' body (template
    /// 0x44f1, `android.cir`, with both hands' attachment points) with an Ofab Shark (0x40b83, mesh 0x4019c) in place 6
    /// has more parts than with its hands empty. Until 2026-12-31 a creature was drawn with the meshes of its own update
    /// alone, and the server lists no weapon there for most of them: the cyborgs fired with empty hands.
    #[test]
    fn a_creature_holds_the_weapon_it_was_told() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = Arc::new(ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap());
        set_item_db(db.clone());
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let base = Message { kind: n3::ENTITY_INFO, identity: (0xc350, 1), data: hex("003a04206aca0000021c43f5f0c7410028f643dc31c6000000003f38bec4000000003f31371600000741094d6f7068696e673400001812410001000100000f7e00000000") }.entity_info().unwrap();
        let mut w = World { own: 1, ..World::default() };
        w.entities.insert(2, ([0.0; 3], 0));
        w.infos.insert(2, n3::EntityInfo { breed: 6, sex: 0, template: Some(0x44f1), meshes: Vec::new(), ..base });
        let parts = |w: &World| {
            let mut chars = Characters::new(db.clone()).ok();
            overlay_model(w, &BTreeMap::new(), &mut chars, &|_| true, false, None).0.parts.len()
        };
        let bare = parts(&w);
        assert!(bare > 0);
        w.weapons.insert((2, 6), 0x40b83);
        assert!(parts(&w) > bare, "the rifle is not drawn: {bare} parts with it and without");
    }

    /// Another player's organization is kept from the server's `OrgInfoPacket` (2e2a4a6b), which follows the
    /// player's own announcement (captured 2026-10-31: "Warrior Lords", "Untamed Love Machines").
    #[test]
    fn another_players_organization_is_kept() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let mut w = World { own: 1, ..World::default() };
        w.add(&Message { kind: 0x2e2a4a6b, identity: (0xc350, 0x7afc14fd), data: hex("000000024b000d57617272696f72204c6f726473") }.frame(1));
        assert_eq!(w.orgs.get(&0x7afc14fd).map(String::as_str), Some("Warrior Lords"));
        w.add(&Message { kind: 0x2e2a4a6b, identity: (0xc350, 0x70cbbed0), data: hex("00002008010015556e74616d6564204c6f7665204d616368696e6573") }.frame(1));
        assert_eq!(w.orgs.get(&0x70cbbed0).map(String::as_str), Some("Untamed Love Machines"));
        // (most players' organization is in their own announcement, with the flags' bit 26: a captured one, its
        // character's name changed)
        let update = hex("003a04004aca0000028f454a25dc420edc28446df6a1000000003f610d50000000003ef4078c0000066805416e6e610000181241000100010000007000000000000500060006000600120009000d0024f80100044469616701002300000000000064001f000000002a00000000000000008000000008010001000100010001000000030000000000000000000000000000000000009cf909000003f1000017a600000000000000000000000000000001000000000000000000000002000000000000000000000003000000000000000000000004000000000000000000000fc40000009cf9000000000401000183520000000002050004193e000417bf000000000000");
        let info = Message { kind: n3::ENTITY_INFO, identity: (0xc350, 9), data: update.clone() }.entity_info().unwrap();
        assert_eq!((info.name.as_str(), info.organization.clone()), ("Anna", Some((0x24f801, "Diag".to_string()))));
        w.add(&Message { kind: n3::ENTITY_INFO, identity: (0xc350, 9), data: update }.frame(1));
        assert_eq!(w.orgs.get(&9).map(String::as_str), Some("Diag"));
    }

    /// `MAO_GAME`: a body with a gun in its hand has the gun's fire point among its frames (`gunfire::FIRE_POINTS`), ahead
    /// of the hand that holds it; one with nothing in hand, or with a sword, has none. The medium shotgun's mesh (7797)
    /// has its fire point 0.59 along its barrel.
    #[test]
    fn a_held_gun_gives_the_body_a_fire_point() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = Arc::new(ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap());
        let mesh = db.get(mao_formats::resource::Id { kind: 0xf6951, instance: 7797 }).unwrap().unwrap();
        let point = fire_point(&mesh).unwrap();
        assert!((point[14] - 0.592).abs() < 0.01, "{:?}", &point[12..15]);
        let mut chars = Characters::new(db).unwrap();
        let frames = |chars: &mut Characters, gear: &[(u8, u32, u32)]| {
            chars.parts(0, 1, 2, None, None, 0.0, 0.0, 100.0, &[], &[], gear, None, None, None, false, None, None, None).unwrap();
            chars.frames.get(&0).cloned().unwrap()
        };
        let place = |frames: &[(String, model::Matrix)], name: &str| frames.iter().find(|(n, _)| n == name).map(|(_, m)| [m[12], m[13], m[14]]);
        let bare = frames(&mut chars, &[]);
        assert!(crate::gunfire::FIRE_POINTS.iter().all(|p| place(&bare, p).is_none()));
        let armed = frames(&mut chars, &[(1, 7797, 0)]);
        let (fire, hand) = (place(&armed, crate::gunfire::FIRE_POINTS[0]).unwrap(), place(&armed, "Attractor02_righthand").unwrap());
        let far = [0, 1, 2].map(|k| (fire[k] - hand[k]).powi(2)).iter().sum::<f32>().sqrt();
        assert!((0.3..1.0).contains(&far), "the fire point {far} from the hand");
        assert!(place(&armed, crate::gunfire::FIRE_POINTS[1]).is_none());
        // (in the left hand: the left one's)
        let left = frames(&mut chars, &[(2, 7797, 0)]);
        assert!(place(&left, crate::gunfire::FIRE_POINTS[1]).is_some() && place(&left, crate::gunfire::FIRE_POINTS[0]).is_none());
    }

    /// `MAO_GAME`: a body's frames carry the blades of light of what it holds (`blade`). The Sword of Dusk's hilt (mesh
    /// 247129) asks for a light sabre of a dark red, a metre and a third long, whatever the weapon; an E-Blade's mesh
    /// (7802) glows along its blade only where its weapon is a melee energy weapon's (the Dull E-Blade, 0x1dd2f, of energy
    /// damage; a medium shotgun is none); the energy knife's (254303) has three blades.
    #[test]
    fn a_held_blade_of_light_is_among_the_body_s_frames() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = Arc::new(ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap());
        let template = |instance: u32| db.get(mao_formats::resource::Id { kind: mao_formats::item::TEMPLATE, instance }).unwrap().unwrap();
        let energy = crate::blade::tint(&template(0x1dd2f));
        assert_eq!(energy, Some(crate::blade::colour_of(92)));
        assert_eq!(crate::blade::tint(&template(0x42563)), None);
        let mut chars = Characters::new(db.clone()).unwrap();
        let mut held = |gear: &[(u8, u32, u32)], tints: [Option<[u8; 3]>; 2]| {
            chars.blade_tints = tints;
            chars.parts(0, 1, 2, None, None, 0.0, 0.0, 100.0, &[], &[], gear, None, None, None, false, None, None, None).unwrap();
            crate::blade::blades(chars.frames.get(&0).unwrap())
        };
        assert!(held(&[], [energy; 2]).is_empty());
        let dusk = held(&[(1, 247129, 0)], [None; 2]);
        assert_eq!(dusk.len(), 1);
        assert!((dusk[0].long() - 4.0 * 85.0 / 255.0).abs() < 0.01 && dusk[0].look == crate::blade::Look { colour: [0x94, 0, 0], light: true, halo: 0 });
        assert!(!dusk[0].left && !dusk[0].swinging);
        // (an E-Blade: a glow of the weapon's colour over four fifths of its 0.96 m, in the hand that holds it)
        assert!(held(&[(1, 7802, 0)], [None; 2]).is_empty());
        let blade = held(&[(2, 7802, 0)], [None, energy]);
        assert_eq!(blade.len(), 1);
        assert!(blade[0].left && !blade[0].look.light && Some(blade[0].look.colour) == energy && (0.7..0.85).contains(&blade[0].long()), "{blade:?}");
        assert_eq!(held(&[(1, 254303, 0)], [energy, None]).len(), 3);
        // (a swing's body says so, for the arc)
        chars.blade_tints = [None; 2];
        chars.parts(0, 1, 2, None, None, 0.0, 0.0, 100.0, &[], &[], &[(1, 247129, 0)], None, Some((0x3c1ee, 6, Instant::now(), 0, 0xb)), Some((0x3c1ee, 6)), true, None, None, None).unwrap();
        assert!(crate::blade::blades(chars.frames.get(&0).unwrap())[0].swinging);
    }

    /// `MAO_GAME`: what may go to a wear place (`N3Msg_IsItemPossibleToWear`): a nano crystal nowhere and a rifle not in
    /// a place its placement mask lacks, both without a word; the rifle in the right hand is not refused that way.
    #[test]
    fn only_what_may_be_worn_goes_to_a_wear_place() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = Arc::new(mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap());
        let _ = ITEM_DB.set(db.clone());
        let entry = |slot: u32, low_id: u32| inventory::Entry { slot, flags: 0, count: 1, container: (0, 0), low_id, high_id: low_id, quality: 1, extra: 0 };
        let w = World { own: 7, ..World::default() };
        let (crystal, rifle) = (entry(0x45, 0x46147), entry(0x46, 0x1dae1));
        assert_eq!(w.wear_refusal(&crystal, 6, &db, None), Some(Vec::new()));
        assert_eq!(w.wear_refusal(&rifle, 0x11, &db, None), Some(Vec::new()));
        assert_ne!(w.wear_refusal(&rifle, 6, &db, None), Some(Vec::new()));
    }

    /// `MAO_GAME`: a Fixer's Cluster Bullets (158951) are used with an SMG in hand: Fixer, SMG skill above 6 and
    /// EquippedWeapons (274) with 16, which the client works out from the weapons in hand as the original does (the
    /// user's refusal of 2026-11-29). The Solar-Powered Submachine Gun (121571) attacks with SMG alone: 0x14; the F.D.A.
    /// Insurgent Fly (124042), wielded with SMG and Rifle, attacks with Rifle: 0x1004, and the bullets are refused.
    #[test]
    fn special_bullets_are_used_with_an_smg_in_hand() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = Arc::new(mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap());
        let _ = ITEM_DB.set(db.clone());
        let item = |slot: u32, id: u32| inventory::Entry { slot, flags: 1, count: 1, container: (0, 0), low_id: id, high_id: id, quality: 1, extra: 0 };
        let bullets = item(0x40, 158951);
        let mut w = World { own: 7, worn: vec![bullets], ..World::default() };
        w.stats.extend([(0x36, 20), (60, 4), (148, 40)]);
        assert_eq!(w.use_refusal(&bullets, &db), Some(vec![Say::Named("Feedback_UnableToPerformThisAction")]), "no SMG in hand");
        w.worn.push(item(6, 124042));
        assert_eq!(crate::requirements::Context::stat(&w, (crate::requirements::CHARACTER, 7), 274), Some(0x1004));
        assert!(w.use_refusal(&bullets, &db).is_some());
        w.worn[1] = item(6, 121571);
        assert_eq!(crate::requirements::Context::stat(&w, (crate::requirements::CHARACTER, 7), 274), Some(0x14));
        assert_eq!(w.use_refusal(&bullets, &db), None);
        // (in the left hand as well)
        w.worn[1].slot = 8;
        assert_eq!(w.use_refusal(&bullets, &db), None);
    }

    /// `MAO_GAME`: the user's Health and Nano Recharger of 2026-12-20 (291082: "was unable to use heal recharger with
    /// strange message"). Its use asks Treatment or First Aid above 6, that the character sits (`WaitState`, stat 430,
    /// is 2) and, of its target, a player who sits or what only the server judges. The original keeps that stat itself
    /// as its character sits down and gets up (`World::own_wait_state`); this client judged the 0 the server's world
    /// entry gives, so the use was refused whenever the list was judged to its end (with one's own character
    /// selected), sitting or not, and said only `Feedback_UnableToPerformThisAction`. Now it goes out sitting; and
    /// what the check tells of a failed comparison is said before that line, as the original's use check asks its
    /// evaluator to tell (FUN_100816f6(3, character, 0, 1, 0): the feedback flag is the 1).
    #[test]
    fn the_recharger_is_used_sitting() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = Arc::new(mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap());
        let _ = ITEM_DB.set(db.clone());
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let recharger = inventory::Entry { slot: 64, flags: 1, count: 30, container: (0, 0), low_id: 291082, high_id: 291082, quality: 1, extra: 0 };
        let (own, other) = (7, 9);
        let me = (crate::requirements::CHARACTER, own);
        let mut w = World { own, worn: vec![recharger], ..World::default() };
        w.stats.extend([(0x36, 5), (123, 10), (124, 10), (430, 0)]);
        w.selected = Some(own);
        let unable = Say::Named("Feedback_UnableToPerformThisAction");
        let sit = Say::Told(crate::requirements::Told::Plain("Feedback_TargetMustBeSitting"));
        let state = |w: &World| crate::requirements::Context::stat(w, me, 430);
        // (standing: the character does not sit, nor does its target, itself; then the use's own line)
        assert_eq!((state(&w), w.use_refusal(&recharger, &db)), (Some(0), Some(vec![sit, sit, unable])));
        // (sat down by the key, or come in sitting after a `/camp`: the use goes out)
        w.seated.insert(own);
        assert_eq!((state(&w), w.use_refusal(&recharger, &db)), (Some(2), None));
        w.seated.clear();
        w.grounded.insert(own);
        assert_eq!((state(&w), w.use_refusal(&recharger, &db)), (Some(2), None));
        w.grounded.clear();
        // (crawling is not sitting: 0xe)
        w.own_crawling = true;
        assert_eq!((state(&w), w.use_refusal(&recharger, &db).is_some()), (Some(0xe), true));
        w.own_crawling = false;
        // (sleeping 0xf and lounging 0x10 are not sitting either. Sat up from sleeping the stat is 0, from lounging 2:
        // FUN_1006ece8 and FUN_1006ee92.)
        let social = |action: &str| Message { kind: 0x3b290771, identity: (0xc350, own), data: hex(&format!("000000000100000000000000{action}")) }.frame(1);
        let up = || Message { kind: 0x5e477770, identity: (0xc350, own), data: hex("000000005700000000000000000000000000000000000000000000") }.frame(1);
        w.seated.insert(own);
        w.add(&social("44"));
        assert_eq!((state(&w), w.use_refusal(&recharger, &db).is_some()), (Some(0xf), true));
        w.add(&up());
        assert_eq!((state(&w), w.held_action(own), w.use_refusal(&recharger, &db).is_some()), (Some(0), Some(0xd5), true));
        w.add(&social("45"));
        assert_eq!((state(&w), w.use_refusal(&recharger, &db).is_some()), (Some(0x10), true));
        w.add(&up());
        assert_eq!((state(&w), w.held_action(own), w.use_refusal(&recharger, &db)), (Some(2), Some(0xd5), None));
        // (got up, and sat down again after a sleep: sitting as any other time)
        w.add(&social("44"));
        w.add(&up());
        w.add(&up());
        assert_eq!((state(&w), w.held_action(own)), (Some(0), None));
        w.seated.insert(own);
        assert_eq!((state(&w), w.use_refusal(&recharger, &db)), (Some(2), None));
        // (nothing selected: "On Target" finds nobody, said at once, and what was gathered before it is not told)
        w.selected = None;
        let need = Say::Told(crate::requirements::Told::Plain("Feedback_NeedToSelectATarget"));
        assert_eq!(w.use_refusal(&recharger, &db), Some(vec![need, unable]));
        assert_eq!(crate::requirements::evaluate_told(&[(124, 100, 2), (0, 0, 0x12), (124, 5, 2)], me, &w), (Ok(false), vec![crate::requirements::Told::Plain("Feedback_NeedToSelectATarget")]));
        // (someone else selected: what the client does not know of them is the server's to judge)
        w.selected = Some(other);
        assert_eq!(w.use_refusal(&recharger, &db), None);
        // (short of both skills, sitting: each is told, then the use's line; below level 2 the hint to raise skills)
        w.selected = Some(own);
        w.stats.extend([(123, 3), (124, 3)]);
        let least = |stat| Say::Told(crate::requirements::Told::AtLeast { target: false, stat, value: 7 });
        assert_eq!(w.use_refusal(&recharger, &db), Some(vec![least(124), least(123), unable]));
        w.stats.insert(0x36, 1);
        assert_eq!(w.use_refusal(&recharger, &db), Some(vec![least(124), least(123), unable, Say::Named("Feedback_IncreaseTheNecessarySkills")]));
        // (the lines are the game's own texts)
        let texts = mao_formats::ldb::Texts::parse(&std::fs::read(std::path::Path::new(&game).join("cd_image/text/text.mdb")).unwrap()).unwrap();
        for name in ["Feedback_TargetMustBeSitting", "Feedback_NeedToSelectATarget"] {
            assert!(texts.named(mao_formats::ldb::FEEDBACK, name).is_some(), "{name}");
        }
    }

    /// `MAO_GAME` and `MAO_CAPTURE=<the dump.txt of arete-20261030-1655>`: every use of a Health and Nano Recharger or
    /// a Health and Nano Stim the ORIGINAL client sent in that capture passes this client's use check at that moment
    /// (the original's check let each of them out, and the server took each). The capture's messages go through the
    /// world, with what the play loop does of the client's own: the selection (the original's `LookAt`, sent as the
    /// selection changes) and sitting down by the sit movement (0x1e). The player sits and selects the character
    /// before every recharger; until 2026-12-20 this client refused all thirteen.
    #[test]
    fn the_uses_the_original_sent_pass_the_use_check() {
        let (Some(game), Some(path)) = (std::env::var_os("MAO_GAME"), std::env::var_os("MAO_CAPTURE")) else { return };
        let db = Arc::new(mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap());
        let _ = ITEM_DB.set(db.clone());
        let text = String::from_utf8_lossy(&std::fs::read(path).unwrap()).into_owned();
        let hex = |s: &str| (0..s.len() / 2).filter_map(|i| u8::from_str_radix(s.get(2 * i..2 * i + 2)?, 16).ok()).collect::<Vec<u8>>();
        let word = |d: &[u8], at: usize| u32::from_be_bytes([d[at], d[at + 1], d[at + 2], d[at + 3]]);
        let mut w = World::default();
        let (mut rechargers, mut stims, mut refused) = (0, 0, Vec::new());
        for line in text.lines() {
            let mut words = line.split_whitespace();
            let (Some(n), Some(_), Some(way), Some(_), Some("kind"), Some(kind), Some("identity"), Some(identity)) = (words.next(), words.next(), words.next(), words.next(), words.next(), words.next(), words.next(), words.next()) else { continue };
            let Some((kind, (kind_of, id))) = u32::from_str_radix(kind, 16).ok().zip(identity.trim_matches(|c| c == '(' || c == ')').split_once(',').and_then(|(a, b)| Some((u32::from_str_radix(a, 16).ok()?, u32::from_str_radix(b, 16).ok()?)))) else { continue };
            let data = hex(line.rsplit_once("bytes: ").map_or("", |p| p.1).trim());
            if way == "S>C" {
                w.add(&Message { kind, identity: (kind_of, id), data }.frame(1));
                continue;
            }
            if w.own == 0 && kind_of == 0xc350 {
                w.own = id;
            }
            match kind {
                // (`LookAt`: a byte, the selected one's identity)
                0x2252445f if data.len() >= 9 => w.selected = Some(word(&data, 5)).filter(|&t| t != 0),
                // (the sit movement, as the play loop keeps it)
                n3::POSITION_UPDATE if id == w.own && data.get(1) == Some(&n3::movement::SIT) => {
                    w.seated.insert(id);
                }
                // (a use of an inventory place: the last two words are 0x68 and the place)
                0x52526858 if data.len() >= 8 && word(&data, data.len() - 8) == 0x68 => {
                    let place = word(&data, data.len() - 4);
                    let Some(entry) = w.worn.iter().find(|e| e.slot == place && !e.is_bag() && matches!(e.low_id, 291082 | 291043)).cloned() else { continue };
                    w.mods_dirty = true;
                    w.refresh_mods(&db);
                    if entry.low_id == 291082 { rechargers += 1 } else { stims += 1 }
                    if let Some(says) = w.use_refusal(&entry, &db) {
                        refused.push(format!("{n}: item {} at {place}, selected {:x?}, WaitState {:?}: {says:?}", entry.low_id, w.selected, crate::requirements::Context::stat(&w, (crate::requirements::CHARACTER, w.own), 430)));
                    }
                }
                _ => {}
            }
        }
        assert!(refused.is_empty(), "{} of {} uses refused:\n{}", refused.len(), rechargers + stims, refused.join("\n"));
        assert!(rechargers >= 10 && stims >= 3, "{rechargers} rechargers, {stims} stims");
    }

    /// `MAO_GAME`: the user's Shiny Sword of 2026-11-24 (297289), whose use gives a mission once: its use action asks
    /// that MissionBits15, stat 686, lacks 0x1000. With the bit set the client refuses the use itself with the
    /// original's line, and with its second line for a character below level 2; without the bit the use goes out. A
    /// server's refusal of a use the client let through is said only where a stat was never told.
    #[test]
    fn a_use_short_of_its_requirements_is_refused_with_the_originals_line() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = Arc::new(mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap());
        let _ = ITEM_DB.set(db.clone());
        let sword = inventory::Entry { slot: 71, flags: 161, count: 1, container: (0, 0), low_id: 297289, high_id: 297289, quality: 1, extra: 0 };
        let recharger = inventory::Entry { slot: 64, flags: 1, count: 30, container: (0, 0), low_id: 291082, high_id: 291082, quality: 1, extra: 0 };
        let own = 7;
        let mut w = World { own, worn: vec![sword, recharger], ..World::default() };
        w.stats.insert(0x36, 5);
        // (the stat never told: judged as 0, the use goes out, and the stat is named as untold)
        assert_eq!(w.use_refusal(&sword, &db), None);
        assert_eq!(w.use_untold(&sword, &db), vec![686]);
        w.stats.insert(686, 0x0800);
        assert_eq!((w.use_refusal(&sword, &db), w.use_untold(&sword, &db)), (None, Vec::new()));
        // (the mission was given: the bit is set)
        w.stats.insert(686, 0x1800);
        assert_eq!(w.use_refusal(&sword, &db), Some(vec![Say::Named("Feedback_UnableToPerformThisAction")]));
        // (the line is the game's own text of that name)
        let texts = mao_formats::ldb::Texts::parse(&std::fs::read(std::path::Path::new(&game).join("cd_image/text/text.mdb")).unwrap()).unwrap();
        assert_eq!(texts.named(mao_formats::ldb::FEEDBACK, "Feedback_UnableToPerformThisAction"), Some("You're unable to perform this action; please check the requirements of the item."));
        assert!(texts.named(mao_formats::ldb::FEEDBACK, "Feedback_IncreaseTheNecessarySkills").is_some());
        w.stats.insert(0x36, 1);
        assert_eq!(w.use_refusal(&sword, &db), Some(vec![Say::Named("Feedback_UnableToPerformThisAction"), Say::Named("Feedback_IncreaseTheNecessarySkills")]));
        w.stats.insert(0x36, 5);
        // (the server's refusal of a plain use: said only where the client could not judge)
        let refused = |place: u32| {
            let mut data = vec![0u8];
            for word in [2u32, 9, 3, 1, 0xc350, own, 0x68, place] {
                data.extend_from_slice(&word.to_be_bytes());
            }
            Message { kind: 0x52526858, identity: (0xc350, own), data }.frame(1)
        };
        w.game_lines.clear();
        w.add(&refused(71));
        assert!(w.game_lines.is_empty());
        w.stats.remove(&686);
        w.add(&refused(71));
        assert_eq!(w.game_lines.len(), 1);
        assert!(w.game_lines[0].text.contains("check the requirements of the item"));
    }

    /// `MAO_GAME`: the user's mission belt of 2026-11-18, a Belt Component Platform of quality 30 between the
    /// templates 36782 and 36777, which asks for Computer Literacy above 75 to be wielded. A character short of it is
    /// refused before anything moves, with the evaluator's line and no other; one who has it by what is trained, or
    /// by what the attributes add, is not. A requirement the worn item's own effect meets is not met for the swap.
    #[test]
    fn a_belt_is_judged_by_its_wield_requirement_before_a_swap() {
        use crate::requirements::Told;
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = Arc::new(mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap());
        let _ = ITEM_DB.set(db.clone());
        let entry = |slot: u32, low_id: u32, high_id: u32, quality: u32| inventory::Entry { slot, flags: 0, count: 1, container: (0, 0), low_id, high_id, quality, extra: 0 };
        let (new, old) = (entry(79, 36782, 36777, 30), entry(7, 252158, 252158, 1));
        let short = Some(vec![Say::Told(Told::AtLeast { target: false, stat: 161, value: 76 })]);
        let mut w = World { own: 7, worn: vec![old, new], ..World::default() };
        w.stats.insert(161, 40);
        assert_eq!(w.wear_refusal(&new, 7, &db, Some(&old)), short);
        assert_eq!(w.wear_refusal(&new, 7, &db, None), short);
        // (the line, in the game's words when its texts are at hand)
        let line = Say::Told(Told::AtLeast { target: false, stat: 161, value: 76 }).line().text;
        assert!(line.contains("76") && line.contains("Computer Literacy"), "{line}");
        // (trained enough)
        w.stats.insert(161, 76);
        assert_eq!(w.wear_refusal(&new, 7, &db, Some(&old)), None);
        // (not trained enough, but the attributes add the rest: the shown value is judged)
        w.stats.insert(161, 40);
        for attribute in 0x10..=0x15 {
            w.stats.insert(attribute, 600);
        }
        assert!(crate::derived::judged_one(&w.stats, &w.item_mods, 161) > 75);
        assert_eq!(w.wear_refusal(&new, 7, &db, Some(&old)), None);
        // (the deck: the worn belt gives two places, so a unit goes onto the first two and not the third; and the
        // belt neither comes off nor is changed while a unit is on)
        let unit = entry(80, 36779, 36779, 1);
        w.worn.push(unit);
        w.item_mods = crate::derived::worn_modifiers(&db, &w.worn, 1);
        assert_eq!(w.item_mods.get(&45), Some(&2));
        assert_eq!((w.wear_refusal(&unit, 9, &db, None), w.wear_refusal(&unit, 10, &db, None)), (None, None));
        assert_eq!(w.wear_refusal(&unit, 11, &db, None), Some(vec![Say::Named("Feedback_ThisItemRequiresComputerDeck")]));
        assert_eq!((w.unwear_refusal(7, 81), w.wear_refusal(&new, 7, &db, Some(&old))), (None, None));
        w.worn.iter_mut().find(|e| e.slot == 80).unwrap().slot = 9;
        let full = Some(vec![Say::Named("Feedback_DeckMustBeEmptyBeforeUnequipped")]);
        assert_eq!((w.unwear_refusal(7, 81), w.wear_refusal(&new, 7, &db, Some(&old))), (full.clone(), full));
        assert_eq!(w.unwear_refusal(9, 81), None);
        w.worn.retain(|e| e.slot != 9);
        w.item_mods.clear();
        // (what the worn belt gives goes with it: its deck places and NCU are not there to be counted on)
        let level = 1;
        w.item_mods = crate::derived::worn_modifiers(&db, &w.worn, level);
        let given: Vec<(u32, i64)> = crate::derived::effects(&db, &old, level);
        assert!(!given.is_empty());
        let left = crate::derived::modifiers_without(&db, &w.item_mods, &old, level);
        for (stat, amount) in given {
            assert_eq!(left.get(&stat).copied().unwrap_or(0), w.item_mods[&stat] - amount);
            let stripped = Stripped { world: &w, modifiers: left.clone() };
            let criteria = [(stat, 0, 2)];
            let own = (crate::requirements::CHARACTER, w.own);
            assert_eq!(crate::requirements::evaluate(&criteria, own, &w), Ok(true));
            assert_eq!(crate::requirements::evaluate(&criteria, own, &stripped), Ok(false));
        }
    }

    /// An item move the server refuses is taken back, one it takes stays (the two answers seen live on 2026-11-10: a nano
    /// crystal dragged to the right hand, then a rifle).
    #[test]
    fn a_refused_item_move_is_taken_back() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let own = 0x7b1e5338;
        let entry = |slot: u32, low_id: u32| inventory::Entry { slot, flags: 0, count: 1, container: (0, 0), low_id, high_id: low_id, quality: 1, extra: 0 };
        let places = |w: &World| { let mut v: Vec<(u32, u32)> = w.worn.iter().map(|e| (e.slot, e.low_id)).collect(); v.sort(); v };
        let mut w = World { own, ..World::default() };
        // (the crystal shown in the hand at once, as the loop does on asking)
        w.worn = vec![entry(6, 0x46147), entry(0x46, 0x1dae1)];
        w.moves_asked.push((0x45, 6, false));
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, own), data: hex("000000009200000000000000680000004500000000000000000000") }.frame(1));
        assert_eq!((places(&w), w.moves_asked.len()), (vec![(0x45, 0x46147), (0x46, 0x1dae1)], 0));
        // (the rifle: asked, shown, and the server's `ContainerAddItem` names the old place and the new)
        w.worn[1].slot = 6;
        w.moves_asked.push((0x46, 6, false));
        w.add(&Message { kind: CONTAINER_ADD_ITEM, identity: (0xc350, own), data: hex("0000000068000000460000c3507b1e533800000006") }.frame(1));
        assert_eq!((places(&w), w.moves_asked.len()), (vec![(6, 0x1dae1), (0x45, 0x46147)], 0));
    }

    /// Takes into the inventory sent before the server answers each hold a free place, as the original moves the item in
    /// at once (`N3Msg_MoveItemToInventory`): with two free places a third quick take is refused (the user's loot of
    /// 2026-11-29 took more than there was room for); an answer gives its place to the item, and an unanswered take
    /// lets its place go after a while.
    #[test]
    fn quick_takes_hold_the_backpacks_free_places() {
        let entry = |slot: u32, low_id: u32| inventory::Entry { slot, flags: 0, count: 1, container: (0, 0), low_id, high_id: low_id, quality: 1, extra: 0 };
        let full = inventory::BACKPACK_FIRST..inventory::BACKPACK_FIRST + crate::gear::PACK_SLOTS - 2;
        let mut w = World { own: 7, worn: full.map(|s| entry(s, 1000 + s)).collect(), ..World::default() };
        assert!(w.hold_place() && w.hold_place());
        assert!(!w.hold_place(), "a third take with two free places");
        // (one answered: the item takes a place, which its hold had kept; still nothing free)
        w.take_in(entry(0, 5000));
        assert!(!w.hold_place());
        // (the other never answered: its place goes back after a while)
        w.places_held[0] -= PLACE_HELD_FOR;
        assert!(w.hold_place());
        assert!(!w.hold_place());
    }

    /// The server's pet duel messages (the two seen live on 2026-11-10: no duel pet, and not challenged) are told to
    /// the character they are for, once each; a code the original has no text for is not told.
    #[test]
    fn pet_duel_messages_are_told() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let own = 0x795ab032;
        let mut w = World { own, ..World::default() };
        let (no_pet, not_asked) = ("00000000f0000000000000c3500009210c00000005000000000000", "00000000f000000000000000000000000000000004000000000000");
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, own + 1), data: hex(no_pet) }.frame(1));
        assert!(w.game_lines.is_empty());
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, own), data: hex(no_pet) }.frame(1));
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, own), data: hex(not_asked) }.frame(1));
        let lines: Vec<String> = w.game_lines.drain(..).map(|l| l.text).collect();
        assert!(lines.len() == 2 && lines[0] != lines[1] && lines.iter().all(|l| !l.is_empty()), "{lines:?}");
        // (an answer's code past the seven, and a result's past the three)
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, own), data: hex("00000000f000000000000000000000000000000007000000000000") }.frame(1));
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, own), data: hex("00000000f300000000000000000000000000000003000000000000") }.frame(1));
        assert!(w.game_lines.is_empty());
        // (the texts by what is known of the other: named, or not)
        assert_ne!(crate::feedback::pet_duel(0xf0, 1, Some("Other")), crate::feedback::pet_duel(0xf0, 1, None));
        assert!(crate::feedback::pet_duel(0xf8, 0, Some("Other")).is_some_and(|l| l.contains("Other")));
        assert!(crate::feedback::pet_duel(0xef, 0, Some("Other")).is_some_and(|l| l.contains("Other")));
        assert_eq!(crate::feedback::pet_duel(0xf1, 0, None), None);
    }

    /// `MAO_GAME`: the weapons in the hands add their attacks and Reload to the server's list (the two characters of the
    /// live test of 2026-11-10: a Neutrino Flash in the right hand; a Kyr'Ozch Energy Pistol and an Electrical Surge
    /// Pistol), and a weapon taken off takes its own away.
    #[test]
    fn the_weapons_in_the_hands_give_their_attacks() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let _ = ITEM_DB.set(Arc::new(mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap()));
        let entry = |slot: u32, low_id: u32| inventory::Entry { slot, flags: 0, count: 1, container: (0, 0), low_id, high_id: low_id, quality: 1, extra: 0 };
        let mut w = World { own: 7, ..World::default() };
        w.worn.push(entry(6, 0x251db));
        // (nothing before the server has listed its own)
        assert_eq!(w.special_numbers(), None);
        w.specials = Some(vec![100, 144, 142]);
        assert_eq!(w.special_numbers(), Some(vec![100, 144, 142, 148, 110]));
        // (an attack's rounds left are taken by a weapon that has rounds, not by one that takes none)
        assert_eq!((rounds_after(12, 11), rounds_after(0, 30), rounds_after(-1, 7)), (11, 30, -1));
        // (two pistols: the one with burst and fling shot is in the left hand; an item elsewhere gives nothing)
        w.worn = vec![entry(6, 0x3e2a9), entry(8, 0x3ca17), entry(3, 0x251db), entry(inventory::BACKPACK_FIRST, 0x251db)];
        assert_eq!(w.special_numbers(), Some(vec![100, 144, 142, 148, 150, 110]));
        // (the server says the left hand's takes no ammunition, and the right hand's has none of its own: Reload stays
        // for the right hand's; with both at -1 it goes)
        w.weapon_energy.insert((7, 8), -1);
        assert_eq!(w.special_numbers(), Some(vec![100, 144, 142, 148, 150, 110]));
        w.weapon_energy.insert((7, 6), -1);
        assert_eq!(w.special_numbers(), Some(vec![100, 144, 142, 148, 150]));
        // (bare hands: the server's only)
        w.worn.clear();
        assert_eq!(w.special_numbers(), Some(vec![100, 144, 142]));
        // (a blade with sneak attack and fast attack; its template has no ammunition stat and the server has told none,
        // so Reload stays. Backstab comes beside the sneak attack once the server has said so, and only then)
        w.weapon_energy.clear();
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        w.worn.push(entry(6, 0x1dae4));
        assert_eq!(w.special_numbers(), Some(vec![100, 144, 142, 146, 147, 110]));
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, 7), data: hex("00000000b500000000000000000000000000000000000000000000") }.frame(1));
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, 8), data: hex("00000000b500000000000000000000000000000000000000010000") }.frame(1));
        assert_eq!(w.special_numbers(), Some(vec![100, 144, 142, 146, 147, 110]));
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, 7), data: hex("00000000b500000000000000000000000000000000000000010000") }.frame(1));
        assert_eq!(w.special_numbers(), Some(vec![100, 144, 142, 146, 489, 147, 110]));
        // (no backstab without a sneak attack weapon)
        w.worn = vec![entry(6, 0x251db)];
        assert_eq!(w.special_numbers(), Some(vec![100, 144, 142, 148, 110]));
    }

    /// A bag taken out of the bank: its list comes before the item, while the bag is nobody's here, and is kept as a
    /// container's; once the bag is in the inventory the list is the bag's own, with no window. A container kept twice
    /// (as it was before 2026-11-28, once the bag was used) is one's own bag alone.
    #[test]
    fn a_bag_taken_out_of_the_bank_is_no_other_s_container() {
        let own = 0x7b1a0021;
        let bag = (crate::loot::BAG, 0x4d);
        let entry = |slot: u32, container: (u32, u32), low_id: u32| inventory::Entry { slot, flags: 0, count: 1, container, low_id, high_id: low_id, quality: 1, extra: 0 };
        let mut w = World { own, ..World::default() };
        w.open_loot(Loot { identity: bag, handle: 0x90, entries: vec![entry(0, (0, 0), 300)] });
        w.open_loot(Loot { identity: (0xc76a, 5), handle: 0x70, entries: vec![entry(0, (0, 0), 400)] });
        // (not the character's yet: it stays where it is)
        w.claim_own_bags();
        assert_eq!((w.loots.len(), w.bags.len()), (2, 0));
        // (the item comes into the inventory: the list is the bag's, looked into quietly; the corpse stays)
        w.worn.push(entry(inventory::BACKPACK_FIRST, bag, 100));
        (w.loot_changed, w.bags_changed) = (false, false);
        w.claim_own_bags();
        assert_eq!(w.loots.iter().map(|l| l.identity).collect::<Vec<_>>(), [(0xc76a, 5)]);
        assert_eq!(w.bags.get(&bag).map(|b| (b.handle, b.entries.len())), Some((0x90, 1)));
        assert!(w.silent_bags.contains(&bag) && w.loot_changed && w.bags_changed);
        // (again: nothing to do, nothing said to have changed)
        (w.loot_changed, w.bags_changed) = (false, false);
        w.claim_own_bags();
        assert!(!w.loot_changed && !w.bags_changed);
        // (kept twice, the bag's window up: the other copy goes, the bag's own list and its window stay as they are)
        w.silent_bags.clear();
        w.open_loot(Loot { identity: bag, handle: 0x91, entries: Vec::new() });
        (w.loot_changed, w.bags_changed) = (false, false);
        w.claim_own_bags();
        assert_eq!(w.loots.len(), 1);
        assert_eq!(w.bags.get(&bag).map(|b| (b.handle, b.entries.len())), Some((0x90, 1)));
        assert!(!w.silent_bags.contains(&bag) && w.loot_changed && !w.bags_changed);
        // (a bag that is in no inventory, one opened where it lies: a container as any other)
        let other = (crate::loot::BAG, 0x77);
        w.open_loot(Loot { identity: other, handle: 0x92, entries: Vec::new() });
        w.claim_own_bags();
        assert!(w.loots.iter().any(|l| l.identity == other) && !w.bags.contains_key(&other));
    }

    /// One's own open backpack: an item of the inventory goes into it with a `ContainerAddItem` naming the bag, and
    /// comes out with one naming the bag's handle; the shared container window's contents are left alone.
    #[test]
    fn items_go_in_and_out_of_an_own_backpack() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let own = 0x7b1a0021;
        let bag = (crate::loot::BAG, 0x4d);
        let entry = |slot: u32, container: (u32, u32), low_id: u32| inventory::Entry { slot, flags: 0, count: 1, container, low_id, high_id: low_id, quality: 1, extra: 0 };
        let mut w = World { own, ..World::default() };
        w.worn.push(entry(inventory::BACKPACK_FIRST, bag, 100));
        w.worn.push(entry(inventory::BACKPACK_FIRST + 1, (0, 0), 200));
        w.bags.insert(bag, Loot { identity: bag, handle: 0x71, entries: vec![entry(0, (0, 0), 300)] });
        w.loots = vec![Loot { identity: (0xc76a, 5), handle: 0x70, entries: vec![entry(0, (0, 0), 400)] }];
        // (`(0x68, 0x41)` into the bag `(0xc749, 0x4d)`: the item takes the bag's first free place)
        w.add(&Message { kind: CONTAINER_ADD_ITEM, identity: (0xc350, own), data: hex("0000000068000000410000c7490000004d00000000") }.frame(1));
        assert_eq!(w.bags[&bag].entries.iter().map(|e| (e.slot, e.low_id)).collect::<Vec<_>>(), [(0, 300), (1, 200)]);
        assert!(w.worn.len() == 1 && w.bags_changed);
        // (`(0x6b, 0x71 << 16 | 0)`: the bag's item at place 0 comes into the inventory's first free place)
        w.bags_changed = false;
        w.add(&Message { kind: CONTAINER_ADD_ITEM, identity: (0xc350, own), data: hex("000000006b007100000000c3507b1a00210000006f") }.frame(1));
        assert_eq!(w.bags[&bag].entries.iter().map(|e| e.low_id).collect::<Vec<_>>(), [200]);
        assert_eq!(w.worn.last().map(|e| (e.slot, e.low_id)), Some((inventory::BACKPACK_FIRST + 1, 300)));
        assert!(w.bags_changed && w.loots.first().is_some_and(|l| l.entries.len() == 1));
        // (an item taken out of one's own bag is not new for the bag rules; one taken from a corpse is)
        assert!(w.arrivals.is_empty());
        w.add(&Message { kind: CONTAINER_ADD_ITEM, identity: (0xc350, own), data: hex("000000006b007000000000c3507b1a00210000006f") }.frame(1));
        assert_eq!(w.worn.last().map(|e| (e.slot, e.low_id)), Some((inventory::BACKPACK_FIRST + 2, 400)));
        assert_eq!(w.arrivals, [inventory::BACKPACK_FIRST + 2]);
    }

    /// One's own items in a trade with a player, as the live trades of 2026-12-25 went (a Screwdriver at 0x5a and
    /// Cluster Bullets at 0x4a): put in, an item leaves the inventory for the first free slot of the trade's;
    /// taken out, it comes back to the first free place, which need not be its old one; a declined trade gives the rest
    /// back in the slots' order (the two had exchanged their places at the next login); a trade that went through
    /// gives nothing back, and the partner's items come to the first free places without being counted as new.
    #[test]
    fn a_trades_items_leave_and_come_back_by_the_first_free_place() {
        let entry = |slot: u32, low_id: u32| inventory::Entry { slot, flags: 0, count: 1, container: (0, 0), low_id, high_id: low_id, quality: 10, extra: 0 };
        let places = |w: &World| {
            let mut all = w.worn.iter().map(|e| (e.slot, e.low_id)).collect::<Vec<_>>();
            all.sort();
            all
        };
        let (driver, bullets, other) = (0x24d8a, 0x26ce7, 7);
        let mut w = World::default();
        w.worn = (0x40..0x4a).map(|s| entry(s, other)).chain([entry(0x4a, bullets), entry(0x5a, driver)]).collect();
        // (the Screwdriver, the Bullets, the Screwdriver out again: it lands where the Bullets were)
        assert_eq!((w.trade_item_in(0x5a).0, w.trade_item_in(0x4a).0), (0, 1));
        assert_eq!(w.worn.len(), 10);
        assert!(w.trade_item_out(0) && !w.trade_item_out(0) && !w.trade_item_out(7));
        assert_eq!(places(&w)[10], (0x4a, driver));
        // (in again from there into the freed slot; a place that holds nothing still takes a slot, as the server's does)
        assert_eq!((w.trade_item_in(0x4a).0, w.trade_item_in(0x55)), (0, (2, None)));
        // (declined: slot 0 first)
        w.trade_items_back();
        assert_eq!(places(&w)[10..], [(0x4a, driver), (0x4b, bullets)]);
        assert_eq!(w.inventory.as_ref().map(Vec::len), Some(12));
        // (gone through: one's own are the partner's, theirs come, a backpack as one)
        w.trade_item_in(0x4b);
        w.trade_items_gone();
        w.trade_items_back();
        assert_eq!(w.worn.len(), 11);
        w.trade_items_come(vec![crate::shop::TheirItem { ids: (0xa67c, 0xa67c, 1), count: 3, container: None }, crate::shop::TheirItem { ids: (0x48811, 0x48811, 1), count: 1, container: Some(0x0bc0661c) }]);
        assert_eq!(places(&w)[11..], [(0x4b, 0xa67c), (0x4c, 0x48811)]);
        assert!(w.worn.iter().any(|e| e.slot == 0x4c && e.is_bag() && e.container.1 == 0x0bc0661c) && w.worn.iter().any(|e| e.slot == 0x4b && e.count == 3));
        assert!(w.arrivals.is_empty());
    }

    /// An item of one own backpack let go on another: the server's `ContainerAddItem` names the item by its bag's
    /// handle and place and the other bag as the target, and the item goes from the one's list into the other's first
    /// free place; the inventory is left as it was. Asked only for an item that is in the bag of that handle, and of
    /// another backpack whose list is here.
    #[test]
    fn an_item_goes_from_one_own_backpack_into_another() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let own = 0x7b1a0021;
        let (bag, other) = ((crate::loot::BAG, 0x4d), (crate::loot::BAG, 0x4e));
        let entry = |slot: u32, container: (u32, u32), low_id: u32| inventory::Entry { slot, flags: 0, count: 1, container, low_id, high_id: low_id, quality: 1, extra: 0 };
        let mut w = World { own, ..World::default() };
        w.worn.push(entry(inventory::BACKPACK_FIRST, bag, 100));
        w.worn.push(entry(inventory::BACKPACK_FIRST + 1, other, 101));
        w.bags.insert(bag, Loot { identity: bag, handle: 0x71, entries: vec![entry(0, (0, 0), 300), entry(1, (0, 0), 301)] });
        w.bags.insert(other, Loot { identity: other, handle: 0x72, entries: vec![entry(0, (0, 0), 400), entry(2, (0, 0), 402)] });
        assert!(w.may_cross(0x71, 1, other));
        assert!(!w.may_cross(0x71, 5, other), "no item at that place");
        assert!(!w.may_cross(0x71, 1, bag), "its own bag");
        assert!(!w.may_cross(0x71, 1, (crate::loot::BAG, 0x4f)), "a bag whose list is not here");
        assert!(!w.may_cross(0x73, 1, other), "no bag of that handle");
        // (`(0x6b, 0x71 << 16 | 1)` into the bag `(0xc749, 0x4e)`)
        w.add(&Message { kind: CONTAINER_ADD_ITEM, identity: (0xc350, own), data: hex("000000006b007100010000c7490000004e00000000") }.frame(1));
        assert_eq!(w.bags[&bag].entries.iter().map(|e| (e.slot, e.low_id)).collect::<Vec<_>>(), [(0, 300)]);
        assert_eq!(w.bags[&other].entries.iter().map(|e| (e.slot, e.low_id)).collect::<Vec<_>>(), [(0, 400), (2, 402), (1, 301)]);
        assert!(w.worn.len() == 2 && w.bags_changed && w.arrivals.is_empty());
    }

    /// The raid's answers for one's own character are said in the chat: the raid made (type 0) and the lock list
    /// (type 1; none here); another character's, and a type the client does not act on, say nothing.
    /// A mission's item (the Arete capture of 2026-10-30, lines 28144-28145, "Plant a Bug"): `SimpleItemFullUpdate` of a
    /// `0xc73d` item owned by the character and standing nowhere (template 0x48379), then `ContainerAddItem` from the
    /// overflow's place 0: the item is in the backpack. Until 2026-11-18 it never came.
    #[test]
    fn a_mission_item_given_comes_into_the_inventory() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let own = 0x7b1a0021;
        let mut w = World { own, ..World::default() };
        w.add(&Message { kind: 0x3b11256f, identity: (0xc73d, 0x58dd9b4a), data: hex("000000000b0000c3507b1a00210020da15000f424f00000000716f00001f88000000000c0000210000001700048379000002bd00000001000002be00048379000002bf000483790000019c00000001000001eb0000000100000000") }.frame(1));
        assert_eq!(w.overflow.iter().map(|e| (e.slot, e.low_id)).collect::<Vec<_>>(), [(0, 0x48379)]);
        w.add(&Message { kind: CONTAINER_ADD_ITEM, identity: (0xc350, own), data: hex("000000006e000000000000006e7b1a00210000006f") }.frame(1));
        assert!(w.overflow.is_empty());
        assert!(w.worn.iter().any(|e| e.low_id == 0x48379 && e.slot >= inventory::BACKPACK_FIRST));
        // (another's item, or one standing in the world, is not the character's)
        let mut w = World { own: 5, ..World::default() };
        w.add(&Message { kind: 0x3b11256f, identity: (0xc73d, 0x58dd9b4a), data: hex("000000000b0000c3507b1a00210020da15000f424f00000000716f00001f88000000000c0000210000001700048379000002bd00000001000002be00048379000002bf000483790000019c00000001000001eb0000000100000000") }.frame(1));
        assert!(w.overflow.is_empty());
    }

    #[test]
    fn the_raids_answers_are_said() {
        let mut w = World { own: 7, ..World::default() };
        let said = |w: &mut World| std::mem::take(&mut w.game_lines).len();
        // (the raid made, type 0, also gives the team its place: that is in `the_team_follows_the_server`, which
        // has the team's state to itself)
        w.add(&Message { kind: n3::RAID_ANSWER, identity: (0xc350, 7), data: vec![0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 0] }.frame(1));
        assert_eq!(said(&mut w), 1);
        w.add(&Message { kind: n3::RAID_ANSWER, identity: (0xc350, 9), data: vec![0, 0, 0] }.frame(1));
        w.add(&Message { kind: n3::RAID_ANSWER, identity: (0xc350, 7), data: vec![0, 0, 2] }.frame(1));
        assert_eq!(said(&mut w), 0);
    }

    /// The item timer starts with the server's answer that allows the use, not with the click: the use command back
    /// in state 1 for one's own character. A refusal (state 2), one's own request as sent (lead byte 1), another
    /// character's answer and an item not in the inventory start none. (Without the item's template its times are
    /// not known, which makes a use on something a timer and a plain use none; `MAO_GAME`: the Arete capture's stim
    /// of one second, used plainly, is a timer too.)
    #[test]
    fn the_item_timer_starts_with_the_servers_answer() {
        let own = 0x7b1a0021;
        let answer = |lead: u8, state: u32, action: u32, place: u32| {
            let mut data = vec![lead];
            for word in [state, 0x16, action, 0, 0xc350, own, 0x68, place] {
                data.extend_from_slice(&word.to_be_bytes());
            }
            data
        };
        let entry = |slot: u32, low_id: u32| inventory::Entry { slot, flags: 0, count: 1, container: (0, 0), low_id, high_id: low_id, quality: 1, extra: 0 };
        let mut w = World { own, ..World::default() };
        w.worn.push(entry(0x48, 1));
        let has = |w: &World| w.timers.has(crate::timers::ITEM);
        w.add(&Message { kind: 0x52526858, identity: (0xc350, own), data: answer(0, 2, 5, 0x48) }.frame(1));
        w.add(&Message { kind: 0x52526858, identity: (0xc350, own), data: answer(1, 0, 5, 0x48) }.frame(1));
        w.add(&Message { kind: 0x52526858, identity: (0xc350, 9), data: answer(0, 1, 5, 0x48) }.frame(1));
        w.add(&Message { kind: 0x52526858, identity: (0xc350, own), data: answer(0, 1, 5, 0x49) }.frame(1));
        w.add(&Message { kind: 0x52526858, identity: (0xc350, own), data: answer(0, 1, 3, 0x48) }.frame(1));
        assert!(!has(&w));
        w.add(&Message { kind: 0x52526858, identity: (0xc350, own), data: answer(0, 1, 5, 0x48) }.frame(1));
        assert!(has(&w));
        // (the capture's own answer, #9072 of the Arete Landing one, is what `answer` builds)
        assert_eq!(answer(0, 1, 3, 0x48).iter().map(|b| format!("{b:02x}")).collect::<String>(), "00000000010000001600000003000000000000c3507b1a00210000006800000048");
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = Arc::new(mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap());
        let _ = ITEM_DB.set(db);
        let mut w = World { own, ..World::default() };
        w.worn.push(entry(0x48, 297044));
        w.add(&Message { kind: 0x52526858, identity: (0xc350, own), data: answer(0, 1, 3, 0x48) }.frame(1));
        assert!(has(&w));
    }

    /// An item of a container is named for its delete by its own identity, only while it is still that item there;
    /// and it goes when the server answers (the Arete capture's own answer for a backpack of handle 0x82: place 9).
    #[test]
    fn a_containers_item_is_deleted_by_the_servers_word() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let own = 0x4bc82;
        let entry = |slot: u32, low_id: u32| inventory::Entry { slot, flags: 0, count: 1, container: (0, 0), low_id, high_id: low_id, quality: 1, extra: 0 };
        let mut w = World { own, ..World::default() };
        let bag = (crate::loot::BAG, 0x4d);
        w.bags.insert(bag, Loot { identity: bag, handle: 0x82, entries: vec![entry(9, 0x35488), entry(2, 7)] });
        assert_eq!(w.delete_target(0x82, 9, 0x35488, 0x35488), Some((0x6b, 0x82 << 16 | 9)));
        // (another item there by now, another handle, a place that is empty: nothing)
        assert_eq!((w.delete_target(0x82, 9, 7, 7), w.delete_target(0x83, 9, 0x35488, 0x35488), w.delete_target(0x82, 5, 7, 7)), (None, None, None));
        // (the bank's, the overflow's, a corpse's; not the organization's contract)
        for (kind, handle, wanted) in [(crate::loot::BANK, 0, Some((0x69, 3))), (crate::loot::OVERFLOW, crate::loot::OVERFLOW, Some((0x6e, 3))), (crate::loot::CORPSE, 0x70, Some((0x6b, 0x70 << 16 | 3))), (crate::loot::ORGANIZATION, 0x71, None)] {
            w.loots = vec![Loot { identity: (kind, 5), handle, entries: vec![entry(3, 11)] }];
            assert_eq!(w.delete_target(handle, 3, 11, 11), wanted, "{kind:#x}");
        }
        // (nothing is taken out until the server says so: its answer, the same action and target)
        w.loots = vec![Loot { identity: (crate::loot::CORPSE, 5), handle: 0x70, entries: vec![entry(9, 1)] }];
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, own), data: hex("0000000070000000000000006b0082000900000000000000000000") }.frame(1));
        assert_eq!(w.bags[&bag].entries.iter().map(|e| e.slot).collect::<Vec<_>>(), [2]);
        assert!(w.bags_changed && !w.loot_changed && w.loots.first().is_some_and(|l| l.entries.len() == 1));
        // (a corpse's item by its handle; the bank's by its place)
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, own), data: hex("0000000070000000000000006b0070000900000000000000000000") }.frame(1));
        assert!(w.loot_changed && w.loots.first().is_some_and(|l| l.entries.is_empty()));
        w.loots = vec![Loot { identity: (crate::loot::BANK, 5), handle: 0, entries: vec![entry(3, 11), entry(4, 12)] }];
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, own), data: hex("000000007000000000000000690000000300000000000000000000") }.frame(1));
        assert_eq!(w.loots.first().map(|l| l.entries.iter().map(|e| e.slot).collect::<Vec<_>>()), Some(vec![4]));
    }

    /// A pet's name: the server's name change renames it here and, for a pet of one's own with a place, keeps the
    /// name for that place; a pet of that kind that comes later with another name is asked to take the kept one
    /// (the capture's Ravening M-60 as announced: `PetType` 12, place 2). A pet without a place is never renamed,
    /// nor one that has the name already, nor any with the setting off. The pets a typed rename is for.
    #[test]
    fn a_pets_name_is_kept_and_given_back() {
        let own = 0x77bb01;
        let mut w = World { own, ..World::default() };
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let base = Message { kind: n3::ENTITY_INFO, identity: (0xc350, 1), data: hex("003a04206aca0000021c43f5f0c7410028f643dc31c6000000003f38bec4000000003f31371600000741094d6f7068696e673400001812410001000100000f7e00000000") }.entity_info().unwrap();
        let info = |name: &str, pet_type: u16| n3::EntityInfo { name: name.to_string(), family: Some(0x5f), pet_type: Some(pet_type), ..base.clone() };
        let (first, second, plain) = ((0xc350, 0x501), (0xc350, 0x502), (0xc350, 0x503));
        for (pet, name, kind) in [(first, "Ravening M-60", 12), (second, "Ravening M-60", 12), (plain, "A thing", 0)] {
            w.infos.insert(pet.1, info(name, kind));
            w.names.insert(pet.1, (name.to_string(), false));
        }
        w.pets.insert(1, first);
        let rename = |id: u32, name: &str| {
            let mut data = vec![0u8, 0, 0, 0, 3, 1];
            data.extend_from_slice(&(name.len() as u32).to_be_bytes());
            data.extend_from_slice(name.as_bytes());
            data.extend_from_slice(&[0; 12]);
            Message { kind: 0x734e5a7b, identity: (0xc350, id), data }.frame(1)
        };
        // (another's creature renamed: the name changes, nothing is kept)
        w.add(&rename(plain.1, "A/thing"));
        assert_eq!((w.names[&plain.1].0.as_str(), crate::pets::remembered(own, 0)), ("AXthing", None));
        // (one's own pet renamed: kept for its place)
        w.add(&rename(first.1, "Rex"));
        assert_eq!((w.names[&first.1].0.as_str(), w.infos[&first.1].name.as_str(), crate::pets::remembered(own, 2).as_deref()), ("Rex", "Rex", Some("Rex")));
        // (a pet of that kind comes with its own name: the kept one is asked for; the one that has it: nothing)
        let _ = crate::pets::take_commands();
        w.rename_remembered(second);
        w.rename_remembered(first);
        w.rename_remembered(plain);
        assert_eq!(crate::pets::take_commands().into_iter().filter(|c| [first, second, plain].contains(&c.0)).collect::<Vec<_>>(), [(second, 15, "Rex".to_string())]);
        // (the pets a typed `/pet` line is for, FUN_100542ad: none named, every pet but for a rename the target; `all`
        // first, every pet; else those named, the ones not found left out, and nothing when none is found)
        w.types.insert(0x999, 0xc350);
        assert_eq!(w.pets_named(&[], Some(0x999), 15), Some(vec![(0xc350, 0x999)]));
        assert_eq!(w.pets_named(&[], Some(0x999), 7), Some(vec![]));
        assert_eq!(w.pets_named(&["ALL".to_string()], Some(0x999), 15), Some(vec![]));
        assert_eq!(w.pets_named(&["rex".to_string()], None, 7), Some(vec![first]));
        assert_eq!(w.pets_named(&["rex".to_string(), "nobody".to_string()], None, 7), Some(vec![first]));
        assert_eq!(w.pets_named(&["nobody".to_string()], None, 7), None);
        // (a service tower is told so: its `PetType` 15)
        assert!(!w.pet_is_tower(first.1));
    }

    /// The character counts its pets itself in stat 458 (`NPCNumPets`), which shows the control center's Pets menu
    /// (`s:npcnumpets!=0`): a pet added, the same one told again, a second, one taken away, the last gone.
    #[test]
    fn the_pets_are_counted_in_their_stat() {
        let own = 0x77bb02;
        let mut w = World { own, ..World::default() };
        let change = |kind: u32, pet: u32| {
            let mut data = vec![0u8];
            data.extend_from_slice(&0xc350u32.to_be_bytes());
            data.extend_from_slice(&pet.to_be_bytes());
            Message { kind, identity: (0xc350, own), data }.frame(1)
        };
        let (add, remove) = (0x194e4f76, 0x58742a0f);
        let mut counts = Vec::new();
        for (kind, pet) in [(add, 0x601), (add, 0x601), (add, 0x602), (remove, 0x601), (remove, 0x602)] {
            w.stats_changed = false;
            w.add(&change(kind, pet));
            counts.push((w.stats.get(&458).copied(), w.stats_changed));
        }
        assert_eq!(counts, [(Some(1), true), (Some(1), false), (Some(2), true), (Some(1), true), (Some(0), true)]);
        // (the menu's criteria, as the control center asks it)
        let store = crate::gui::dvalue::Store::default();
        assert!(!store.criteria("s:npcnumpets!=0", &w.stats, &|_| None));
        w.add(&change(add, 0x603));
        assert!(store.criteria("s:npcnumpets!=0", &w.stats, &|_| None));
    }

    /// One's own death is told by whichever message carries its reason. The Arete capture's own death came by a
    /// nano program: `HealthDamage` with the reason 5 (the capture's bytes), which was told nothing until
    /// 2026-11-18. A shield's hit with 3, a special attack's with 4 for its target, and the server's action 0x99
    /// (this client's log: reason 4) tell theirs; a hit with no reason tells none, and another character's death
    /// only empties its health.
    #[test]
    fn a_death_is_told_by_the_message_that_carries_its_reason() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let (own, other) = (0x7b1a0021u32, 0x7b1abb35u32);
        let mut w = World { own, ..World::default() };
        w.stats.insert(27, 80);
        w.health.insert(other, (50, 100));
        let told = |w: &mut World, reason: i64| {
            let line = crate::feedback::death(reason).unwrap();
            let told = std::mem::take(&mut w.game_lines).iter().filter(|l| l.text == line).count();
            (told, w.stats[&27])
        };
        // (the capture's `HealthDamage`: health 0, reason 5, from the tutorial's creature)
        w.add(&Message { kind: 0x3710256c, identity: (0xc350, own), data: hex("0000000000fffeac760000005b000000050000c3507b0828a000000000") }.frame(1));
        assert_eq!(told(&mut w, 5), (1, 0));
        // (a shield's hit with the reason 3, on one's own)
        w.stats = [(27, 80)].into_iter().collect();
        w.add(&Message { kind: 0x25192476, identity: (0xc350, own), data: hex("00000000ad0000c3507b0828a000000003") }.frame(1));
        assert_eq!(told(&mut w, 3), (1, 0));
        // (a special attack's with 4, for its target: another character's health goes, nothing is told; one's own is told)
        w.stats = [(27, 80)].into_iter().collect();
        w.add(&Message { kind: 0x754f1115, identity: (0xc350, own), data: hex("000000000600000040ffffffff0000c3507b1abb350000009400000004") }.frame(1));
        assert_eq!((told(&mut w, 4), w.health[&other].0, w.last_hp[&other]), ((0, 80), 0, 0));
        w.add(&Message { kind: 0x754f1115, identity: (0xc350, other), data: hex("000000000600000040ffffffff0000c3507b1a00210000009400000004") }.frame(1));
        assert_eq!(told(&mut w, 4), (1, 0));
        // (the server's 0x99 with the reason 4, as this client's log has it; and hits with no reason, which tell none)
        w.stats = [(27, 80)].into_iter().collect();
        w.add(&Message { kind: 0x25192476, identity: (0xc350, own), data: hex("00000000050000c3507b0828a000000000") }.frame(1));
        assert_eq!(told(&mut w, 3), (0, 75));
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, own), data: hex("000000009900000000000000000000000000000000000000040000") }.frame(1));
        assert_eq!(told(&mut w, 4), (1, 0));
        // (`ResurrectIIR_t`, which no capture has: health and nano; from level 15 the shock's line)
        w.stats.insert(54, 20);
        w.dead.insert(other, (500, Instant::now()));
        w.add(&Message { kind: 0x445f2a0b, identity: (0xc350, own), data: hex("00000000350000000c") }.frame(1));
        w.add(&Message { kind: 0x445f2a0b, identity: (0xc350, other), data: hex("00000000280000000a") }.frame(1));
        assert_eq!((w.stats[&27], w.stats[&214], w.game_lines.len(), w.health[&other].0, w.dead.contains_key(&other)), (0x35, 0xc, 1, 0x28, false));
    }

    /// A program runs on a character from the server's `CharacterAction` 0x62 for it to its `Buff` (the captures'
    /// own bytes: a fifteen-second program on the capture's character, taken off 15.07 s later; another player's
    /// fifty-second one, whose `Buff` came just before the 0x62 of its re-cast). The time is hundredths of a second.
    /// One's own joins the running list whoever cast it, and leaves it at the `Buff`; a `Buff` for a program that
    /// is not running does nothing. `MAO_GAME`: a polymorph's body goes with its program.
    #[test]
    fn a_program_runs_from_its_start_to_its_buff() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let (own, other) = (0x4bc80, 0x70cbbed0);
        let mut w = World { own, ..World::default() };
        let action = |id: u32, bytes: &str| Message { kind: 0x5e477770, identity: (0xc350, id), data: hex(bytes) }.frame(1);
        let buff = |id: u32, bytes: &str| Message { kind: 0x39343c68, identity: (0xc350, id), data: hex(bytes) }.frame(1);
        let on = |w: &World, id: u32| w.nanos_on(id).iter().map(|n| (n.0, n.1)).collect::<Vec<_>>();
        // (another player's: the `Buff` of the old one first, which is nothing here, then the start)
        w.add(&buff(other, "00000070cbbed000040505"));
        assert!(on(&w, other).is_empty());
        w.add(&action(other, "0000000062000000000000cf1b0004050570cbbed0000013880000"));
        assert_eq!(on(&w, other), [(0x40505, Some(50_000))]);
        // (a second program, cast on him by the capture's character; then the first is taken off)
        w.add(&action(other, "0000000062000000000000cf1b0002682f0004bc80000005dc0000"));
        w.add(&buff(other, "00000070cbbed000040505"));
        assert_eq!(on(&w, other), [(0x2682f, Some(15_000))]);
        assert!(w.nanos.is_empty());
        w.add(&buff(other, "0000000004bc800002682f"));
        assert!(on(&w, other).is_empty() && w.others_nanos.is_empty());
        // (one's own, as the capture has it; and one another player cast on one's own character, which joins too)
        w.add(&action(own, "0000000062000000000000cf1b0002682f0004bc80000005dc0000"));
        w.add(&action(own, "0000000062000000000000cf1b0004050570cbbed0000013880000"));
        // (the first one's time is told less what went by before the second came: with the database open, as another test may
        // have it, reading the second program takes a few milliseconds)
        let times = on(&w, own);
        assert_eq!((w.nanos.clone(), times[1]), (vec![0x2682f, 0x40505], (0x40505, Some(50_000))));
        assert!(times[0].0 == 0x2682f && times[0].1.is_some_and(|ms| (14_900..=15_000).contains(&ms)), "{times:?}");
        w.mods_dirty = false;
        w.add(&buff(own, "0000000004bc800002682f"));
        assert_eq!((w.nanos.clone(), w.mods_dirty), (vec![0x40505], true));
        // (gone, `Despawn`: nothing of the other's programs is kept)
        w.add(&action(other, "0000000062000000000000cf1b0004050570cbbed0000013880000"));
        w.add(&Message { kind: 0x36510078, identity: (0xc350, other), data: vec![1] }.frame(1));
        assert!(w.others_nanos.is_empty());
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = Arc::new(mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap());
        let _ = ITEM_DB.set(db);
        // (announced as a leet, template 17655: the body goes when the leet's program, 268697, is taken off, and not
        // when another program is)
        w.crafts.insert(other, (17655, 90));
        w.add(&buff(other, "00000070cbbed000040505"));
        assert_eq!(w.crafts.get(&other), Some(&(17655, 90)));
        w.add(&buff(other, "00000070cbbed000041999"));
        assert_eq!(w.crafts.get(&other), None);
    }

    /// The capture of a player who puts a Yalmaha XL on in view (`arete-20261031-0842`, his messages in order): he
    /// is announced on foot; the server's `TemplateAction` 6 names the item, and the client runs its wear list
    /// (`MAO_GAME`): the craft's body at 20, flying; he goes out of range and is announced again on the craft,
    /// flying, with the scale he had kept. Taking it off (made up: no capture has it) makes him a person again at
    /// that scale, on the ground. One flying on his own body has no craft; one announced sitting is on the ground.
    #[test]
    fn another_players_craft_and_flight_are_known() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        const ON_FOOT: &str = "003a00004ac80000028f4546e9cb420fa8f5445c0f25000000003f4af648000000003f1c05420000064909414141414141414100001812410001000100000eb400000000002d017901aa017401a7017b01897b095400000000000064007f010000002a00000000000000008000000003010001000100010001000000030000000000000000000000000000000000009d3a9f0000";
        const ON_A_CRAFT: &str = "003a00806aca0000028f454894914268d19f44689747beacef5bbd42df88bc8c105a3f709b780000064909414141414141414100201812410001000100000eb400000000002d017901aa017401a7017b01897b0954000001848e0014007f010000002abf620ead40e6f300410b328807020101000100010001000000033f80000000000000000000000000000000009d3a01d9640000";
        const FLYING: &str = "003a04006aca0000021c43faac204128f670440c117200000000bf7df8dd000000003e00a22c0000066908414141414141410020181241100001ff000046bc02a68eec0126040103ed045004c9045204d300001280000e4f4f4f4f4f4f4f4f4f4f4f4f4f4fdc105e0000000000006e0075000000002a80000000000000008000000007010001000100010001000000030000000000000000000000000000000000009cff06be0000";
        let (own, rider, flyer) = (7, 0x21, 0x22);
        let mut w = World { own, ..World::default() };
        let announce = |w: &mut World, id: u32, bytes: &str| w.add(&Message { kind: n3::ENTITY_INFO, identity: (0xc350, id), data: hex(bytes) }.frame(1));
        let state = |w: &World, id: u32| (w.crafts.get(&id).copied(), w.flies(id), w.others_scale(id));
        announce(&mut w, rider, ON_FOOT);
        assert_eq!(state(&w, rider), (None, false, 100.0));
        // (announced on the craft: the body and its scale, flying; the person's own scale, where it is drawn, 100)
        announce(&mut w, rider, ON_A_CRAFT);
        assert_eq!(state(&w, rider), (Some((99470, 20)), true, 100.0));
        // (gone, `Despawn`: nothing of it is kept)
        w.add(&Message { kind: 0x36510078, identity: (0xc350, rider), data: vec![1] }.frame(1));
        assert_eq!(state(&w, rider), (None, false, 100.0));
        // (announced on foot again after having been on the craft: a person)
        announce(&mut w, rider, ON_A_CRAFT);
        announce(&mut w, rider, ON_FOOT);
        assert_eq!(state(&w, rider), (None, false, 100.0));
        // (flying on his own body, at his own scale; one's own update changes nothing of one's own)
        announce(&mut w, flyer, FLYING);
        assert_eq!(state(&w, flyer), (None, true, 110.0));
        announce(&mut w, own, ON_A_CRAFT);
        assert_eq!((w.crafts.get(&own), w.flying.contains(&own)), (None, false));
        // (a zone: the others' bodies are forgotten with them; kept here is only what the game loop keeps)
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = Arc::new(mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap());
        let _ = ITEM_DB.set(db);
        // (the capture's own message: items 117322 / 96088 at quality 34, one, action 6, place (0x65, 1))
        let worn = |action: u32, place: u32| Message { kind: TEMPLATE_ACTION, identity: (0xc350, rider), data: hex(&format!("000001ca4a00017758000000220000000100000{action:03x}00000065{place:08x}0000000000000000")) }.frame(1);
        assert_eq!(worn(6, 1).body.len(), Message { kind: TEMPLATE_ACTION, identity: (0xc350, rider), data: hex("000001ca4a0001775800000022000000010000000600000065000000010000000000000000") }.frame(1).body.len());
        w.add(&worn(6, 1));
        assert_eq!(state(&w, rider), (Some((99470, 20)), true, 100.0));
        // (a social place's item does nothing; another item taken off does nothing; the craft taken off ends both)
        w.add(&worn(7, 0x31));
        assert_eq!(state(&w, rider), (Some((99470, 20)), true, 100.0));
        w.add(&worn(7, 1));
        assert_eq!(state(&w, rider), (None, false, 100.0));
        // (one announced on the craft who takes it off in view is a person at the scale the update kept)
        announce(&mut w, rider, ON_A_CRAFT);
        w.add(&worn(7, 1));
        assert_eq!((state(&w, rider), w.infos[&rider].monster, w.infos[&rider].scale), ((None, false, 100.0), Some(0), Some(100)));
        // (and one who has a body already, a polymorph's, keeps it when a craft is put on: FUN_100a7aa2)
        w.crafts.insert(flyer, (17655, 90));
        w.add(&Message { kind: TEMPLATE_ACTION, identity: (0xc350, flyer), data: hex("000001ca4a0001775800000022000000010000000600000065000000010000000000000000") }.frame(1));
        assert_eq!(w.crafts.get(&flyer), Some(&(17655, 90)));
    }

    /// Another player is drawn at the scale its full update gives (the capture's own: 110, and one in a Yalmaha,
    /// whose 20 is the craft's and leaves the person at 100); one never announced at 100.
    #[test]
    fn another_player_has_the_scale_it_was_announced_with() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let mut w = World { own: 7, ..World::default() };
        w.add(&Message { kind: n3::ENTITY_INFO, identity: (0xc350, 21), data: hex("003a00204ac80020da154561917f42510f5b4444583a00000000bf70e0f5000000003ead5c330000058809414141414141414100001812410001000100000014000000000005000f0006000a00030003000301003c0000000000006e001f000000002a80") }.frame(1));
        w.add(&Message { kind: n3::ENTITY_INFO, identity: (0xc350, 734), data: hex("003a00a06ac80000028f4549f000421000004464c00000000000bf536d47000000003f10579d0000064a0b414141414141414141410020181241000100010000074e0000000000050190018000fd0156016800ff700856000001848e0014003b010000002a80") }.frame(1));
        assert_eq!((w.others_scale(21), w.others_scale(734), w.others_scale(99)), (110.0, 100.0, 100.0));
        w.infos.get_mut(&21).unwrap().scale = Some(3);
        assert_eq!(w.others_scale(21), 20.0);
    }

    /// Stacks inside a bag of one's own: a split is made in the bag's list at once (the new stack at the bag's first
    /// free place, from 0), and the server's `JoinItems` answer, naming both as `(0x6b, handle << 16 | place)`, puts
    /// one stack into the other. Another bag's handle, or an inventory identity, leaves the bag alone.
    #[test]
    fn stacks_split_and_join_inside_a_bag() {
        let own = 0x7b1a0021;
        let bag = (crate::loot::BAG, 0x4d);
        let entry = |slot: u32, count: u16| inventory::Entry { slot, flags: 0, count, container: (0, 0), low_id: 300, high_id: 300, quality: 1, extra: 0 };
        let mut w = World { own, ..World::default() };
        w.bags.insert(bag, Loot { identity: bag, handle: 0x71, entries: vec![entry(0, 10), entry(2, 5)] });
        assert_eq!(w.split_in_bag(0x72, 0, 3), None);
        assert!(!w.bags_changed);
        assert_eq!(w.split_in_bag(0x71, 0, 3), Some(1));
        assert!(std::mem::take(&mut w.bags_changed));
        assert_eq!(w.bags[&bag].entries.iter().map(|e| (e.slot, e.count)).collect::<Vec<_>>(), [(0, 7), (2, 5), (1, 3)]);
        // (the whole stack is not split off)
        assert_eq!(w.split_in_bag(0x71, 1, 3), None);
        let join = |onto: (u32, u32), held: (u32, u32)| Message::parse(&n3::join_items(own, onto, held)).unwrap();
        w.add(&join((0x6b, 0x72 << 16 | 2), (0x6b, 0x72 << 16 | 1)).frame(1));
        w.add(&join((0x68, 2), (0x68, 1)).frame(1));
        assert!(!w.bags_changed && w.bags[&bag].entries.len() == 3);
        // (the three at place 1 go into the five at place 2)
        w.add(&join((0x6b, 0x71 << 16 | 2), (0x6b, 0x71 << 16 | 1)).frame(1));
        assert!(w.bags_changed);
        assert_eq!(w.bags[&bag].entries.iter().map(|e| (e.slot, e.count)).collect::<Vec<_>>(), [(0, 7), (2, 8)]);
    }

    /// The user's log of 2026-12-16, a backpack bought in the basic shop: between the purchase's echo and its Complete the
    /// server sends no `AddTemplate`, only the new container's list with nothing in it. It takes the first free place, as
    /// the server had it (0x4f and, for the next one, 0x57). An ordinary item still comes by its `AddTemplate`.
    #[test]
    fn a_bought_backpack_comes_into_the_inventory() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let own = 0x4bc80;
        let bag = (0x183e6, 0x183e6, 1);
        let entry = |slot: u32| inventory::Entry { slot, flags: 0, count: 1, container: (0, 0), low_id: 1, high_id: 1, quality: 1, extra: 0 };
        let full = || (0x40..0x5e).filter(|s| ![0x4f, 0x57, 0x58].contains(s)).map(entry).collect::<Vec<_>>();
        let list = |id: u32| Message { kind: INVENTORY_UPDATE, identity: (0xc350, own), data: hex(&format!("010000001500000003000003f10000c749{id:08x}0000007000000000")) }.frame(1);
        let bags = |w: &World| w.worn.iter().filter(|e| e.is_bag()).map(|e| (e.slot, e.container.1, (e.low_id, e.high_id, e.quality))).collect::<Vec<_>>();
        let mut w = World { own, worn: full(), ..World::default() };
        // (no shop open: an empty chest in the world, which opens its window and gives nothing)
        w.add(&list(0xbbf361e));
        assert!(bags(&w).is_empty() && w.inventory.is_none() && w.loots.len() == 1);
        w.loots.clear();
        w.buying = Some(vec![bag]);
        w.add(&list(0xbc70d0e));
        assert_eq!(bags(&w), [(0x4f, 0xbc70d0e, bag)]);
        assert!(w.inventory.is_some() && w.loots.is_empty() && w.bags.is_empty());
        assert_eq!(w.buying, Some(vec![]));
        // (the same list again, as a use of the bag sends it: its window, and no second bag)
        w.add(&list(0xbc70d0e));
        assert!(bags(&w).len() == 1 && w.bags.contains_key(&(0xc749, 0xbc70d0e)));
        // (bought with an ordinary item, the item's `AddTemplate` first: each in the place the server gives it)
        w.buying = Some(vec![bag, (0x15702, 0x15702, 1)]);
        w.add(&Message { kind: ADD_TEMPLATE, identity: (0xc350, own), data: hex("0000015702000157020000000100000001") }.frame(1));
        w.add(&list(0xbc70d0f));
        assert_eq!(w.worn.iter().find(|e| e.low_id == 0x15702).map(|e| e.slot), Some(0x57));
        assert_eq!(bags(&w)[1], (0x58, 0xbc70d0f, bag));
        // (two kinds still to come: which one it is the backpack's announcement says; without one nothing is guessed)
        let told = "000000000b0000c3500004bc800020da15000f424f00000000716f00001b9700000000040000010000001700048811000002bd00000001000002be00048811000002bf000488110000019c00000001000000000000000200000032000003f100000003";
        let mut w = World { own, worn: full(), buying: Some(vec![bag, (0x48811, 0x48811, 1)]), ..World::default() };
        w.add(&list(0xbc70d10));
        assert!(bags(&w).is_empty());
        w.add(&Message { kind: BACKPACK_ANNOUNCE, identity: (0xc749, 0xbc70d11), data: hex(told) }.frame(1));
        w.add(&list(0xbc70d11));
        assert_eq!(bags(&w), [(0x4f, 0xbc70d11, (0x48811, 0x48811, 1))]);
        assert!(w.overflow.is_empty());
        assert_eq!(w.buying, Some(vec![bag]));
    }

    /// The Arete Landing capture's first arrival of a new character: between the items named into the overflow the
    /// survival pack is announced as a backpack of its own, and its `ContainerAddItem` brings it in. It takes the place
    /// the server gives it, so the nano crystals after it are where the server has them (they were one place off, and
    /// "use the crystal" opened the pack). The same pack's announcement at a later login, and another character's
    /// pack, add nothing.
    #[test]
    fn a_new_characters_pack_takes_its_place() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let own = 0x7b1a0021;
        let mut w = World { own, ..World::default() };
        let named = |low: u32, count: u32| Message { kind: TEMPLATE_ACTION, identity: (0xc350, own), data: hex(&format!("00{low:08x}{low:08x}{count:08x}00000001000000570000006e000000000000000000000000")) }.frame(1);
        let comes_in = Message { kind: CONTAINER_ADD_ITEM, identity: (0xc350, own), data: hex("000000006e000000000000006e7b1a00210000006f") }.frame(1);
        let pack = "000000000b0000c3507b1a00210020da15000f424f00000000716f00001b9700000000040000010000001700048811000002bd00000001000002be00048811000002bf000488110000019c00000001000000000000000200000032000003f100000003";
        w.add(&named(0x4758b, 1));
        w.add(&comes_in);
        w.add(&Message { kind: BACKPACK_ANNOUNCE, identity: (0xc749, 0xbbe634a), data: hex(pack) }.frame(1));
        w.add(&comes_in);
        w.add(&named(0x46147, 0x19));
        w.add(&comes_in);
        let places: Vec<(u32, u32, bool)> = w.worn.iter().map(|e| (e.slot, e.low_id, e.is_bag())).collect();
        assert_eq!(places, vec![(0x40, 0x4758b, false), (0x41, 0x48811, true), (0x42, 0x46147, false)]);
        assert_eq!(w.worn[1].container, (0xc749, 0xbbe634a));
        assert!(w.overflow.is_empty());
        // (a later login's announcement of the pack, which the character's list has by then; and a stranger's pack)
        w.add(&Message { kind: BACKPACK_ANNOUNCE, identity: (0xc749, 0xbbe634a), data: hex(&pack.replace("716f", "0e33")) }.frame(1));
        w.add(&Message { kind: BACKPACK_ANNOUNCE, identity: (0xc749, 0xbbe634b), data: hex(&pack.replace("7b1a0021", "7b1a0022")) }.frame(1));
        w.add(&Message { kind: BACKPACK_ANNOUNCE, identity: (0xc749, 0xbbe634a), data: hex(pack) }.frame(1));
        assert!(w.overflow.is_empty() && w.worn.len() == 3);
        // (the stranger's is kept apart, for a trade that names it: no backpack of one's own)
        assert_eq!(w.offered_bags.get(&0xbbe634b), Some(&(0x48811, 0x48811, 1)));
        assert!(!w.bag_items.contains_key(&0xbbe634b) && !w.offered_bags.contains_key(&0xbbe634a));
        assert_eq!(backpack_given(&hex(pack), own), Some((0x48811, 0x48811, 1)));
        assert_eq!(backpack_given(&hex(pack), own + 1), None);
        // (a trade partner's survival pack put into a trade, as the other side's client got it on 2026-12-25: the owner is
        // the partner, so it is no backpack of one's own, and the item it is names its row in the partner's list)
        let offered = hex("000000000b0000c3507b1e546c0020fab0000f424f00000000014400001b9700000000040000010000001700048811000002bd00000001000002be00048811000002bf000488110000019c00000001000000000000000200000032000003f100000003");
        assert_eq!(backpack_item(&offered), Some((0x7b1e546c, (0x48811, 0x48811, 1))));
        assert_eq!(backpack_told(&offered, 0x7b1a0021), None);
    }

    /// A new character's recharger comes as a stack of 50 (the word after the quality), a use of it takes one off
    /// (the original's capture: action 3 at the inventory place), and an item given to an NPC is gone when the trade
    /// is over unless the NPC gives it back.
    #[test]
    fn stacks_and_things_given_away() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let own = 0x7b1a0021;
        let mut w = World { own, ..World::default() };
        let comes_in = Message { kind: CONTAINER_ADD_ITEM, identity: (0xc350, own), data: hex("000000006e000000000000006e7b1a00210000006f") }.frame(1);
        w.add(&Message { kind: TEMPLATE_ACTION, identity: (0xc350, own), data: hex("000004710a0004710a0000000100000032000000570000006e000000000000000000000000") }.frame(1));
        w.add(&comes_in);
        w.add(&Message { kind: TEMPLATE_ACTION, identity: (0xc350, own), data: hex("0000048aa100048aa10000000a00000001000000570000006e000000000000000000000000") }.frame(1));
        w.add(&comes_in);
        assert_eq!(w.worn.iter().map(|e| (e.slot, e.low_id, e.quality, e.count)).collect::<Vec<_>>(), vec![(0x40, 0x4710a, 1, 50), (0x41, 0x48aa1, 10, 1)]);
        // (a use of the recharger: one of the fifty)
        w.inventory = None;
        w.add(&Message { kind: TEMPLATE_ACTION, identity: (0xc350, own), data: hex("000004710a0004710a0000000100000001000000030000006800000040000000000000000000") }.frame(1));
        assert_eq!(w.worn[0].count, 49);
        assert!(w.inventory.is_some());
        // (a use of the single item: it stays until its `DeleteItem`)
        w.add(&Message { kind: TEMPLATE_ACTION, identity: (0xc350, own), data: hex("0000048aa100048aa10000000a00000001000000030000006800000041000000000000000000") }.frame(1));
        assert_eq!(w.worn[1].count, 1);
        // (the second item given to an NPC, the trade taken: it is gone, the first stays)
        w.npc_given = vec![0x41];
        w.add(&Message { kind: 0x2d212407, identity: (0xc350, own), data: hex("0000020000c3507b0828870000000000000000") }.frame(1));
        assert_eq!(w.worn.iter().map(|e| e.slot).collect::<Vec<_>>(), vec![0x40]);
        assert!(w.npc_given.is_empty());
        // (a new trade begins with nothing given)
        w.npc_given = vec![0x40];
        w.add(&Message { kind: 0x7864401d, identity: (0xc350, own), data: hex("0000020000c3507b0828870000000100000000") }.frame(1));
        assert!(w.npc_given.is_empty() && w.worn.len() == 1);
    }

    /// The original's capture: Arete Landing's Junk Shop is announced by the server with its template and no model,
    /// and the playfield has no copy of it; it gets its template's model. A machine the playfield has a copy of
    /// keeps that copy alone (`MAO_GAME`).
    #[test]
    fn a_shop_the_server_alone_puts_there_has_its_templates_model() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let _ = ITEM_DB.set(Arc::new(mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap()));
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let shop = "000000000b0000000000000000455c75b040a6120844568742000000003f35f98600000000bf340f150020da15000f424f00000000006f0000237900000000800232010000001700048941000002bd00000001000002be00048941000002bf000489410000019c00000001000001f500000002000001f400000000000000000000000200000032000003f100000003";
        let mut w = World { own: 1, ..World::default() };
        w.add(&Message { kind: 0x7f544905, identity: (0xc75b, 0x1324d835), data: hex(shop) }.frame(1));
        let prop = w.props.get(&0x1324d835).expect("the shop is drawn");
        assert_eq!(Some(prop.0 as i64), template_stat(0x48941, 12));
        assert!((prop.1[0] - 3527.36).abs() < 0.01 && (prop.1[2] - 858.11).abs() < 0.01);
        assert_eq!(w.names.get(&0x1324d835).map(|n| n.0.as_str()), Some("Junk Shop"));
        // (the same announcement where the playfield has its own machine: that one stays, no second is added)
        let mut w = World { own: 1, ..World::default() };
        w.props.insert(0xfe00_0007, (296027, [3527.4, 5.2, 858.1], [0.0, 0.0, 0.0, 1.0]));
        w.add(&Message { kind: 0x7f544905, identity: (0xc75b, 0x1324d835), data: hex(shop) }.frame(1));
        assert!(!w.props.contains_key(&0x1324d835) && w.props.len() == 1);
    }

    /// The original's capture: a Wounded Dockworker is announced on the ground and holds the ground's idle (which its
    /// template makes lying flat); announced again in another mode it stands; Rex Larsson holds nothing.
    #[test]
    fn a_creature_announced_on_the_ground_lies_there() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let mut w = World { own: 1, ..World::default() };
        let wounded = "003a0a224acb0020da15455ffedf4223dc28444ff918000000003f35f9ab000000003f340eef0000058813576f756e64656420446f636b776f726b657200108c120100000000890bb80000000100201400048448005a001f000000001c0000000000000000800000000801000100010001000100000002000000009cc21e000003f1000017a600000000000482830000000000000001000482810000000000000002000482820000000000000003000482800000000000000004000482840000000000000bd3000003213600000000020000009cc200000000040000000000";
        w.add(&Message { kind: 0x271b3a6b, identity: (0xc350, 0x7b082893), data: hex(wounded) }.frame(1));
        w.add(&Message { kind: 0x271b3a6b, identity: (0xc350, 0x7b082888), data: hex("003a0a224acb0020da1545628236424efae14444e52c00000000bf35a481000000003f3464d8000006280c526578204c617273736f6e00108c120100000000890bb80000000f01ff00000065da0061001f000000001c8000000000000000800000000101000100010001000100000002000000009ef334000003f1000017a600000000000482830000000000000001000482810000000000000002000482820000000000000003000482800000000000000004000482840000000000000bd3000003214000000000020000009ef300000000040000000000") }.frame(1));
        assert_eq!((w.held_action(0x7b082893), w.held_action(0x7b082888)), (Some(0xd7), None));
        // (the block's byte 12 is the mode: 8 on the ground, 3 the ordinary creatures')
        let up = wounded.replace("0000001c0000000000000000800000000801", "0000001c0000000000000000800000000301");
        assert_ne!(up, wounded);
        w.add(&Message { kind: 0x271b3a6b, identity: (0xc350, 0x7b082893), data: hex(&up) }.frame(1));
        assert_eq!(w.held_action(0x7b082893), None);
    }

    /// The Arete Landing capture: a quest item named into the overflow window comes in with its `ContainerAddItem`, and a
    /// bought one with `AddTemplate`; each takes the backpack's first free place.
    #[test]
    fn items_come_into_the_backpack() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let own = 0x7b1a0021;
        let mut w = World { own, ..World::default() };
        w.worn.push(inventory::Entry { slot: inventory::BACKPACK_FIRST, flags: 0, count: 1, container: (0, 0), low_id: 1, high_id: 1, quality: 1, extra: 0 });
        w.add(&Message { kind: TEMPLATE_ACTION, identity: (0xc350, own), data: hex("0000048854000488540000000100000001000000570000006e000000000000000000000000") }.frame(1));
        assert!(w.worn.len() == 1, "nothing comes in before its ContainerAddItem");
        w.add(&Message { kind: CONTAINER_ADD_ITEM, identity: (0xc350, own), data: hex("000000006e000000000000006e7b1a00210000006f") }.frame(1));
        assert_eq!(w.worn.last().map(|e| (e.slot, e.low_id)), Some((inventory::BACKPACK_FIRST + 1, 0x48854)));
        w.add(&Message { kind: ADD_TEMPLATE, identity: (0xc350, own), data: hex("000001fe3f0001fe3f0000000100000001") }.frame(1));
        assert_eq!(w.worn.last().map(|e| (e.slot, e.low_id, e.count)), Some((inventory::BACKPACK_FIRST + 2, 0x1fe3f, 1)));
        assert!(w.inventory.is_some());
        // (both are new for the bag rules, by the places they took)
        assert_eq!(w.arrivals, [inventory::BACKPACK_FIRST + 1, inventory::BACKPACK_FIRST + 2]);
        // (a worn armour piece at place 0x11 goes from quality 2 to 3 at a level, as the capture's ItemReplaced says)
        w.worn.push(inventory::Entry { slot: 0x11, flags: 0, count: 1, container: (0, 0), low_id: 0x4a09b, high_id: 0x4a09c, quality: 2, extra: 0 });
        w.add(&Message { kind: 0x3a223b50, identity: (0xc350, own), data: hex("00000000110004a09b0004a09c00000003000000000004a09b0004a09c0000000300000000") }.frame(1));
        assert_eq!(w.worn.iter().find(|e| e.slot == 0x11).map(|e| e.quality), Some(3));
    }

    /// The Arete Landing capture's nano crystals: each use is answered by `CharacterAction` 0xcc naming the nano, which joins
    /// the programs once.
    #[test]
    fn an_uploaded_nano_joins_the_programs() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let own = 0x7b1a0021;
        let mut w = World { own, program_ids: vec![0x461f6], ..World::default() };
        let upload = Message { kind: 0x5e477770, identity: (0xc350, own), data: hex("00000000cc000000000000c3507b1a00210000cf1b0000a96a0000") }.frame(1);
        w.add(&upload);
        assert_eq!(w.program_ids, vec![0x461f6, 0xa96a]);
        assert!(w.programs_changed);
        w.programs_changed = false;
        w.add(&upload);
        assert_eq!(w.program_ids.len(), 2, "an uploaded nano is listed once");
        assert!(!w.programs_changed);
    }

    /// The Arete Landing capture's second ship door, as announced (`DoorFullUpdate`, identity `0x10c32dc2`).
    const DOOR_BYTES: &str = "000000000b000000000000000041f0020d41ab31c4434d0000000000003f3504f1000000003f3504f50020da1b000f424f00000001006f00002f4c00000000c0081403000000170003de4d000002bd00000000000002be00000000000002bf000000000000019c00000001000000fc00000000000000c000000000000000c100000000000000c3000000000000010300000000000000000000000200000032000003f10000000200010000";

    /// The Arete Landing capture's generated ship (playfield 0x20da1b): its second door's `DoorFullUpdate` puts a usable door at
    /// (30, 21.4, 205), where the test `the_ship_rooms_meet_at_the_servers_doors` has it.
    #[test]
    fn a_generated_missions_doors_are_usable() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        // (`MAO_GAME`: the door's template is looked up, so the door gets its model)
        if let Some(game) = std::env::var_os("MAO_GAME") {
            let _ = ITEM_DB.set(std::sync::Arc::new(ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap()));
        }
        let mut w = World { own: 0x7b1a0021, ..World::default() };
        let door = 0x10c32dc2;
        w.add(&Message { kind: DOOR_FULL_UPDATE, identity: (DOOR_TYPE, door), data: hex(DOOR_BYTES) }.frame(1));
        let at = w.objects.get(&door).copied().expect("the door is a usable object");
        assert!((at[0] - 30.0).abs() < 0.01 && (at[1] - 21.4).abs() < 0.01 && (at[2] - 205.0).abs() < 0.01, "{at:?}");
        assert_eq!(w.names.get(&door).map(|n| n.0.as_str()), Some("Door"));
        assert_eq!(w.types.get(&door), Some(&DOOR_TYPE));
        // (its template, stat 23 of the announcement, names the model it is drawn with when the game's database is at hand)
        assert_eq!(w.door_templates.get(&door), Some(&0x3de4d));
        if let Some(mesh) = template_stat(0x3de4d, 12) {
            eprintln!("the door's template {:#x} has mesh {mesh:#x}", 0x3de4d);
            assert!(mesh > 0, "the door template names a model");
            assert_eq!(w.props.get(&door).map(|p| (p.0, p.1)), Some((mesh as u32, at)));
        } else if std::env::var_os("MAO_GAME").is_some() {
            panic!("the door's template has no Mesh stat");
        }
        // (the door is numbered and placed like the table's doors, and shut)
        let n = w.door_number(door).expect("a number");
        assert_eq!(w.door_slots.get(&n), Some(&(door, at)));
        assert!(!w.doors_open.contains_key(&n));
        assert!(w.approach_doors.contains(&n));
        // (the next door of the run announced locked: stat 0's bit 0x40; stat 259's says nothing of it)
        let locked_door = door + 1;
        let locked_bytes = DOOR_BYTES.replace("00000000c0081403", "00000000c0081443");
        assert_ne!(locked_bytes, DOOR_BYTES);
        w.add(&Message { kind: DOOR_FULL_UPDATE, identity: (DOOR_TYPE, locked_door), data: hex(&locked_bytes) }.frame(1));
        let n_locked = w.door_number(locked_door).expect("a number");
        assert_ne!(n_locked, n);
        assert!(!w.approach_doors.contains(&n_locked) && !w.doors_open.contains_key(&n_locked));
    }

    /// The 15:05 capture's Shadowlands mission (playfield 0x20e027, lines 14164-14165): a lift is two things the server
    /// announces at one place, the "Platform 1" pad (template 159862, `Can` 0) and the "Button (up)" (234529) floating above
    /// it. The mouse meets each by its model (`MAO_GAME`), so a line at the button meets the button alone and one at the pad
    /// the pad. As two posts of one size from the floor they were met together, the pad first, and a right click on the
    /// button used the pad (the user's SL mission, 2026-12-05: twelve uses of the pad, then a left click to the button).
    #[test]
    fn an_open_doors_leaves_are_met_where_they_hang() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = Arc::new(ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap());
        let mut chars = Characters::new(db.clone()).unwrap();
        // (what a model is met by from the four sides: lines 20 m long through it, a quarter metre apart)
        let met = |mesh: &crate::picking::PickMesh| -> Vec<Option<i32>> {
            let mut out = Vec::new();
            for side in 0..4 {
                for up in 1..14 {
                    for across in -16..17 {
                        let (y, a) = (up as f32 * 0.25, across as f32 * 0.25 + 0.01);
                        let (from, to) = match side {
                            0 => ([-10.0, y, a], [10.0, y, a]),
                            1 => ([10.0, y, a], [-10.0, y, a]),
                            2 => ([a, y, -10.0], [a, y, 10.0]),
                            _ => ([a, y, 10.0], [a, y, -10.0]),
                        };
                        out.push(mesh.hit(from, to).map(|d| (d * 20.0).round() as i32));
                    }
                }
            }
            out
        };
        let mut seen = std::collections::BTreeSet::new();
        for playfield in [540, 545, 550, 551, 565, 566, 567, 585, 590, 600, 605, 610, 615, 620, 625, 630, 635, 640, 646, 647, 655, 665, 670, 687, 695, 696, 716, 717, 735, 760, 790, 791, 795, 800, 6010, 6553] {
            for (_, (mesh, ..), door) in crate::static_props(&db, playfield) {
                if door.is_none() || seen.len() >= 6 || seen.contains(&mesh) {
                    continue;
                }
                let Some(length) = chars.prop_parts(mesh).filter(|(_, a)| a.iter().any(Option::is_some)).map(|(_, a)| a.iter().flatten().map(|a| a.length()).fold(0.0, f32::max)) else { continue };
                seen.insert(mesh);
                let (shut, open) = (chars.prop_pick_at(mesh, 0.0).unwrap(), chars.prop_pick_at(mesh, length).unwrap());
                let (shut, open) = (met(&shut), met(&open));
                let count = |m: &[Option<i32>]| m.iter().flatten().count();
                eprintln!("playfield {playfield} door mesh {mesh}: {length:.2} s; met by {} lines shut, {} open, {} differ", count(&shut), count(&open), shut.iter().zip(&open).filter(|(a, b)| a != b).count());
                assert!(count(&shut) > 0, "mesh {mesh} is met shut");
                assert_ne!(shut, open, "mesh {mesh}: its leaves are met elsewhere when it is open");
                // (the kept one is the same model again)
                assert!(Arc::ptr_eq(&chars.prop_pick_at(mesh, 0.0).unwrap(), &chars.prop_pick_at(mesh, 0.0).unwrap()));
            }
        }
        assert!(!seen.is_empty(), "no door with an animation in the playfields tried");
    }

    #[test]
    fn a_lifts_button_is_met_before_its_platform() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = Arc::new(ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap());
        let _ = ITEM_DB.set(db.clone());
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let told = |template: &str| format!("000000000b0000000000000000444deccd42500a3d4340cccc0000000000000000000000003f8000000020e027000f424f00000000006f00001b9700000000000814010000001700{template}000002bd00000001000002be00{template}000002bf00{template}0000019c0000000100000000");
        let (pad, button) = (0x59142afc, 0x59142afe);
        let mut w = World::default();
        w.add(&Message { kind: 0x3b11256f, identity: (0xc73d, pad), data: hex(&told("027076")) }.frame(1));
        w.add(&Message { kind: 0x3b11256f, identity: (0xc73d, button), data: hex(&told("039421")) }.frame(1));
        assert_eq!(w.names.get(&pad).map(|n| n.0.as_str()), Some("Platform 1"));
        assert_eq!(w.names.get(&button).map(|n| n.0.as_str()), Some("Button (up)"));
        w.read_prop_pick_meshes(&db);
        // (Z up: the place (823.7, 52.01, 192.8))
        let at = [823.7, 192.8, 52.01];
        let things: Vec<crate::picking::Pickable> = [pad, button]
            .into_iter()
            .map(|id| crate::picking::Pickable { kind: 0xc73d, id, at, shape: w.prop_pick_shape(id).expect("its model"), own: false, class: Default::default() })
            .collect();
        // (the eye six metres off and three up, the line towards a height over the floor: the button is an arrow, from 1.5 m
        // up, as wide as the pad up to 2.1 m, its point at 2.6 m)
        let line = |eye: [f32; 3], height: f32| {
            let to = [at[0], at[1], at[2] + height];
            let d = [to[0] - eye[0], to[1] - eye[1], to[2] - eye[2]];
            let k = crate::picking::LENGTH / (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
            crate::picking::on_line(&things, eye, [eye[0] + d[0] * k, eye[1] + d[1] * k, eye[2] + d[2] * k], false)
        };
        for eye in [[at[0] - 6.0, at[1], at[2] + 3.0], [at[0], at[1] + 6.0, at[2] + 3.0], [at[0] + 4.0, at[1] - 4.0, at[2] + 3.0]] {
            assert_eq!(line(eye, 2.1), vec![(0xc73d, button)], "at the button from {eye:?}");
            assert_eq!(line(eye, 1.7), vec![(0xc73d, button)], "at the button's foot from {eye:?}");
            assert_eq!(line(eye, 0.2), vec![(0xc73d, pad)], "at the pad from {eye:?}");
        }
        // (before: both upright posts of 0.8 m by 2.2 m, from the floor at the one place; the line at the button met both,
        // the pad first)
        let posts: Vec<crate::picking::Pickable> = things.iter().map(|p| crate::picking::Pickable { shape: crate::picking::Shape::Post { feet: at, radius: 0.8, height: 2.2 }, ..p.clone() }).collect();
        let eye = [at[0] - 6.0, at[1], at[2] + 3.0];
        let to = [at[0] + 6.0, at[1], at[2] + 1.2];
        assert_eq!(crate::picking::on_line(&posts, eye, to, false), vec![(0xc73d, pad), (0xc73d, button)]);
    }

    /// The 16:55 capture's Malfunctioning Cleaning Robot: its two `SpellList`s make their effects on it; Cedric Harding's
    /// event loop (a nano cast) makes none.
    #[test]
    fn a_spell_list_makes_its_effects() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let mut w = World { own: 0x7b1a0021, ..World::default() };
        w.add(&Message { kind: crate::spelllist::SPELL_LIST, identity: (0xc350, 0x7b1a6433), data: hex("00000007e20000cf3b00048329000000040000000000000001000000000000000200000009000483290000c3507b1a64330000c3507b1a64330000194576656e74204c6f6f70204365647269632048617264696e67010000cf1b000483290000000000") }.frame(1));
        assert!(w.spell_effects_made.is_empty());
        w.add(&Message { kind: crate::spelllist::SPELL_LIST, identity: (0xc350, 0x7b1a6629), data: hex("00000007e20000cf2644fb183e0000000400000000000000010000000000000000000000000000a8e300000000000000000000000000000000000000000000000000000000000000000000c3507b1a6629000000000000000000") }.frame(1));
        w.add(&Message { kind: crate::spelllist::SPELL_LIST, identity: (0xc350, 0x7b1a6629), data: hex("00000007e20000cf2644fb183f0000000400000000000000010000000000000000000000000000a87100000000000000000000000000000000000000000000000000000000000000000000c3507b1a6629000000000000000000") }.frame(1));
        assert_eq!(w.spell_effects_made, vec![(0x7b1a6629, 0xa8e3, None), (0x7b1a6629, 0xa871, None)]);
    }

    /// A creature the server sends along a path faces the way it goes, one that is fighting too: sent after its target
    /// while it faces away, it turns to its way as it sets off.
    #[test]
    fn a_fighting_creature_faces_the_way_it_is_sent() {
        let (own, bull) = (7, 5);
        let mut w = World { own, ..World::default() };
        w.entities.insert(bull, ([0.0, 0.0, 0.0], 0));
        // (facing +z, sent towards +x)
        w.rotations.insert(bull, [0.0, 0.0, 0.0, 1.0]);
        w.fighting.insert(bull, own);
        w.paths.insert(bull, Route::Waypoints(vec![[10.0, 0.0, 0.0]]));
        w.walk_paths(0.1, [20.0, 0.0, 0.0], &Footing::NONE);
        let q = w.rotations.get(&bull).copied().unwrap();
        assert!((2.0 * q[1].atan2(q[3]) - std::f32::consts::FRAC_PI_2).abs() < 1e-4, "{q:?}");
        assert!(w.entities[&bull].0[0] > 0.0);
        // (and after its target: towards where the target stands)
        w.rotations.insert(bull, [0.0, 0.0, 0.0, 1.0]);
        w.paths.insert(bull, Route::Chase(own));
        w.walk_paths(0.1, [-20.0, 0.0, 0.0], &Footing::NONE);
        let q = w.rotations.get(&bull).copied().unwrap();
        assert!((2.0 * q[1].atan2(q[3]) + std::f32::consts::FRAC_PI_2).abs() < 1e-4, "{q:?}");
    }

    /// `MAO_GAME`: the user's log of 2026-12-06. Ordering a vehicle, the server starts "Awaiting Hardware Activation" (262573)
    /// and "Order Mech Stun" (266721) on the character (`CharacterAction` 0x62): the stun's list runs on it and holds it
    /// still (FUN_100517f3), where the client used to walk on and be put back by the server after each step. Started again
    /// without its `Buff` the program is ended first, so one end frees the character; its `Buff` runs the list ending
    /// (FUN_10051041 → FUN_10050b90) and the character may move; a `Buff` for a program not running does nothing.
    #[test]
    fn ordering_a_vehicle_holds_the_character_still_for_the_stun() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let _ = ITEM_DB.set(Arc::new(mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap()));
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let own = 0x4bc80;
        let mut w = World { own, ..World::default() };
        w.stats.insert(224, 6);
        let say = |w: &mut World, kind: u32, data: &str| w.add(&Message { kind, identity: (0xc350, own), data: hex(data) }.frame(1));
        say(&mut w, 0x5e477770, "0000000062000000000000cf1b000401ad0004bc80000008980000");
        assert!(!w.own_stunned());
        say(&mut w, 0x5e477770, "0000000062000000000000cf1b000411e10004bc80000006a40000");
        assert!(w.own_stunned());
        assert!(w.nanos.contains(&0x401ad) && w.nanos.contains(&0x411e1));
        say(&mut w, 0x5e477770, "0000000062000000000000cf1b000411e10004bc80000006a40000");
        assert!(w.own_stunned());
        assert_eq!(w.nanos.iter().filter(|&&n| n == 0x411e1).count(), 1);
        say(&mut w, 0x39343c68, "0000000004bc80000411e1");
        assert!(!w.own_stunned());
        assert!(!w.nanos.contains(&0x411e1));
        say(&mut w, 0x39343c68, "0000000004bc80000411e1");
        assert!(!w.own_stunned());
        say(&mut w, 0x39343c68, "0000000004bc80000401ad");
        assert!(!w.own_stunned() && w.nanos.is_empty());
    }

    /// `MAO_GAME`: the user's log of 2026-12-23, a save in a Shadowlands garden. The server starts "Stunned with Pleasure"
    /// (224391, a stun for 7 seconds), "Blessed and Relaxed ..." (224389) and "Stunned with Pleasure Anim" (224401, half a
    /// second) on the character and takes the last and the first off again: the character may move after that.
    #[test]
    fn a_save_in_a_garden_stuns_for_its_seven_seconds_only() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let _ = ITEM_DB.set(Arc::new(mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap()));
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let own = 0x57d8;
        let mut w = World { own, ..World::default() };
        w.stats.insert(224, 6);
        let say = |w: &mut World, kind: u32, data: &str| w.add(&Message { kind, identity: (0xc350, own), data: hex(data) }.frame(1));
        say(&mut w, 0x25314d6d, "0000036c870000c350000057d8000000010000c350000057d8");
        say(&mut w, 0x5e477770, "0000000062000000000000cf1b00036c87000057d8000002bc0000");
        assert!(w.own_stunned());
        say(&mut w, 0x25314d6d, "0000036c850000c350000057d8000000010000c350000057d8");
        say(&mut w, 0x5e477770, "0000000062000000000000cf1b00036c85000057d8000046500000");
        assert!(w.own_stunned());
        say(&mut w, 0x25314d6d, "0000036c910000c350000057d8000000010000c350000057d8");
        say(&mut w, 0x5e477770, "0000000062000000000000cf1b00036c91000057d8000000320000");
        assert!(w.own_stunned(), "the stun runs on: {:?}", w.nanos);
        say(&mut w, 0x39343c68, "000000000057d800036c91");
        assert!(w.own_stunned(), "the stun runs on: {:?}", w.nanos);
        say(&mut w, 0x39343c68, "000000000057d800036c87");
        assert!(!w.own_stunned(), "the stun is over: {:?} {:?}", w.nanos, w.state_flags.get(&own));
    }

    /// The state flags are the character's stat 224 itself (FUN_10044aac and FUN_10044c71 read it, FUN_10059218, and write it,
    /// FUN_100591ef), which the server's `Stat` writes too; only the counts are the client's own, started as the character
    /// is made (FUN_1004496c). A stun the server tells by the stat before its program starts still ends with the program;
    /// and the stat the server sets back frees a character whatever the counts say.
    #[test]
    fn a_stun_the_server_tells_by_the_stat_too_still_ends() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let own = 0x57d8;
        let mut w = World { own, own_born_flags: Some(6), ..World::default() };
        let me = (crate::requirements::CHARACTER, own);
        w.stats.insert(224, 6);
        let say = |w: &mut World, kind: u32, data: &str| w.add(&Message { kind, identity: (0xc350, own), data: hex(data) }.frame(1));
        let stun = |w: &mut World, begin: bool| w.spell_outcomes(vec![(me, crate::spelllist::Outcome::Stun { begin, npc: false })]);
        // (the server's stat first: 2 and 4 gone, 0x400 on)
        say(&mut w, 0x2b333d6e, "0000000001000000e000000400");
        stun(&mut w, true);
        assert!(w.own_stunned());
        stun(&mut w, false);
        assert!(!w.own_stunned());
        assert_eq!(w.stats[&224], 6);
        // (the other order: the program first, the stat during it, the stat set back before the program ends)
        stun(&mut w, true);
        assert_eq!(w.stats[&224], 0x400);
        say(&mut w, 0x2b333d6e, "0000000001000000e000000400");
        assert!(w.own_stunned());
        say(&mut w, 0x2b333d6e, "0000000001000000e000000006");
        assert!(!w.own_stunned());
        stun(&mut w, false);
        assert!(!w.own_stunned());
        assert_eq!(w.stats[&224], 6);
        // (a character whose world entry was not seen starts from the stat as it is)
        let mut w = World { own, ..World::default() };
        stun(&mut w, true);
        assert!(w.own_stunned());
        stun(&mut w, false);
        assert!(!w.own_stunned());
    }

    /// `MechInfoIIR_t` puts one's own character into the mech: stat 662 holds its number, the mech's stats take the place of
    /// the character's (`RunSpeed` and health move it, `MonsterData` and `Scale` are its body) but for those it keeps, a
    /// `Stat` while in the mech goes into the mech's stats, and 662 set to 0 or a message without stats takes it out.
    #[test]
    fn a_mech_moves_and_looks_by_its_own_stats() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let word = |v: u32| format!("{v:08x}");
        let own = 0x4bc80;
        let mut w = World { own, ..World::default() };
        w.stats.extend([(156, 1500), (1, 3000), (27, 3000), (60, 6), (359, 0)]);
        let on_foot = movement_speeds(&w.own_moving_stats()).0;
        // (the lead byte, stats follow: RunSpeed 200, health 9000 of 12000, MonsterData 30001 at Scale 120 and one unset;
        // no weapon; mech 3)
        let pairs = [(156, 200), (1, 12000), (27, 9000), (359, 30001), (360, 120), (5, STAT_UNSET as u32)];
        let info = format!("00{}{}{}{}{}{}", word(1), word(pairs.len() as u32), pairs.iter().map(|&(s, v)| word(s) + &word(v)).collect::<String>(), word(0), word(0), word(3));
        assert_eq!(read_mech_info(&hex(&info)).map(|m| (m.stats.map(|s| s.len()), m.number)), Some((Some(6), 3)));
        let say = |w: &mut World, kind: u32, data: &str| w.add(&Message { kind, identity: (0xc350, own), data: hex(data) }.frame(1));
        say(&mut w, MECH_INFO, &info);
        assert_eq!(w.stats.get(&MECH_STAT), Some(&3));
        assert_eq!(w.mech_body(own), Some((30001, 120)));
        assert!(std::mem::take(&mut w.mech_run));
        let mech = w.own_moving_stats();
        assert_eq!((mech[&156], mech[&1], mech[&27]), (200, 12000, 9000));
        assert!(movement_speeds(&mech).0 < on_foot);
        assert!(!w.mechs[&own].contains_key(&5));
        // (a health the server tells goes to the mech; the profession, 60, stays the character's)
        say(&mut w, 0x2b333d6e, &format!("00{}{}{}{}{}", word(2), word(27), word(8000), word(60), word(7)));
        assert_eq!((w.mechs[&own][&27], w.stats[&27], w.stats[&60], w.stats[&1]), (8000, 8000, 7, 12000));
        // (out again: 662 set to 0)
        say(&mut w, 0x2b333d6e, &format!("00{}{}{}", word(1), word(MECH_STAT), word(0)));
        assert_eq!((w.mech_body(own), w.mechs.contains_key(&own), w.own_moving_stats()[&156]), (None, false, 1500));
        assert_eq!((w.stats[&27], w.stats[&1], w.stats[&359], w.stats.get(&360), w.stats[&60]), (3000, 3000, 0, None, 7));
        // (and by a message without stats: the lead byte, 0, the weapon's identity)
        say(&mut w, MECH_INFO, &info);
        assert!(w.mechs.contains_key(&own));
        say(&mut w, MECH_INFO, &format!("00{}{}{}", word(0), word(0), word(0)));
        assert_eq!((w.mechs.contains_key(&own), w.stats.get(&MECH_STAT)), (false, Some(&0)));
        assert!(!mech_keeps(156) && mech_keeps(60) && mech_keeps(MECH_STAT) && mech_keeps(0x9e));
    }

    /// A spell list's stun on one's own character holds it still until the list ends it (state flags 2 and 4 of stat 224); a
    /// stat set lands in its stats.
    #[test]
    fn a_stun_holds_ones_own_character() {
        let mut w = World { own: 0x7b1a0021, ..World::default() };
        let me = (crate::requirements::CHARACTER, w.own);
        w.stats.insert(224, 6);
        assert!(!w.own_stunned());
        w.spell_outcomes(vec![(me, crate::spelllist::Outcome::Stun { begin: true, npc: false })]);
        assert!(w.own_stunned());
        w.spell_outcomes(vec![(me, crate::spelllist::Outcome::Stun { begin: false, npc: false })]);
        assert!(!w.own_stunned());
        // (another character's stun does not hold one's own; it ends the walk the server set that one on, FUN_100713de)
        w.paths.insert(5, Route::Waypoints(vec![[1.0, 0.0, 1.0]]));
        w.spell_outcomes(vec![((crate::requirements::CHARACTER, 5), crate::spelllist::Outcome::Stun { begin: true, npc: true })]);
        assert!(!w.own_stunned());
        assert!(!w.paths.contains_key(&5));
        // (CMB-035: a stun run on something not a character tells one's own caster to select a target; another's caster, or an
        // item in the world, nothing)
        w.spell_outcomes(vec![((0xc79c, 9), crate::spelllist::Outcome::StunNoTarget { caster: me })]);
        assert_eq!(w.game_lines.len(), 1);
        w.spell_outcomes(vec![((0xc79c, 9), crate::spelllist::Outcome::StunNoTarget { caster: (crate::requirements::CHARACTER, 5) })]);
        assert_eq!(w.game_lines.len(), 1);
        w.spell_outcomes(vec![(me, crate::spelllist::Outcome::SetStat { stat: 689, value: 3 }), ((crate::requirements::CHARACTER, 5), crate::spelllist::Outcome::SetStat { stat: 690, value: 1 })]);
        assert_eq!((w.stats.get(&689), w.stats.get(&690)), (Some(&3), None));
        // (NAN-022: another's stat set goes with its own stats, FUN_100a4f8a; a fatness set there is its body's)
        assert_eq!(w.others_stats.get(&5).and_then(|s| s.get(&690)), Some(&1));
        w.spell_outcomes(vec![((crate::requirements::CHARACTER, 5), crate::spelllist::Outcome::SetStat { stat: 47, value: 2 })]);
        assert_eq!(w.fatness(5), 2);
    }

    /// TGT-005: a creature whose master (stat 196, from the server's `Stat`) is oneself is a friend for the targeting keys;
    /// one whose master is a stranger, or 0, is not. A character not in play (stat 194) is passed over until `CharInPlay`.
    #[test]
    fn another_pets_master_and_in_play() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let mut w = World { own: 0x4bc80, ..World::default() };
        let pet = 0x7b1e6d64;
        assert!(!w.close_target_mate(pet, false));
        // (its master told as oneself, then 0: the original takes 0 for none)
        w.add(&Message { kind: 0x2b333d6e, identity: (0xc350, pet), data: hex("0000000001000000c40004bc80") }.frame(1));
        assert!(w.close_target_mate(pet, false));
        w.add(&Message { kind: 0x2b333d6e, identity: (0xc350, pet), data: hex("0000000001000000c400000000") }.frame(1));
        assert!(!w.close_target_mate(pet, false));
        w.add(&Message { kind: 0x2b333d6e, identity: (0xc350, pet), data: hex("0000000001000000c47b1e0001") }.frame(1));
        assert!(!w.close_target_mate(pet, false));
        // (in play: never announced counts as in play; announced out of play until `CharInPlay`)
        assert!(w.in_play(9));
        w.in_play.insert(9, false);
        assert!(!w.in_play(9));
        w.add(&Message { kind: 0x570c2039, identity: (0xc350, 9), data: hex("00") }.frame(1));
        assert!(w.in_play(9));
        w.add(&Message { kind: 0x2b333d6e, identity: (0xc350, 9), data: hex("0000000001000000c200000000") }.frame(1));
        assert!(!w.in_play(9));
    }

    /// Spell 0xcf7d (FUN_100a83d8): one's own caster is told it needs a target when the spell lands on no character, and
    /// that it may not attack an NPC it may not attack; a player, an NPC it may attack and someone else's cast say nothing.
    #[test]
    fn the_attack_check_spell() {
        let own = 0x7b1a0021;
        let mut w = World { own, ..World::default() };
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let base = Message { kind: n3::ENTITY_INFO, identity: (0xc350, 1), data: hex("003a04206aca0000021c43f5f0c7410028f643dc31c6000000003f38bec4000000003f31371600000741094d6f7068696e673400001812410001000100000f7e00000000") }.entity_info().unwrap();
        let me = (crate::requirements::CHARACTER, own);
        let (guard, beast, player) = (0x41, 0x42, 0x7b1a0030);
        for (id, npc) in [(guard, true), (beast, true), (player, false)] {
            w.infos.insert(id, base.clone());
            w.names.insert(id, ("Someone".into(), !npc));
        }
        // (the guard cannot be attacked: its state flag 0x20000000)
        w.others_stats.entry(guard).or_default().insert(224, 0x20000000);
        let check = |w: &mut World, on: (u32, u32), caster: (u32, u32)| {
            w.game_lines.clear();
            w.spell_outcomes(vec![(on, crate::spelllist::Outcome::AttackCheck { caster })]);
            w.game_lines.len()
        };
        assert_eq!(check(&mut w, (crate::requirements::CHARACTER, guard), me), 1);
        assert_eq!(check(&mut w, (crate::requirements::CHARACTER, beast), me), 0);
        assert_eq!(check(&mut w, (crate::requirements::CHARACTER, player), me), 0);
        assert_eq!(check(&mut w, (0xc79c, 5), me), 1);
        assert_eq!(check(&mut w, (crate::requirements::CHARACTER, guard), (crate::requirements::CHARACTER, player)), 0);
    }

    /// What ends fly mode besides the list's ending (FUN_10045020): the state flag 0x2000000 coming on (FUN_10044aac), a
    /// class-5 tower site near (FUN_100450c0), the character action 0xac; one's own flight from a worn item stays ended
    /// until the item no longer gives it.
    #[test]
    fn the_ways_flight_ends() {
        let mut w = World { own: 0x7b1a0021, ..World::default() };
        let me = (crate::requirements::CHARACTER, w.own);
        w.stats.insert(224, 6);
        // (one's own, flying from something worn: the game loop's `own_flying`)
        w.own_flying = true;
        w.spell_outcomes(vec![(me, crate::spelllist::Outcome::Flags { mask: 0x2, add: true })]);
        assert!(!w.flight_cut);
        w.spell_outcomes(vec![(me, crate::spelllist::Outcome::Flags { mask: 0x2000000, add: true })]);
        assert!(w.flight_cut);
        // (another player, flying by a list: the flag ends it; already on, it ends nothing more)
        let other = 0x7b1a0030;
        w.names.insert(other, ("Someone".into(), true));
        w.flying.insert(other);
        w.spell_outcomes(vec![((crate::requirements::CHARACTER, other), crate::spelllist::Outcome::Flags { mask: 0x2000000, add: true })]);
        assert!(!w.flying.contains(&other));
        w.flying.insert(other);
        w.spell_outcomes(vec![((crate::requirements::CHARACTER, other), crate::spelllist::Outcome::Flags { mask: 0x2000000, add: true })]);
        assert!(w.flying.contains(&other));
        // (a tower site of class 5 near ends a player's flight, not an NPC's)
        let npc = 0x40;
        w.names.insert(npc, ("Creature".into(), false));
        w.flying.insert(npc);
        w.entities.insert(other, ([100.0, 0.0, 100.0], 0));
        w.entities.insert(npc, ([100.0, 0.0, 100.0], 0));
        w.tower_playfield = 655;
        let site = mao_net::landcontrol::Tower { site: (0xc354, 1), tower: (0xc350, 2), position: [120.0, 0.0, 100.0], mesh: 0, record: 0, scale: 1.0, side: 0, class: 5 };
        w.towers.insert(655, vec![site]);
        w.flight_cut = false;
        w.tower_flight_ends([500.0, 0.0, 500.0]);
        assert!(!w.flight_cut && !w.flying.contains(&other) && w.flying.contains(&npc));
        w.tower_flight_ends([110.0, 0.0, 100.0]);
        assert!(w.flight_cut);
        // (not flying, nothing is cut)
        w.flight_cut = false;
        w.own_flying = false;
        w.end_flight(w.own);
        assert!(!w.flight_cut);
        // (a flag change queued for later, FUN_1002dfc8, waits for its time, then is made as FUN_10059e90 makes it: here a
        // 0xcf4c's undoing, the flag 0x2000000 added, which ends the flight)
        w.flying.insert(other);
        w.state_flags.clear();
        w.spell_outcomes(vec![((crate::requirements::CHARACTER, other), crate::spelllist::Outcome::FlagsLater { mask: 0x2000000, add: true, seconds: 3600.0 })]);
        w.tick_spells();
        assert!(w.flying.contains(&other) && w.flag_events.len() == 1);
        w.flag_events[0].3 = 0.0;
        w.tick_spells();
        assert!(!w.flying.contains(&other) && w.flag_events.is_empty());
    }

    /// The Arete Landing capture's team: the invitation from Nihiltech (0x7b1a0022), both members, a health update, then
    /// leaving.
    #[test]
    fn the_team_follows_the_server() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let own = 0x7b1a0021;
        let mut w = World { own, ..World::default() };
        w.names.insert(0x7b1a0022, ("Nihiltech".into(), false));
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, own), data: hex("000000001a000000000000c3507b1a002200000000000000000000") }.frame(1));
        assert_eq!(crate::team::with(|t| t.invite.clone()), Some((0x7b1a0022, "Nihiltech".to_string())));
        w.add(&Message { kind: TEAM_MEMBER, identity: (0xc350, own), data: hex("000000c3507b1a00210000dea902a3b8ffffffffff0000000500040000000b5768657265736d796e6375") }.frame(1));
        w.add(&Message { kind: TEAM_MEMBER, identity: (0xc350, own), data: hex("000000c3507b1a00220000dea902a3b8ffffffffff000000070003000000094e6968696c74656368") }.frame(1));
        w.add(&Message { kind: TEAM_MEMBER_INFO, identity: (0xc350, own), data: hex("000000c3507b1a0022000000c4000000d1000000e4000000d7") }.frame(1));
        let team = crate::team::with(|t| t.clone());
        assert_eq!(team.members.iter().map(|m| (m.name.as_str(), m.level)).collect::<Vec<_>>(), vec![("Wheresmyncu", 5), ("Nihiltech", 7)]);
        // (the profession is the short after the level: a Fixer and an Engineer; the place in a raid is -1, none)
        assert_eq!((team.members.iter().map(|m| m.profession).collect::<Vec<_>>(), team.raid), (vec![4, 3], None));
        assert_eq!((team.members[1].health, team.members[1].nano), ((196, 209), (215, 228)));
        // (0x23 names the leader, as the 15:05 capture's does after joining: the target and the team; the 16:55 capture's 0x1b
        // gives the team level 2 in the target's instance, told in the chat)
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, own), data: hex("0000000023000000000000c3507b1a00220000dea902a3b8b20000") }.frame(1));
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, own), data: hex("000000001b00000000000000000000000200000000000000000000") }.frame(1));
        let team = crate::team::with(|t| t.clone());
        assert_eq!((team.leader, team.level), (Some(0x7b1a0022), Some(2)));
        assert!(!crate::team::is_leader(&team, 0) && crate::team::is_leader(&team, 1));
        assert!(w.game_lines.last().is_some_and(|l| l.text.contains('2')), "{:?}", w.game_lines.last().map(|l| &l.text));
        // (leaving: the server's 0x20 naming oneself)
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, own), data: hex("0000000020000000000000c3507b1a002102a3b8ffffffffff0000") }.frame(1));
        assert!(crate::team::with(|t| t.members.is_empty() && t.leader.is_none()));
        // A raid, which no capture has: all of it from the code.
        // (a team again; the server's `RaidIIR_c` of type 0 for one's own character: the game's line, and the own
        // team is the raid's place 0)
        w.add(&Message { kind: TEAM_MEMBER, identity: (0xc350, own), data: hex("000000c3507b1a00210000dea902a3b8ffffffffff0000000500040000000b5768657265736d796e6375") }.frame(1));
        w.game_lines.clear();
        w.add(&Message { kind: n3::RAID_ANSWER, identity: (0xc350, own), data: vec![0, 0, 0] }.frame(1));
        assert_eq!((w.game_lines.len(), crate::team::with(|t| (t.raid, t.in_raid()))), (1, (Some(0), true)));
        // (the world-entry message with the team flags 3: the leader, the own place 2, six lists (a stranger in the
        // first, the own two in the third), the two lists after them, and one perk, which is read behind the teams)
        let mut data = vec![0u8];
        let words = |data: &mut Vec<u8>, list: &[u32]| list.iter().for_each(|v| data.extend_from_slice(&v.to_be_bytes()));
        let entry = |data: &mut Vec<u8>, id: u32, name: &str, level: u16, profession: u16| {
            data.extend_from_slice(&[0, 0, 0xc3, 0x50]);
            data.extend_from_slice(&id.to_be_bytes());
            data.extend_from_slice(&(name.len() as u16).to_be_bytes());
            data.extend_from_slice(name.as_bytes());
            data.extend_from_slice(&[0, 0, 0, 0, 0]);
            data.extend_from_slice(&level.to_be_bytes());
            data.extend_from_slice(&profession.to_be_bytes());
        };
        words(&mut data, &[0x1a, 0x3f1, 0x3f1, 0x3f1, 0, 0, 0, 0, 0, 0, 0x3f1, 0x3f1, 0x3f1, 0x3f1, 0]);
        words(&mut data, &[3, 0xc350, own, 2, 0x7e2]);
        entry(&mut data, 0x50, "Far", 20, 6);
        words(&mut data, &[0x3f1, 0xbd3]);
        entry(&mut data, own, "Wheresmyncu", 6, 4);
        entry(&mut data, 0x7b1a0022, "Nihiltech", 7, 3);
        words(&mut data, &[0x3f1, 0x3f1, 0x3f1, 0x3f1, 0x3f1, 0x7e2, 0x1234, 0, 0, 0]);
        w.add(&Message { kind: inventory::WORLD_ENTRY, identity: (0xc350, own), data }.frame(1));
        let team = crate::team::with(|t| t.clone());
        assert_eq!((team.raid, team.leader, team.leads()), (Some(2), Some(own), true));
        assert_eq!(team.members.iter().map(|m| (m.name.as_str(), m.level, m.profession)).collect::<Vec<_>>(), [("Wheresmyncu", 6, 4), ("Nihiltech", 7, 3)]);
        assert_eq!(team.raid_team(0).iter().map(|m| (m.id, m.name.as_str())).collect::<Vec<_>>(), [(0x50, "Far")]);
        assert_eq!(w.perks, [0x1234]);
        // (a member of the first team joins: `TeamMember` with the place 0; the bars of a member of another team do
        // not make it one of the own; it leaves by 0x20 with its place)
        w.add(&Message { kind: TEAM_MEMBER, identity: (0xc350, own), data: hex("000000c350000000510000dea902a3b8ff00000000000000090006000000034e6577") }.frame(1));
        w.add(&Message { kind: TEAM_MEMBER_INFO, identity: (0xc350, own), data: hex("000000c35000000051000000c4000000d1000000e4000000d7") }.frame(1));
        let team = crate::team::with(|t| t.clone());
        assert_eq!((team.members.len(), team.raid_team(0).iter().map(|m| (m.name.as_str(), m.profession, m.health)).collect::<Vec<_>>()), (2, vec![("Far", 6, (0, 0)), ("New", 6, (196, 209))]));
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, own), data: hex("0000000020000000000000c3500000005102a3b8ff000000000000") }.frame(1));
        assert_eq!(crate::team::with(|t| (t.raid_team(0).len(), t.members.len())), (1, 2));
        // (oneself leaving: the team and the raid are gone)
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, own), data: hex("0000000020000000000000c3507b1a002102a3b8ffffffffff0000") }.frame(1));
        assert!(crate::team::with(|t| t.members.is_empty() && t.raid.is_none() && t.others.iter().all(Vec::is_empty)));
    }

    /// Another character moves on between its movement messages as its vehicle does in the original (CharDCMove's
    /// transition, FUN_1006bd94): a forward start sends it along its facing at its run speed (5 a second with a `RunSpeed`
    /// never told), its stop halts it; a message's new place is caught up with by the drawn place, a fifth of the way a
    /// frame (`reconcile`), not jumped to; and it shows its movement animations from start to stop, not by its place.
    #[test]
    fn others_move_between_their_messages() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let (own, other) = (0x10, 0x20);
        let mut w = World { own, ..World::default() };
        // (facing +x: the rotation's y and w at 45 degrees; at x 3609.1, height 52.26, z 785.9)
        let moved = |kind: u8, x: f32| {
            let mut d = hex("0001000000003f3504f3000000003f3504f34561914842510f5b44447cb3000000000000000000000000");
            d[1] = kind;
            d[18..22].copy_from_slice(&x.to_be_bytes());
            Message { kind: n3::POSITION_UPDATE, identity: (0xc350, other), data: d }.frame(1)
        };
        w.add(&moved(n3::movement::FORWARD_START, 3609.0));
        assert!(w.shows_moving(other, Duration::ZERO));
        for _ in 0..60 {
            w.move_others(1.0 / 60.0, &|_, _| None);
        }
        let at = w.entities[&other].0;
        assert!((at[0] - 3614.0).abs() < 0.01 && (at[2] - 785.947).abs() < 0.01 && (at[1] - 52.265).abs() < 0.01, "{at:?}");
        // (a report puts it two metres further on: drawn from where it was, closing a fifth of the gap a frame)
        w.add(&moved(n3::movement::FULL, 3616.0));
        assert_eq!(w.drawn_place(other, w.entities[&other].0)[0], at[0]);
        w.move_others(1.0 / 60.0, &|_, _| None);
        let (drawn, place) = (w.drawn_place(other, w.entities[&other].0)[0], w.entities[&other].0[0]);
        assert!((place - (3616.0 + 5.0 / 60.0)).abs() < 1e-3 && (drawn - (at[0] * 0.8 + place * 0.2)).abs() < 1e-3, "{drawn} {place}");
        // (running on, the drawn place keeps a third of a metre behind: 5 a second, four fifths of a frame's step kept)
        for _ in 0..60 {
            w.move_others(1.0 / 60.0, &|_, _| None);
        }
        let lag = w.entities[&other].0[0] - w.drawn_place(other, w.entities[&other].0)[0];
        assert!((lag - 5.0 / 60.0 * 4.0).abs() < 0.01, "{lag}");
        // (what is drawn over it, its name tag and floating texts, goes where its body is drawn, not to the place it eases
        // to: a following pet's tag shook about its body)
        assert_eq!(w.shown_place(other), Some(w.drawn_place(other, w.entities[&other].0)));
        assert_ne!(w.shown_place(other), Some(w.entities[&other].0));
        // (the stop halts it where the message says, the drawn place comes to it, and its animations stop with it)
        w.add(&moved(n3::movement::FORWARD_STOP, 3625.0));
        w.move_others(1.0, &|_, _| None);
        w.move_others(1.0 / 60.0, &|_, _| None);
        assert_eq!(w.entities[&other].0[0], 3625.0);
        assert_eq!(w.drawn_place(other, w.entities[&other].0), w.entities[&other].0);
        assert!(!w.shows_moving(other, Duration::from_secs(3600)));
        // (the ground's rise is followed where the tile map has one)
        w.add(&moved(n3::movement::FORWARD_START, 3625.0));
        w.move_others(1.0, &|x, _| Some(x * 0.1));
        assert!((w.entities[&other].0[1] - (52.265 + 0.5)).abs() < 0.01, "{:?}", w.entities[&other].0);
    }

    /// The transitions as FUN_1006cb58 takes them: a stop ends only its own direction, a start the other way turns it
    /// round, the full stop and sitting end everything, the mouse's turn starts turn at no rate.
    #[test]
    fn another_characters_transitions_are_the_tables() {
        let mut m = OtherMove::default();
        for (kind, walk, strafe, turn) in [(1, 1, 0, 0), (4, 1, 0, 0), (3, -1, 0, 0), (2, -1, 0, 0), (7, -1, -1, 0), (6, -1, -1, 0), (5, -1, 1, 0), (9, -1, 1, 1), (14, -1, 1, 1), (11, -1, 1, 0), (12, -1, 1, -1), (10, -1, 1, 0), (0x16, -1, 1, 0), (0x1e, 0, 0, 0)] {
            m.transition(kind);
            assert_eq!((m.walk, m.strafe, m.turn), (walk, strafe, turn), "after {kind}");
        }
        m.announced([2, 2, 2, 3]);
        assert_eq!((m.walk, m.strafe), (-1, -1));
        m.announced([1, 1, 1, 0]);
        assert!(!m.moving());
        // (sideways and forward together no faster than forward)
        m.walk = 1;
        m.strafe = 1;
        let [x, z] = m.step(0.0, 5.0, 3.0, 1.0);
        assert!(((x * x + z * z).sqrt() - 5.0).abs() < 1e-4 && x > 0.0 && z > 0.0);
        assert_eq!(reconcile([0.0; 3], [0.1, 0.0, 0.0], 1.0 / 60.0), None);
        assert_eq!(reconcile([0.0; 3], [40.0, 0.0, 0.0], 1.0 / 60.0), None);
    }

    /// Another character walks or runs by its movement mode (`WALK_MODE` 0x18 / `RUN_MODE` 0x19 as the server passes them
    /// on, FUN_1006c370), whatever its speed; before any mode is known, by the speed.
    #[test]
    fn others_walk_or_run_by_their_mode() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let (own, other) = (0x10, 0x20);
        let mut w = World { own, ..World::default() };
        assert!(w.runs(other, 4.0) && !w.runs(other, 1.5));
        let mode = |k: u8| {
            let mut d = hex("0018000000003f32e84e000000003f371b5b4561914842510f5b44447cb3000000000000000000000000");
            d[1] = k;
            Message { kind: n3::POSITION_UPDATE, identity: (0xc350, other), data: d }.frame(1)
        };
        w.add(&mode(n3::movement::WALK_MODE));
        assert!(!w.runs(other, 4.0));
        w.add(&mode(n3::movement::RUN_MODE));
        assert!(w.runs(other, 1.5));
        // (one's own goes by `own_walking`, not this)
        let mut d = hex("0018000000003f32e84e000000003f371b5b4561914842510f5b44447cb3000000000000000000000000");
        d[1] = n3::movement::WALK_MODE;
        w.add(&Message { kind: n3::POSITION_UPDATE, identity: (0xc350, own), data: d }.frame(1));
        assert!(!w.walk_modes.contains_key(&own));
    }

    /// The 16:55 capture's other players: Nihiltech (0x7b1a0022) sits and the server's 0x57 stands him up; he equips a weapon
    /// (0x83 naming it, place 6); his Fling Shot (`CharSecSpecAttack` 0x96, then `SpecialAttackInfo`) swings the special's class.
    #[test]
    fn others_stand_up_wield_and_swing_their_specials() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let (own, other) = (0x7b1a0021, 0x7b1a0022);
        let mut w = World { own, ..World::default() };
        w.add(&Message { kind: n3::POSITION_UPDATE, identity: (0xc350, other), data: hex("001e000000003f32e84e000000003f371b5b4561914842510f5b44447cb3000000000000000000000000") }.frame(1));
        assert_eq!(w.held_action(other), Some(0xd5));
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, other), data: hex("000000005700000000000000000000000000000000000000000000") }.frame(1));
        assert_eq!(w.held_action(other), None);
        w.weapon_templates.insert(0x25f1e6f5, 0x1dae3);
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, other), data: hex("0000000083000000000000c74a25f1e6f500000000000000060000") }.frame(1));
        assert_eq!(w.weapons.get(&(other, 6)), Some(&0x1dae3));
        w.add(&Message { kind: 0x51492120, identity: (0xc350, other), data: hex("000000c3507b1a670a00000096") }.frame(1));
        w.add(&Message { kind: 0x754f1115, identity: (0xc350, other), data: hex("000000000600000004ffffffff0000c3507b1a670a0000009600000000") }.frame(1));
        assert_eq!(w.swings[&other].3, mao_formats::item::special_class(0x96).unwrap().0);
        assert!(w.queued_specials.is_empty(), "the special is used by its attack");
        // (FUN_1003c7a6 names the special over the one who makes it, in the green of its colour 0xd)
        assert_eq!(w.combat_texts.iter().find(|t| t.0 == other), Some(&(other, "Fling Shot!".to_string(), 0xff00f000)));
        // (a gun's special: its rounds are marked at their notes, no blow is kept; the notes know whom it was at)
        assert!(w.special_blows.is_empty() && w.special_charged.is_empty());
        assert_eq!(w.attacks.get(&(other, 6)).map(|a| a.0), Some(0x7b1a670a));
    }

    /// One's own specials (the same `SpecialAttackInfo` with other skills): Brawl and Dimach keep their swing's class
    /// and swing their own item (FUN_1003c7a6: FUN_10068c19's), one's own as the server listed it and another's the
    /// item everyone has; each is named over the attacker but the bow's; a melee special's blow is kept for its swing's
    /// attack note (Brawl's two), or shown late when no note comes; Dimach's light starts with its swing.
    #[test]
    fn brawl_and_dimach_swing_their_own_item_and_keep_their_blow() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let (own, other) = (0x7b1a0021, 0x7b1a0022);
        let mut w = World { own, ..World::default() };
        let told = |w: &mut World, stat: u32| w.add(&Message { kind: 0x754f1115, identity: (0xc350, own), data: hex(&format!("000000000600000004ffffffff0000c3507b1a670a{stat:08x}00000000")) }.frame(1));
        told(&mut w, 142);
        assert_eq!(w.swings[&own].3, 0x23);
        assert_eq!(w.combat_texts.last(), Some(&(own, "Brawl!".to_string(), crate::specials::NAME_COLOUR)));
        assert_eq!((w.swing_item(own, 0x23), w.swing_item(other, 0x24), w.swing_item(own, 0xb), w.swing_item(own, 0x16)), (Some(0x11294), Some(0xa431), None, None));
        w.special_items.insert(142, 0x999);
        assert_eq!((w.swing_item(own, 0x23), w.swing_item(other, 0x23)), (Some(0x999), Some(0x11294)));
        // (the blow: at each of the two punches' notes, then no more)
        let blow = w.special_blow(own).unwrap();
        assert_eq!((blow.0, blow.1, blow.2), (crate::specials::Special::Brawl, 6, 0x7b1a670a));
        assert!(w.special_blow(own).is_some() && w.special_blow(own).is_none() && w.special_blow(other).is_none());
        assert!(w.special_charged.is_empty());
        // (Dimach: its light from the swing's start; with no note its blow is shown late, once)
        told(&mut w, 144);
        assert_eq!(w.swings[&own].3, 0x24);
        assert_eq!(w.special_charged.len(), 1);
        assert_eq!(w.special_charged[0].0, own);
        assert!(w.late_special_blows().is_empty(), "not yet late");
        w.special_blows.get_mut(&own).unwrap().4 = Instant::now().checked_sub(Duration::from_secs(2)).unwrap();
        let late = w.late_special_blows();
        assert_eq!(late.iter().map(|b| (b.0, b.1)).collect::<Vec<_>>(), vec![(own, crate::specials::Special::Dimach)]);
        assert!(w.late_special_blows().is_empty());
        // (told long ago: forgotten)
        w.special_blows.get_mut(&own).unwrap().4 = Instant::now().checked_sub(Duration::from_secs(4)).unwrap();
        w.late_special_blows();
        assert!(w.special_blows.is_empty());
        // (the bow's special swings its class and has no name; a burst is no blow)
        let named = w.combat_texts.len();
        told(&mut w, 121);
        assert_eq!((w.swings[&own].3, w.combat_texts.len()), (0x87, named));
        told(&mut w, 148);
        assert_eq!(w.combat_texts.last().map(|t| t.1.as_str()), Some("Burst!"));
        assert!(w.special_blows.is_empty());
        // (the rounds of a swing are counted from its first note; another swing starts again)
        let (a, b) = (Instant::now(), Instant::now().checked_sub(Duration::from_secs(1)).unwrap());
        assert_eq!([w.swing_round(own, a), w.swing_round(own, a), w.swing_round(own, a), w.swing_round(own, b), w.swing_round(other, a)], [0, 1, 2, 0, 0]);
    }

    /// The dynel flag 0x800: the captures' `CharacterAction` 0xa7 (all with parameter 2 zero) clears it, and equipping a weapon
    /// (0x83) in place 6 then empties place 0 (FUN_1006ac49); with the flag set (0xa7 with 1, or a full update's bit 21) place 0
    /// is kept.
    #[test]
    fn the_flag_0x800_keeps_the_weapon_in_place_zero() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let (own, other) = (0x7b1a0021, 0x7b1a0022);
        let mut w = World { own, ..World::default() };
        w.weapon_templates.insert(0x25f1e6f5, 0x1dae3);
        let equip = Message { kind: 0x5e477770, identity: (0xc350, other), data: hex("0000000083000000000000c74a25f1e6f500000000000000060000") }.frame(1);
        w.weapons.insert((other, 0), 0x1234);
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, other), data: hex("00000000a700000000000000000000000000000000000000000000") }.frame(1));
        w.add(&equip);
        assert_eq!((w.weapons.get(&(other, 6)), w.weapons.get(&(other, 0))), (Some(&0x1dae3), None));
        w.weapons.insert((other, 0), 0x1234);
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, other), data: hex("00000000a700000000000000000000000000000000000000010000") }.frame(1));
        assert!(w.weapon_flag.contains(&other));
        w.add(&equip);
        assert_eq!(w.weapons.get(&(other, 0)), Some(&0x1234));
    }

    /// The 15:05 capture's `PetToMaster`: command 1 with 0x0a for each pet (the names flash ten times), then command 2 for each
    /// (the flashing stops). Only to one's own character.
    #[test]
    fn pet_to_master_flashes_the_pets_names() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let own = 0x4bc82;
        let mut w = World { own, ..World::default() };
        let tell = |w: &mut World, to: u32, h: &str| w.add(&Message { kind: 0x0d381f02, identity: (0xc350, to), data: hex(h) }.frame(1));
        tell(&mut w, own, "010000c3507b1e6d64000000010000000a0000000000000000");
        tell(&mut w, own, "010000c3507b1e6d65000000010000000a0000000000000000");
        tell(&mut w, 0x4bc83, "010000c3507b1e6d66000000010000000a0000000000000000");
        assert_eq!(w.pet_flashes.iter().map(|(&p, &(n, _))| (p, n)).collect::<Vec<_>>(), vec![(0x7b1e6d64, 10), (0x7b1e6d65, 10)]);
        tell(&mut w, own, "010000c3507b1e6d6400000002000000000000000000000000");
        assert_eq!(w.pet_flashes.keys().copied().collect::<Vec<_>>(), vec![0x7b1e6d65]);
    }

    /// Sleeping and lounging: a seated character's `SocialActionCmd` 0x44 lays it down (`WaitState` 0xf, `sleep-ground` held),
    /// 0x45 lounges it (0x10, `lounging`); `CharacterAction` 0x57 then sits it up again (back to `ground-start`), and a second
    /// 0x57 stands it. (The social message as the captures' `3b290771`: a byte, the type 1, a word, the action.)
    #[test]
    fn sleeping_and_lounging_end_sitting_again() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let (own, other) = (0x7b1a0021, 0x7b1a0022);
        let mut w = World { own, ..World::default() };
        let sit = hex("001e000000003f32e84e000000003f371b5b4561914842510f5b44447cb3000000000000000000000000");
        let stand = || Message { kind: 0x5e477770, identity: (0xc350, other), data: hex("000000005700000000000000000000000000000000000000000000") }.frame(1);
        w.add(&Message { kind: n3::POSITION_UPDATE, identity: (0xc350, other), data: sit.clone() }.frame(1));
        w.add(&Message { kind: 0x3b290771, identity: (0xc350, other), data: hex("00000000010000000000000044") }.frame(1));
        assert_eq!((w.resting.get(&other), w.held_action(other)), (Some(&0xf), Some(0xed)));
        w.add(&stand());
        assert_eq!(w.held_action(other), Some(0xd5));
        w.add(&Message { kind: 0x3b290771, identity: (0xc350, other), data: hex("00000000010000000000000045") }.frame(1));
        assert_eq!(w.held_action(other), Some(0xef));
        w.add(&stand());
        w.add(&stand());
        assert_eq!(w.held_action(other), None);
        // (getting up by moving ends lounging too)
        w.add(&Message { kind: n3::POSITION_UPDATE, identity: (0xc350, other), data: sit }.frame(1));
        w.add(&Message { kind: 0x3b290771, identity: (0xc350, other), data: hex("00000000010000000000000045") }.frame(1));
        w.add(&Message { kind: n3::POSITION_UPDATE, identity: (0xc350, other), data: hex("0025000000003f32e84e000000003f371b5b4561914842510f5b44447cb3000000000000000000000000") }.frame(1));
        assert!(w.resting.is_empty() && w.held_action(other).is_none());
        // (`MAO_GAME`: the bodies have both)
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = std::sync::Arc::new(ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap());
        let mut chars = Characters::new(db).unwrap();
        for action in [0xed, 0xef] {
            assert!(chars.ensure_action_file(1, mao_formats::appearance::FEMALE, action).is_some(), "{action:#x}");
        }
    }

    /// The 08:42 capture's perk actions: each use is answered by `QueuePerk` with its delay (1 s, then 2 s), which runs the
    /// "Special" timer bar for that long.
    #[test]
    fn a_queued_perk_runs_the_special_timer() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let own = 0x4bc80;
        let mut w = World { own, ..World::default() };
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, own), data: hex("000000005000000000000000000000000000000002000000c80000") }.frame(1));
        assert_eq!(w.queued_perk, Some(200));
        let e = w.timers.get(0).unwrap().clone();
        assert_eq!((e.kind, e.first, e.second, e.flags), (crate::timers::SPECIAL, 200, 0, 0x1b));
        w.timers.tick(0.0, true);
        w.timer_bars.update(&mut w.timers);
        assert_eq!(w.timer_bars.shown(&w.timers), vec![(0, crate::timers::SPECIAL, 0.0)]);
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, own), data: hex("000000005000000000000000000000000000000000000000000000") }.frame(1));
        w.timer_bars.update(&mut w.timers);
        assert!(!w.timers.has(crate::timers::SPECIAL) && w.timer_bars.bars.is_empty());
    }

    /// The 08:42 capture's fight with two weapons (places 6 and 8): the server's echo of one's own `Attack` starts an attack
    /// timer per weapon (two bars, as the capture's screenshots show at the top left), each attack in a place (`AttackInfo`'s
    /// `WeaponSlot`) lets that weapon's held timer recharge, and `StopFight` takes the attack bars away.
    #[test]
    fn a_fight_runs_an_attack_timer_per_weapon() {
        use crate::timers::{ATTACK, HELD};
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let own = 0x4bc80;
        let mut w = World { own, ..World::default() };
        w.weapons.insert((own, 6), 1);
        w.weapons.insert((own, 8), 2);
        w.add(&Message { kind: 0x28494070, identity: (0xc350, own), data: hex("000000c3507b1d0e0000") }.frame(1));
        let slots = |w: &World| w.timers.entries.iter().flatten().filter(|e| e.kind == ATTACK).map(|e| e.tag).collect::<Vec<_>>();
        assert_eq!(slots(&w), vec![6, 8]);
        w.timer_bars.update(&mut w.timers);
        assert_eq!(w.timer_bars.bars.iter().map(|b| b.place).collect::<Vec<_>>(), vec![0, 1]);
        // (held after its first phase, the weapon in place 8 recharges once its attack comes)
        let p8 = w.timers.find(ATTACK, 8).unwrap();
        w.timers.entries[p8].as_mut().unwrap().flags = (w.timers.entries[p8].as_ref().unwrap().flags | HELD) & !crate::timers::RUNNING;
        w.add(&Message { kind: 0x46002f16, identity: (0xc350, own), data: hex("0000000738ffffffff000000080000c3507b1d0e00000000000000000300000000") }.frame(1));
        assert_eq!(w.timers.get(p8).unwrap().flags & HELD, 0);
        w.add(&Message { kind: 0x4a41203e, identity: (0xc350, own), data: hex("0000000001") }.frame(1));
        w.timer_bars.update(&mut w.timers);
        assert!(w.timer_bars.bars.is_empty() && w.timers.attacks_stopped);
        assert_eq!(slots(&w).len(), 2, "the entries stay");
    }

    /// The 16:55 capture's `/sneak` at Arete Landing: the server names each creature that sees the character (0x9b), then puts
    /// it in the sneak mode (0xa2).
    #[test]
    fn sneaking_tells_who_detected_the_character() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let own = 0x7b1a0021;
        let mut w = World { own, ..World::default() };
        w.names.insert(0x7b08289d, ("Patrolling Guard".into(), false));
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, own), data: hex("000000009b000000000000c3507b08289d00000000000000000000") }.frame(1));
        // (one the client does not know says nothing)
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, own), data: hex("000000009b000000000000c3507b08293800000000000000000000") }.frame(1));
        assert_eq!(w.game_lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), vec!["You have been detected by Patrolling Guard!"]);
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, own), data: hex("00000000a200000000000000000000000000000000000000000000") }.frame(1));
        assert!(w.sneaking.contains(&own));
    }

    /// The server takes a character out of the sneak mode (`CharacterAction` 0xad, as it does when an attack from hiding
    /// breaks the hiding): one's own sends the movement that leaves the mode, another's just stands up from it, and one
    /// that is not sneaking has nothing done.
    #[test]
    fn the_server_ends_a_characters_sneaking() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let (own, other) = (0x7b1a0021, 0x7b1a0044);
        let mut w = World { own, ..World::default() };
        let told = |w: &mut World, id: u32, action: &str| w.add(&Message { kind: 0x5e477770, identity: (0xc350, id), data: hex(&format!("00000000{action}00000000000000000000000000000000000000000000")) }.frame(1));
        // (not sneaking: nothing to leave)
        told(&mut w, own, "ad");
        assert!(!w.sneak_left && w.sneaking.is_empty());
        told(&mut w, own, "a2");
        told(&mut w, other, "a2");
        assert!(w.sneaking.contains(&own) && w.sneaking.contains(&other));
        told(&mut w, other, "ad");
        assert!(!w.sneaking.contains(&other) && w.sneaking.contains(&own) && !w.sneak_left);
        told(&mut w, own, "ad");
        assert!(!w.sneaking.contains(&own) && w.sneak_left);
    }

    /// A character announced with programs running on it has each one's own lists started on it (FUN_10051c0c →
    /// FUN_100517f3), as one cast in view has. The camp boss of 2026-12-22 ("Avenger Ordo of the Outcast", `Scale` 136):
    /// 160067 adds 100 to its scale (a 0xcf35) and 160074 makes an effect with no end on it (a 0xcf26, duration -1); the
    /// update's own byte for the scale's modifier is the same 100. Announced again, nothing is started twice; the program
    /// taken off, its part of the scale goes with it.
    #[test]
    fn a_full_updates_listed_programs_start_on_the_character() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let boss = 0x7bbe40f0;
        let mut w = World { own: 0x7b1a0021, ..World::default() };
        let spell = |kind: u32, stats: &[(i32, i32)]| mao_formats::spell::Spell { kind, stats: stats.to_vec(), ..Default::default() };
        let program = |s: mao_formats::spell::Spell| Arc::new(Program { line: crate::combat::NanoLine::of(0, |_| None), start: vec![(vec![s.clone()], false)], end: vec![(vec![s], true)] });
        w.programs.insert(160067, program(spell(0xcf35, &[(3, 1), (4, 0), (32, 1), (35, 9), (0, 360), (39, 100)])));
        w.programs.insert(160074, program(spell(0xcf26, &[(3, 1), (4, 0), (32, 1), (35, 9), (39, 43756), (49, -1), (50, 100)])));
        let announce_bytes = hex("003a032a4a4300000227448e821841c7719544d449b800000000bd5755bb800000003f7fa55f000005cb1c4176656e676572204f72646f206f6620746865204f75746361737400100812010000000012000000003259a100000095f30088001f000000001c80000000000000000000000003010001000100010001000000020000ab6400000bd30000cf1b000271430000000000002710000027100000cf1b0002714a000000000000271000002710000017a6000000000000000000000000000000010000000000000000000000020000000000000000000000030000000000000000000000040000000000000000000003f10000000000");
        let announce = Message { kind: n3::ENTITY_INFO, identity: (0xc350, boss), data: announce_bytes.clone() }.frame(1);
        assert_eq!(w.body_scale(boss), 100);
        w.add(&announce);
        assert_eq!((w.infos[&boss].scale, w.infos[&boss].scale_modifier), (Some(136), Some(100)));
        assert_eq!(w.body_scale(boss), 236);
        assert_eq!(w.spell_effects_made, vec![(boss, 43756, None)]);
        // (announced again while known: the programs already running on it are not started again)
        w.add(&announce);
        assert_eq!((w.body_scale(boss), w.spell_effects_made.len()), (236, 1));
        // (the `Buff` that takes the first one off: its list runs ending, and the 100 is taken away)
        w.add(&Message { kind: 0x39343c68, identity: (0xc350, boss), data: hex("0000000000000000027143") }.frame(1));
        assert_eq!(w.body_scale(boss), 136);
        // (announced once more, the program that was taken off is started as a new one; then gone, `Despawn`, with what
        // was added to it, and announced anew: started anew)
        w.add(&announce);
        assert_eq!((w.body_scale(boss), w.spell_effects_made.len()), (236, 1));
        w.add(&Message { kind: 0x36510078, identity: (0xc350, boss), data: vec![1] }.frame(1));
        assert!(w.scale_mods.is_empty() && w.others_nanos.is_empty());
        w.add(&announce);
        assert_eq!((w.body_scale(boss), w.spell_effects_made.len()), (236, 2));
        // (one's own character's listed programs are its list's, as before: nothing is started here)
        let own = w.own;
        w.add(&Message { kind: n3::ENTITY_INFO, identity: (0xc350, own), data: announce_bytes.clone() }.frame(1));
        assert_eq!((w.scale_mods.contains_key(&own), w.spell_effects_made.len()), (false, 2));
    }

    /// A line of sight that nothing blocks (the special attack tests).
    pub(super) fn clear(_: [f32; 3], _: [f32; 3]) -> bool {
        true
    }

    /// CMB-022: the special's last check is the line of sight (FUN_10058e4f): from the attacker's eyes to the target's,
    /// 1.6 above their places; blocked, or with no place known for the target, `Feedback_NoLineOfSight` is the only line.
    #[test]
    fn a_special_needs_a_line_of_sight() {
        let own = 0x4bc80;
        let mut w = World { own, specials_told: Some(vec![148]), ..World::default() };
        w.objects.insert(own, [10.0, 2.0, 20.0]);
        let seen = std::cell::Cell::new(None);
        let wall = |a: [f32; 3], b: [f32; 3]| {
            seen.set(Some((a, b)));
            false
        };
        assert_eq!(w.special_refusal(148, Some(9), &clear), Some(vec![crate::feedback::plain("Feedback_NoLineOfSight")]), "no place for the target");
        w.objects.insert(9, [13.0, 1.0, 20.0]);
        assert_eq!(w.special_refusal(148, Some(9), &clear), None);
        assert_eq!(w.special_refusal(148, Some(9), &wall), Some(vec![crate::feedback::plain("Feedback_NoLineOfSight")]));
        assert_eq!(seen.get(), Some(([10.0, 3.6, 20.0], [13.0, 2.6, 20.0])), "from the attacker's eyes to the target's");
    }

    /// CMB-039: a nano's target as FUN_1004fbe4 checks it: nothing selected is oneself; an item, nothing there, a vehicle, an
    /// NPC that is not one's pet each have their line; the range cut to metres, then the line of sight, then the gap itself
    /// (FUN_1004ed2f).
    #[test]
    fn a_nano_needs_a_character_in_reach_and_in_sight() {
        let own = 0x4bc80;
        let mut w = World { own, ..World::default() };
        w.objects.insert(own, [10.0, 2.0, 20.0]);
        // (no such nano: not hostile, no requirements, for anyone, no range)
        let nano = 0xffff_fff0;
        let plain = |name: &str| Some(vec![crate::feedback::plain(name)]);
        let blocked = |_: [f32; 3], _: [f32; 3]| false;
        assert_eq!(w.nano_target_refusal(nano, None, &clear), None, "nothing selected: cast on oneself");
        assert_eq!(w.nano_target_refusal(nano, Some(9), &clear), plain("Feedback_UnableToExecuteNanoprogramTargetNotFound"));
        w.item_dynels.insert(8, (0, 1));
        assert_eq!(w.nano_target_refusal(nano, Some(8), &clear), plain("Feedback_YouCantExecuteNanoprogramsOnItems"));
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let base = Message { kind: n3::ENTITY_INFO, identity: (0xc350, 1), data: hex("003a04206aca0000021c43f5f0c7410028f643dc31c6000000003f38bec4000000003f31371600000741094d6f7068696e673400001812410001000100000f7e00000000") }.entity_info().unwrap();
        // (a player of one's own side two metres away: the bodies touch, the gap is nothing. With no districts both are in
        // fight mode 2, where a friendly nano goes to one's own side only)
        w.stats.insert(33, base.side as i64);
        w.infos.insert(9, base.clone());
        w.names.insert(9, ("Someone".into(), true));
        w.objects.insert(9, [12.0, 2.0, 20.0]);
        assert_eq!(w.nano_target_refusal(nano, Some(9), &clear), None);
        assert_eq!(w.nano_target_refusal(nano, Some(9), &blocked), plain("Feedback_TargetNotInLineOfSight"));
        w.objects.insert(9, [12.5, 2.0, 20.0]);
        assert_eq!(w.nano_target_refusal(nano, Some(9), &blocked), plain("Feedback_TargetNotInLineOfSight"), "cut to 0 m, the range passes first");
        assert_eq!(w.nano_target_refusal(nano, Some(9), &clear), plain("Feedback_TargetIsOutsideRange"));
        w.objects.insert(9, [13.0, 2.0, 20.0]);
        assert_eq!(w.nano_target_refusal(nano, Some(9), &blocked), plain("Feedback_TargetOutOfRangeForNanoprogram"));
        w.objects.insert(9, [12.0, 2.0, 20.0]);
        w.others_stats.entry(9).or_default().insert(0x296, 1);
        assert_eq!(w.nano_target_refusal(nano, Some(9), &clear), plain("Feedback_YouCantUseOnVehicles"));
        // (an NPC: a nano that is not hostile only on one's own pet)
        w.infos.insert(5, base.clone());
        w.names.insert(5, ("Creature".into(), false));
        w.objects.insert(5, [11.0, 2.0, 20.0]);
        assert_eq!(w.nano_target_refusal(nano, Some(5), &clear), plain("Feedback_MolecularStructurePreventsUse"));
        w.pets.insert(1, (0, 5));
        assert_eq!(w.nano_target_refusal(nano, Some(5), &clear), None);
        // (a player of the other side, both in fight mode 2: FUN_1004ed2f's opposite side)
        w.stats.insert(33, base.side as i64 + 1);
        w.others_stats.entry(9).or_default().remove(&0x296);
        assert_eq!(w.nano_target_refusal(nano, Some(9), &clear), plain("Feedback_YouAreNotAllowedToExecuteFriendlyOnOppositeSide"));
        // (on a battlestation the side does not count, the battle's team does: stat 0x29c alike)
        w.playfield = 0x111c;
        w.stats.insert(0x29c, 1);
        w.others_stats.entry(9).or_default().insert(0x29c, 1);
        assert_eq!(w.nano_target_refusal(nano, Some(9), &clear), None);
        w.others_stats.entry(9).or_default().insert(0x29c, 2);
        assert_eq!(w.nano_target_refusal(nano, Some(9), &clear), plain("Feedback_YouAreNotAllowedToExecuteFriendlyOnOppositeSide"));
    }

    /// CMB-022: a fear (spell 0xcf81) on one's own character sets its byte +0x21d, and the special attacks go nowhere without
    /// a word (0x100281fc's first check) until the list ends; the fear's own line is told. Search is not asked about it.
    #[test]
    fn a_feared_character_sends_no_special() {
        let own = 0x4bc80;
        let mut w = World { own, specials_told: Some(vec![148]), ..World::default() };
        w.objects.insert(own, [10.0, 2.0, 20.0]);
        w.objects.insert(9, [13.0, 1.0, 20.0]);
        let me = (crate::requirements::CHARACTER, own);
        w.spell_outcomes(vec![(me, crate::spelllist::Outcome::Control { state: 1, begin: true, told: true })]);
        assert_eq!(w.special_refusal(148, Some(9), &clear), Some(Vec::new()));
        assert_eq!(w.special_refusal(crate::actions::SEARCH, None, &clear), None);
        assert!(w.game_lines.iter().any(|l| l.text == crate::feedback::plain("Feedback_FearActivated")));
        assert!(!w.own_stunned(), "flag 4 still lets it move");
        w.spell_outcomes(vec![(me, crate::spelllist::Outcome::Control { state: 1, begin: false, told: false })]);
        assert_eq!(w.special_refusal(148, Some(9), &clear), None);
    }

    /// A special at an item (FUN_10069a9f's `SimpleItem_t` branch): refused unless the item's flags have 0x10000000; the
    /// character's own checks (swimming and the rest) are not asked of it.
    #[test]
    fn a_special_at_an_item_asks_the_items_flags() {
        let own = 0x4bc80;
        let mut w = World { own, specials_told: Some(vec![148]), ..World::default() };
        w.objects.insert(own, [10.0, 2.0, 20.0]);
        w.objects.insert(0x77, [13.0, 1.0, 20.0]);
        w.item_dynels.insert(0x77, (0, 0));
        assert_eq!(w.special_refusal(148, Some(0x77), &clear), Some(vec![crate::feedback::plain("Feedback_YouCantAttackThisItem")]));
        w.item_dynels.insert(0x77, (0x1000_0000, 0));
        w.swimming.insert(own);
        assert_eq!(w.special_refusal(148, Some(0x77), &clear), None);
    }

    /// A special attack is refused as the original refuses it: one not in the list, one whose skill the server has
    /// locked (`SpecialUsed`, until `SpecialAvailable`), one at oneself or at the dead; with no target nothing is said.
    #[test]
    fn a_special_is_refused_as_the_original_refuses_it() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let own = 0x4bc80;
        let mut w = World { own, specials_told: Some(vec![142, 144, 148]), ..World::default() };
        w.objects.insert(own, [0.0; 3]);
        w.objects.insert(9, [1.0, 0.0, 0.0]);
        assert_eq!(w.special_refusal(148, Some(9), &clear), None);
        assert_eq!(w.special_refusal(148, None, &clear), Some(vec![]));
        assert!(matches!(w.special_refusal(150, Some(9), &clear), Some(l) if !l.is_empty()), "fling shot is not in the list");
        assert!(matches!(w.special_refusal(148, Some(own), &clear), Some(l) if !l.is_empty()));
        w.dead.insert(9, (0, Instant::now()));
        assert!(matches!(w.special_refusal(148, Some(9), &clear), Some(l) if !l.is_empty()));
        w.dead.clear();
        // (the user's log of 2026-11-15: `SpecialUsed`, stat 0x8c (140) for 0x3c seconds; then `SpecialAvailable`)
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, own), data: hex("00000000aa0000000000000000000000000000008c0000003c0000") }.frame(1));
        assert!(w.special_locks.contains_key(&140));
        // (the claims wait for that lock; told again, it does not start anew; 0x14 makes it longer)
        assert!(w.claims_refusal().is_some());
        let until = w.special_locks[&140];
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, own), data: hex("00000000aa0000000000000000000000000000008c000000780000") }.frame(1));
        assert_eq!(w.special_locks[&140], until);
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, own), data: hex("00000000140000000000000000000000000000008c0000000a0000") }.frame(1));
        let left = w.skill_lock_left(140).unwrap();
        assert!((69.0..=70.0).contains(&left), "{left}");
        // (a perk's lock as the 2026-10-31 capture has it, #8206 and #8480: the number 0xc9 for 0x19 seconds, then free)
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, own), data: hex("00000000cf000000000000000000000000000000c9000000190000") }.frame(1));
        assert_eq!(w.perk_locks.get(&0xc9).map(|l| l.1), Some(25.0));
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, own), data: hex("00000000ce00000000000000000000000000000000000000c90000") }.frame(1));
        assert!(w.perk_locks.is_empty());
        // (0xfc: every perk lock goes)
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, own), data: hex("00000000cf000000000000000000000000000000c9000000190000") }.frame(1));
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, own), data: hex("00000000fc00000000000000000000000000000000000000000000") }.frame(1));
        assert!(w.perk_locks.is_empty() && w.stats.get(&577) == Some(&0));
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, own), data: hex("00000000aa000000000000000000000000000000940000001e0000") }.frame(1));
        assert!(matches!(w.special_refusal(148, Some(9), &clear), Some(l) if !l.is_empty()), "burst is locked");
        assert_eq!(w.special_refusal(142, Some(9), &clear), None);
        let lines = w.game_lines.len();
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, own), data: hex("00000000a400000000000000000000000000000000000000940000") }.frame(1));
        assert_eq!(w.special_refusal(148, Some(9), &clear), None);
        assert_eq!(w.game_lines.len(), lines + 1);
        // (Search: its own skill's lock, 0x88; Reload: only that it is in the list)
        assert_eq!(w.special_refusal(crate::actions::SEARCH, None, &clear), None);
        assert!(matches!(w.special_refusal(crate::actions::RELOAD, None, &clear), Some(l) if !l.is_empty()));
    }

    /// `SetPos` as the 16:55 capture has it for a creature (19 bytes): the place follows a lead byte; the client's own
    /// character is put there too.
    #[test]
    fn set_pos_puts_a_character_down() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let own = 7;
        let mut w = World { own, ..World::default() };
        w.entities.insert(0x7b1a6433, ([1.0, 2.0, 3.0], 0));
        w.add(&Message { kind: 0x195e496e, identity: (0xc350, 0x7b1a6433), data: hex("00455fb8e84100e148445068c4010000000000") }.frame(1));
        let p = w.entities[&0x7b1a6433].0;
        assert!((p[0] - 3579.557).abs() < 0.01 && (p[1] - 8.055).abs() < 0.01 && (p[2] - 833.637).abs() < 0.01, "{p:?}");
        assert!(w.own_teleport.is_none());
        w.add(&Message { kind: 0x195e496e, identity: (0xc350, own), data: hex("00455fb8e84100e148445068c4010000000000") }.frame(1));
        assert_eq!(w.own_teleport.map(|t| t.0), Some(p));
        assert!(w.game_lines.is_empty());
    }

    /// An item the server moves out of a corpse to the character takes the backpack's first free place, and with a
    /// backpack that is full in the client's list it is not taken in (the original's FUN_1004ac4b returns there too).
    #[test]
    fn a_looted_item_takes_a_free_place_or_none() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let own = 0x4deb97f9;
        let entry = |slot: u32| inventory::Entry { slot, flags: 0, count: 1, container: (0, 0), low_id: 1, high_id: 1, quality: 1, extra: 0 };
        let mut w = World { own, ..World::default() };
        w.worn = (inventory::BACKPACK_FIRST..inventory::BACKPACK_FIRST + crate::gear::PACK_SLOTS - 1).map(entry).collect();
        w.loots = vec![Loot { identity: (0xc76a, 0x1052004), handle: 0x71, entries: vec![entry(0), entry(1)] }];
        // (the user's log of 2026-11-15: from the container of handle 0x71, place 1, to the character, no place named)
        w.add(&Message { kind: CONTAINER_ADD_ITEM, identity: (0xc350, own), data: hex("000000006b007100010000c3504deb97f90000006f") }.frame(1));
        assert_eq!(w.worn.len() as u32, crate::gear::PACK_SLOTS);
        assert_eq!(w.worn.last().map(|e| e.slot), Some(inventory::BACKPACK_FIRST + crate::gear::PACK_SLOTS - 1));
        assert_eq!(w.loots.first().map(|l| l.entries.len()), Some(1));
        // (the backpack is full now: the next one leaves the corpse and is not taken in)
        w.add(&Message { kind: CONTAINER_ADD_ITEM, identity: (0xc350, own), data: hex("000000006b007100000000c3504deb97f90000006f") }.frame(1));
        assert_eq!(w.worn.len() as u32, crate::gear::PACK_SLOTS);
        assert_eq!(w.loots.first().map(|l| l.entries.len()), Some(0));
    }

    /// A city's signals (made up to the original's readers: no capture has one): the controller's session opens with
    /// code 5, takes the server's word while it lasts and ends with code 7 or with the playfield; what comes outside
    /// a session is not kept; the houses' changes reach the list the scene is made from.
    #[test]
    fn a_citys_signals_open_the_session_and_change_the_houses() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let own = 0x4deb97f9;
        let mut w = World { own, ..World::default() };
        let tell = |w: &mut World, body: &str| w.add(&Message { kind: mao_net::city::TRANSPORT_SIGNAL, identity: (0xc350, own), data: hex(body) }.frame(1));
        let city = "0000c4190000c0000020e1660000c79e0000177a";
        // (the charge before any session: not heard)
        tell(&mut w, "000000000f3f000000");
        assert!(w.city.is_none() && !w.city_changed);
        tell(&mut w, &format!("0000000005{city}0000c3504deb97f9000000020000000300000000000641206e616d65"));
        let s = w.city.clone().expect("the session");
        assert_eq!((s.gui_type, s.lease, s.org.as_str(), s.city.city), (2, 3, "A name", (0xc419, 0xc000)));
        assert!(std::mem::take(&mut w.city_changed));
        tell(&mut w, "000000000f3f000000");
        tell(&mut w, "000000000e00000001ffffffff");
        tell(&mut w, "000000000a00e4e1c0");
        let s = w.city.clone().unwrap();
        assert_eq!((s.charge, s.cloak, s.cloak_possible, s.upkeep), (0.5, 1, true, 15_000_000));
        assert!(std::mem::take(&mut w.city_changed));
        // (a second opening while one is open is not taken)
        tell(&mut w, &format!("0000000005{city}0000c3504deb97f90000000200000001000000000000"));
        assert_eq!(w.city.as_ref().map(|s| s.lease), Some(3));
        tell(&mut w, &format!("0000000007{city}"));
        assert!(w.city.is_none() && std::mem::take(&mut w.city_changed));
        // (a house built, its demolishing begun, the house gone)
        tell(&mut w, "00000000024459000040a0000044a000000000010e00000f4268006a0003");
        assert_eq!((w.houses.len(), w.houses[0].tile(), w.houses[0].flag), (1, (217, 320), false));
        assert!(std::mem::take(&mut w.houses_changed));
        tell(&mut w, "0000000008000000d900000140");
        assert!(w.houses[0].flag);
        tell(&mut w, "0000000009000000d900000140");
        assert!(w.houses.is_empty() && w.houses_changed);
    }

    /// `MAO_GAME`: the org headquarters' doors (playfield 4349) by the runs of its playfield message (the user's log of
    /// 2026-11-15): each of the server's ids is the table record its run names, and has that record's number, which is
    /// not its place in the run of ids. The numbers are the doors' the scene draws and the rooms' doorways know.
    #[test]
    fn an_owned_buildings_doors_take_their_table_records_numbers() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap();
        let mut w = World::default();
        w.instance_runs = vec![(0xc73d, 0, 4, 0x5968636d), (0xc748, 4, 1, 0x10c86e88), (0xc73d, 5, 2, 0x59686371), (0xc748, 7, 1, 0x10c86e89), (0xc73d, 8, 1, 0x59686373), (0xc748, 9, 2, 0x10c86e8a), (0xc73d, 11, 1, 0x59686374)];
        w.set_static_props(crate::static_props(&db, 4349));
        for id in 0x10c86e88..=0x10c86e8bu32 {
            w.door_ids.insert(id);
        }
        // (the lounge's door, the auditorium's, the way out and the lobby's inner door)
        assert_eq!([0x10c86e88u32, 0x10c86e89, 0x10c86e8a, 0x10c86e8b].map(|id| w.door_number(id)), [Some(3), Some(2), Some(0), Some(1)]);
        // (the way out's door stands at the lobby's outer end)
        let at = w.door_slots[&0].1;
        assert!((at[0] - 205.0).abs() < 0.1 && (at[2] - 120.0).abs() < 0.1, "{at:?}");
        // (without the runs the ids count along: the old rule, still an instance's without them)
        w.instance_runs.clear();
        assert_eq!(w.door_number(0x10c86e8a), Some(2));
    }

    /// A grid exit's list of places (the head of the one in the user's log of 2026-11-15, the rest made up to the
    /// layout's lengths): kept for the teleport target window, its token for the answer.
    #[test]
    fn a_grid_exits_places_are_kept_for_the_window() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let own = 0x4deb97f9;
        let mut w = World { own, ..World::default() };
        let mut data = hex("01000007e20000177a0000c4190000c0000012436974792047726964");
        data.extend_from_slice(b"123456789");
        data.extend_from_slice(&hex("00000000000000006100000004deadbeef"));
        w.add(&Message { kind: mao_net::grid::DESTINATION_SELECT, identity: (0xc350, own), data }.frame(1));
        let list = w.grid_list.take().expect("the list");
        assert_eq!(list.entries.iter().map(|d| (d.playfield, d.identity)).collect::<Vec<_>>(), [(6010, (0xc419, 0xc000))]);
        assert_eq!(w.grid_token, hex("deadbeef"));
        let names = [(6010, "A city's playfield".to_string())].into_iter().collect();
        let rows = crate::teleport::rows(&list, &names);
        assert_eq!((rows[0].location.as_str(), rows[0].playfield_name.as_str()), ("City Grid123456789", "A city's playfield"));
        // (one that does not read leaves the last list's token alone and brings no window up)
        w.add(&Message { kind: mao_net::grid::DESTINATION_SELECT, identity: (0xc350, own), data: hex("0100000001") }.frame(1));
        assert!(w.grid_list.is_none());
        assert_eq!(w.grid_token, hex("deadbeef"));
    }

    /// A city playfield's list of houses (the start of the user's log of 2026-11-15, one house of its eighty): kept for
    /// the scene, and marked as changed once.
    #[test]
    fn a_citys_houses_are_kept_for_the_scene() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let mut w = World { own: 7, ..World::default() };
        let list = Message { kind: mao_net::landcontrol::ALL_CITIES, identity: (0x9c50, 0x20e129), data: hex("01001d000000014459000040a00000449900000000005a00000f4268006a0000") };
        w.add(&list.frame(1));
        assert!(w.houses_changed);
        assert_eq!(w.houses.iter().map(|h| (h.position, h.rotation, h.template.1)).collect::<Vec<_>>(), [([868.0, 5.0, 1224.0], 90, 0x6a0000)]);
        // (the same list again changes nothing; a playfield without houses takes them away)
        w.houses_changed = false;
        w.add(&list.frame(1));
        assert!(!w.houses_changed);
        w.add(&Message { kind: mao_net::landcontrol::ALL_CITIES, identity: (0x9c50, 0x28f), data: hex("010000") }.frame(1));
        assert!(w.houses_changed && w.houses.is_empty());
    }

    /// An `InventoryUpdate` that names the character itself (the 16:55 capture's first, cut to one item; a claimed daily
    /// reward brings one): the character's items anew, and no container's window.
    #[test]
    fn the_characters_own_list_is_no_container() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let own = 0x7b1a0021;
        let mut w = World { own, ..World::default() };
        let entry = |slot: u32| inventory::Entry { slot, flags: 0, count: 1, container: (0, 0), low_id: 1, high_id: 1, quality: 1, extra: 0 };
        w.worn = vec![entry(64), entry(65)];
        let list = |handle: &str| hex(&format!("010000005e00000003000007e200000006000200010000c74a25f1e6f40001dae30001dae300000001000000000000c3507b1a0021{handle}00000000"));
        w.add(&Message { kind: INVENTORY_UPDATE, identity: (0xc350, own), data: list("00000068") }.frame(1));
        assert!(w.loots.is_empty() && !w.loot_changed);
        assert_eq!(w.worn.len(), 1);
        assert_eq!(w.inventory.as_ref().map(Vec::len), Some(1));
        // (the overflow's list leaves the inventory alone and opens its own window, with the game's line for it)
        w.worn = vec![entry(64), entry(65)];
        w.add(&Message { kind: INVENTORY_UPDATE, identity: (0xc350, own), data: list("0000006e") }.frame(1));
        assert_eq!(w.worn.len(), 2);
        assert_eq!(w.loots.first().map(|l| (l.identity, l.entries.len())), Some(((crate::loot::OVERFLOW, own), 1)));
        assert!(w.loot_changed && w.game_lines.len() == 1);
        // (nothing is worn meanwhile; the server's move of the item, named by its place there, brings it in)
        let place = w.overflow[0].slot;
        assert!(w.overflow.iter().any(|e| e.slot == 0) == (place == 0));
        w.add(&Message { kind: CONTAINER_ADD_ITEM, identity: (0xc350, own), data: hex(&format!("000000006e{place:08x}0000006e{own:08x}0000006f")) }.frame(1));
        assert!(w.overflow.is_empty());
        assert_eq!(w.worn.len(), 3);
        assert_eq!(w.loots.first().map(|l| l.entries.len()), Some(0));
    }

    /// The 16:55 capture's sale: `InventoryUpdated` to the shop and to the character; only the character's refreshes the inventory.
    #[test]
    fn inventory_updated_refreshes_ones_own_inventory() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let own = 0x7b1a0021;
        let mut w = World { own, ..World::default() };
        w.add(&Message { kind: 0x485e7202, identity: (0xc75b, 0x1324d835), data: hex("0000000005") }.frame(1));
        assert!(w.inventory.is_none());
        w.add(&Message { kind: 0x485e7202, identity: (0xc350, own), data: hex("0000000005") }.frame(1));
        assert!(w.inventory.is_some());
    }

    /// The 15:05 capture's cancelled logout: the server's `StopLogout` (0x7a) takes the logout bar away and says so.
    #[test]
    fn stop_logout_ends_the_logout_bar() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let own = 0x4bc82;
        let mut w = World { own, ..World::default() };
        *crate::ui::CAMP.lock().unwrap() = Some(Instant::now());
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, own), data: hex("000000007a00000000000000000000000000000000000000000000") }.frame(1));
        assert!(crate::ui::CAMP.lock().unwrap().is_none());
        assert_eq!(w.game_lines.len(), 1);
        // (again, with no bar: nothing more to say)
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, own), data: hex("000000007a00000000000000000000000000000000000000000000") }.frame(1));
        assert_eq!(w.game_lines.len(), 1);
    }

    #[test]
    fn an_attack_swings_the_weapon_the_server_said_is_held() {
        // (a captured WeaponItemFullUpdate: owner 0x630193db holds template 301709 in place 6; then that owner's AttackInfo)
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let mut w = World::default();
        let weapon = Message { kind: 0x3b1d2268, identity: (0xc74a, 0x1f6bdd5c), data: hex("000000000b0000c350630193db0000028f000f424f00000000010600001f8800000000000004210000001700049a8d000002bd00000001000002be00049a8d000002bf00049a8d0000019c000000010000001a0000001000000000") };
        w.add(&weapon.frame(1));
        assert_eq!(w.weapons.get(&(0x630193db, 6)), Some(&301709));
        let attack = Message { kind: 0x46002f16, identity: (0xc350, 0x630193db), data: hex("0000000008ffffffff000000060000c3500004bc80000000000000000300000000") };
        w.add(&attack.frame(1));
        let (slot, _, pick, class) = w.swings[&0x630193db];
        // (CMB-006: the variant is picked by the CRT's rand(), seeded 1: 41, then 18467)
        assert_eq!((slot, pick, class), (6, 41, 0xb));
        w.add(&attack.frame(1));
        assert_eq!(w.swings[&0x630193db].2, 18467);
        // (drawn as another body, a polymorph's, the attacker swings with no weapon item: the body's own swing)
        assert_eq!(w.body_swing(0x630193db).map(|s| (s.0, s.1, s.3, s.4)), Some((0, 6, 18467, 0xb)));
        assert_eq!(w.body_swing(7), None);
        // (a captured Attack: the player 0x4bc80 attacks 0x7b017c2a; its StopFight ends it)
        w.add(&Message { kind: 0x28494070, identity: (0xc350, 0x4bc80), data: hex("000000c3507b017c2a00") }.frame(1));
        assert_eq!(w.fighting.get(&0x4bc80), Some(&0x7b017c2a));
        w.add(&Message { kind: 0x4a41203e, identity: (0xc350, 0x4bc80), data: hex("0000000001") }.frame(1));
        assert!(!w.fighting.contains_key(&0x4bc80));
        // (a captured death: 0x7b017c2a dies kneeling, 500, and is despawned ten seconds on; it stays lying there as its
        // corpse, announced where it fell, until the corpse goes)
        w.entities.insert(0x7b017c2a, ([277.1, 8.1, 278.3], 0));
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, 0x7b017c2a), data: hex("000000006300000000000000000000000000000000000001f40000") }.frame(1));
        assert_eq!(w.dead.get(&0x7b017c2a).map(|d| d.0), Some(500));
        w.add(&Message { kind: 0x4f474e05, identity: (0xc76a, 0x103b002), data: hex("00000000080000000b0000000000000000438a90bd410228f6438b24b000000000") }.frame(1));
        assert_eq!(w.corpses.get(&0x7b017c2a), Some(&0x103b002));
        w.add(&Message { kind: 0x36510078, identity: (0xc350, 0x7b017c2a), data: hex("00") }.frame(1));
        assert!(w.dead.contains_key(&0x7b017c2a) && w.entities.contains_key(&0x7b017c2a));
        assert_eq!(w.used(0xc350, 0x7b017c2a), (0xc76a, 0x103b002));
        w.add(&Message { kind: 0x36510078, identity: (0xc76a, 0x103b002), data: hex("00") }.frame(1));
        assert!(!w.dead.contains_key(&0x7b017c2a) && !w.entities.contains_key(&0x7b017c2a));
        // (one that died twelve metres from where its corpse comes, as a creature running at the player was: the corpse
        // names it in its stats 415 and 416, and it is that corpse's body, put where the corpse is)
        let die = "000000006300000000000000000000000000000000000001f70000";
        w.entities.insert(0x7b577b58, ([265.0, 8.1, 278.3], 0));
        w.names.insert(0x7b577b58, ("32-V Docker".into(), false));
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, 0x7b577b58), data: hex(die) }.frame(1));
        let corpse = "00000000080000000b0000000000000000438a90bd410228f6438b24b000000000000000000000000000000000000000000000000000000000000000000fc40000019f0000c350000001a07b577b580000002a0000170c";
        w.add(&Message { kind: 0x4f474e05, identity: (0xc76a, 0x103e829), data: hex(corpse) }.frame(1));
        assert_eq!(w.corpses.get(&0x7b577b58), Some(&0x103e829));
        assert!((w.entities[&0x7b577b58].0[0] - 277.13).abs() < 0.01);
        assert_eq!(w.names[&0x7b577b58].0, "Remains of 32-V Docker");
        // (CMB-009: a hit told about it until its own despawn names the one that died, as the original's dynel keeps its
        // name, FUN_10012c3e; after the despawn the body is the corpse's alone)
        assert!(matches!(w.who(0x7b577b58), crate::feedback::Who::Named("32-V Docker", false)));
        w.add(&Message { kind: 0x36510078, identity: (0xc350, 0x7b577b58), data: hex("00") }.frame(1));
        assert!(matches!(w.who(0x7b577b58), crate::feedback::Who::Named("Remains of 32-V Docker", false)));
        // (one that dies and leaves no corpse goes with its despawn; it lay there for good)
        w.entities.insert(0x7b577bdd, ([200.0, 8.1, 200.0], 0));
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, 0x7b577bdd), data: hex(die) }.frame(1));
        w.add(&Message { kind: 0x36510078, identity: (0xc350, 0x7b577bdd), data: hex("00") }.frame(1));
        assert!(!w.dead.contains_key(&0x7b577bdd) && !w.entities.contains_key(&0x7b577bdd));
        // (a living one despawned leaves)
        w.entities.insert(9, ([0.0; 3], 0));
        w.add(&Message { kind: 0x36510078, identity: (0xc350, 9), data: hex("00") }.frame(1));
        assert!(!w.entities.contains_key(&9));
    }

    #[test]
    fn a_fighter_turns_to_its_target_as_charturn_does() {
        let mut f = Facing::default();
        // (the target straight to the side: a quarter turn; nothing for 0.67 s, then a turn at 7.2 rad/s)
        let (at, target) = ([0.0, 0.0, 0.0], [10.0, 0.0, 0.0]);
        let mut h = 0.0;
        for _ in 0..6 {
            h = f.step(h, at, target, false, 0.1);
        }
        assert_eq!((h, f.turn), (0.0, None));
        h = f.step(h, at, target, false, 0.1);
        assert!(f.turn.is_some_and(|(left, dir)| (left - std::f32::consts::FRAC_PI_2).abs() < 1e-5 && dir == 1.0));
        h = f.step(h, at, target, false, 0.1);
        assert!((h - 0.72).abs() < 1e-5);
        h = f.step(h, at, target, false, 0.1);
        h = f.step(h, at, target, false, 0.1);
        assert!((h - std::f32::consts::FRAC_PI_2).abs() < 1e-5 && f.turn.is_none());
        // (within 0.26 rad it stays; moving holds the look off)
        let mut g = Facing::default();
        assert_eq!(g.step(1.4, at, target, false, 0.7), 1.4);
        assert_eq!(g.turn, None);
        let mut m = Facing::default();
        assert_eq!(m.step(0.0, at, target, true, 0.7), 0.0);
        assert_eq!((m.timer, m.turn), (0.0, None));
    }

    #[test]
    fn an_alien_level_up_adds_what_the_level_took() {
        // (FUN_100a2006: level 3 held, 4 told: the held stat 178 is added to the alien experience's change)
        assert_eq!(alien_level_extra(Some(3), Some(4), Some(15000)), 15000);
        // (no level told, the same one, or none held: nothing)
        assert_eq!(alien_level_extra(Some(3), None, Some(15000)), 0);
        assert_eq!(alien_level_extra(Some(4), Some(4), Some(15000)), 0);
        assert_eq!(alien_level_extra(None, Some(4), Some(15000)), 0);
    }

    #[test]
    fn fight_lines_follow_the_originals_feedback() {
        // (captured, the client 0x4bc80 against 0x7b017c26 and 0x7b017c5b)
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let mut w = World { own: 0x4bc80, ..World::default() };
        w.names.insert(0x7b017c26, ("Rollerrat".into(), false));
        w.names.insert(0x7b017c5b, ("Tower Shark".into(), false));
        let lines = |w: &mut World| w.game_lines.drain(..).map(|l| l.text).collect::<Vec<String>>();
        // an AttackInfo from the client: 1913 at 0x7b017c26 (no weapon known: projectile)
        w.add(&Message { kind: 0x46002f16, identity: (0xc350, 0x4bc80), data: hex("0000000779ffffffff000000080000c3507b017c26000000040000000300000000") }.frame(1));
        assert_eq!(lines(&mut w), ["You hit Rollerrat for 1913 points of projectile damage."]);
        // (CMB-038: the line's amount floats over the one hit, in the client's hits' light grey)
        assert_eq!(std::mem::take(&mut w.combat_texts).last(), Some(&(0x7b017c26, "1913".to_string(), 0xffd9d9d2)));
        // a miss at the client
        w.add(&Message { kind: 0x5c654b28, identity: (0xc350, 0x4bc80), data: hex("01ffffffff000000060000c3507b017c260000c3500004bc8000000000") }.frame(1));
        assert_eq!(lines(&mut w), ["Rollerrat tried to hit you, but missed!"]);
        // a HealthDamage from 0x7b017c5b: it is the one hurt (its health 19908), the client the source
        w.add(&Message { kind: 0x3710256c, identity: (0xc350, 0x7b017c5b), data: hex("0000004dc4fffff4ef0000005b000000000000c3500004bc8000000000") }.frame(1));
        assert_eq!(lines(&mut w), ["You hit Tower Shark with nanobots for 2833 points of melee damage."]);
        assert_eq!(w.last_hp.get(&0x7b017c5b), Some(&19908));
        // and the client healing itself
        w.add(&Message { kind: 0x3710256c, identity: (0xc350, 0x4bc80), data: hex("000000ce670000007400000000000000000000c3500004bc8000000000") }.frame(1));
        assert_eq!(lines(&mut w), ["You were healed for 116 points."]);
        assert_eq!(w.stats.get(&27), Some(&52839));
        // (another's health dropping in a Stat: 0x7aedad06 renamed to the rat, 2381 then 2300; the hit above was long ago)
        w.add(&Message { kind: 0x2b333d6e, identity: (0xc350, 0x7b017c26), data: hex("00000000010000001b0000094d") }.frame(1));
        w.add(&Message { kind: 0x2b333d6e, identity: (0xc350, 0x7b017c26), data: hex("00000000010000001b000008fc") }.frame(1));
        assert_eq!(lines(&mut w), ["Rollerrat was attacked with nanobots for 81 points of unknown damage."]);
        // (a hit just told and the Stat with the health it left: one line, not a second one for nanobots. Seen live in
        // a duel, where the server sends both for every weapon hit; the same hit, then 2300 down to 387)
        w.add(&Message { kind: 0x46002f16, identity: (0xc350, 0x4bc80), data: hex("0000000779ffffffff000000080000c3507b017c26000000040000000300000000") }.frame(1));
        w.add(&Message { kind: 0x2b333d6e, identity: (0xc350, 0x7b017c26), data: hex("00000000010000001b00000183") }.frame(1));
        assert_eq!(lines(&mut w), ["You hit Rollerrat for 1913 points of projectile damage."]);
        // (and a loss beyond the hit is still told: the same hit, the health down 100 more than it)
        w.add(&Message { kind: 0x2b333d6e, identity: (0xc350, 0x7b017c26), data: hex("00000000010000001b00000bb8") }.frame(1));
        w.add(&Message { kind: 0x46002f16, identity: (0xc350, 0x4bc80), data: hex("0000000779ffffffff000000080000c3507b017c26000000040000000300000000") }.frame(1));
        w.add(&Message { kind: 0x2b333d6e, identity: (0xc350, 0x7b017c26), data: hex("00000000010000001b000003db") }.frame(1));
        assert_eq!(lines(&mut w), ["You hit Rollerrat for 1913 points of projectile damage.", "Rollerrat was attacked with nanobots for 100 points of unknown damage."]);
        // (a special attack's hit, `SpecialAttackInfo`: the client's burst at the rat for 175, then the rat's at the
        // client; the skill is named where the damage type is, and the health that follows tells nothing more)
        w.add(&Message { kind: 0x2b333d6e, identity: (0xc350, 0x7b017c26), data: hex("00000000010000001b00000bb8") }.frame(1));
        w.add(&Message { kind: 0x754f1115, identity: (0xc350, 0x4bc80), data: hex("0000000006000000af000000050000c3507b017c260000009400000000") }.frame(1));
        w.add(&Message { kind: 0x2b333d6e, identity: (0xc350, 0x7b017c26), data: hex("00000000010000001b00000b09") }.frame(1));
        assert_eq!(lines(&mut w), [format!("You hit Rollerrat for 175 points of {} damage.", crate::gui::criteria::stat_name(148))]);
        w.add(&Message { kind: 0x754f1115, identity: (0xc350, 0x7b017c26), data: hex("0000000006000000af000000050000c3500004bc800000009400000000") }.frame(1));
        assert_eq!(lines(&mut w), [format!("Rollerrat hit you for 175 points of {} damage.", crate::gui::criteria::stat_name(148))]);
        // the client's damage shield striking 0x7b017c26 (renamed from the capture's 0x7b017c24), and a reflect of nothing
        w.add(&Message { kind: 0x25192476, identity: (0xc350, 0x7b017c26), data: hex("00000000ad0000c3500004bc8000000003") }.frame(1));
        assert_eq!(lines(&mut w), ["Your damage shield hit Rollerrat for 173 points of damage."]);
        w.add(&Message { kind: 0x1c3a4f77, identity: (0xc350, 0x7b017c53), data: hex("00000000000000c3500004bc8000000000") }.frame(1));
        assert!(lines(&mut w).is_empty());
    }

    #[test]
    fn fight_lines_name_who_and_what() {
    }

    #[test]
    fn doors_are_numbered_from_their_ids() {
        let mut world = World::default();
        // an instance's doors: consecutive ids, in the dynel table's order
        for id in 0x10c1a5a5..=0x10c1a5ab {
            world.door_ids.insert(id);
        }
        world.door_ids.insert(0x10c1b000);
        assert_eq!(world.door_number(0x10c1a5a5), Some(0));
        assert_eq!(world.door_number(0x10c1a5ab), Some(6));
        assert_eq!(world.door_number(0x10c1b000), Some(0));
        assert_eq!(world.door_number(0x10c1a5ac), None);
        // outdoors the number is in the id
        assert_eq!(world.door_number(0xc01c028f), Some(0x1c));
        world.door_slots.insert(2, (0xfe000007, [1.0, 2.0, 3.0]));
        world.types.insert(0x10c1a5a7, DOOR_TYPE);
        world.door_used(0x10c1a5a7);
        assert!(world.doors_open.get(&2).is_some_and(|until| *until > Instant::now()));
        world.door_used(0x10c1a5a8);
        assert_eq!(world.doors_open.len(), 1);
        // the server's word: the live bytes of a closed door, and the same with the open flag set
        let closed = [0x00, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x03, 0xf1];
        let mut open = closed;
        open[6] = 1;
        assert_eq!(door_open(&closed), Some(false));
        assert_eq!(door_open(&open), Some(true));
        assert_eq!(door_open(&[0; 16]), None);
        // a closed word leaves our own use's few seconds; an open word holds only a door told to stay, until a closed one
        world.door_status(0x10c1a5a7, false, false);
        assert!(world.doors_open.contains_key(&2));
        world.door_status(0x10c1a5a9, true, false);
        assert!(!world.doors_open.contains_key(&4));
        world.door_status(0x10c1a5a9, true, true);
        assert!(world.doors_open.get(&4).is_some_and(|until| *until > Instant::now() + Duration::from_secs(3600)));
        world.door_status(0x10c1a5a9, false, false);
        assert!(!world.doors_open.contains_key(&4));
        // (the stay flag's place in the word: after the key)
        let mut stays = closed;
        stays[11] = 1;
        assert!(door_stays(&stays) && !door_stays(&closed) && !door_stays(&[0; 16]));
        // (the word's locked flag and key: every captured one is unlocked with no key)
        assert_eq!(door_lock(&closed), Some((false, 0)));
        let mut locked = closed;
        (locked[5], locked[10]) = (1, 0x2a);
        assert_eq!(door_lock(&locked), Some((true, 0x2a)));
        assert_eq!(door_lock(&[0; 16]), None);
    }

    /// The locked door's question, in the original's order.
    #[test]
    fn a_locked_door_lets_through_who_may_pass() {
        let door = |flags, exit, key| crate::DoorStats { flags, exit, key, building: 0 };
        let none = |_: u32| false;
        let holds = |key: u32| key == 0x77;
        // (not locked, or with an exit: everybody, whatever the flags say)
        assert!(door_may_pass(door(0x10, 0, 0), false, &none, false));
        assert!(door_may_pass(door(0x50, 5, 0), true, &none, false));
        // (locked: nobody past 0x10, not even with its key or in an owned building)
        assert!(!door_may_pass(door(0x70, 0, 0x77), true, &holds, true));
        // (a key door: who holds an item with its key; the key alone is nothing without the flag)
        assert!(door_may_pass(door(0x68, 0, 0x77), true, &holds, false));
        assert!(!door_may_pass(door(0x68, 0, 0x78), true, &holds, false));
        assert!(!door_may_pass(door(0x48, 0, 0x77), true, &holds, false));
        // (inside an owned building: every locked door that is not shut to all)
        assert!(door_may_pass(door(0x40, 0, 0), true, &none, true));
        assert!(!door_may_pass(door(0x40, 0, 0), true, &none, false));
    }

    /// A locked door in reach opens for the one who may pass, and the server's word locks and unlocks a door.
    #[test]
    fn a_locked_door_opens_at_the_touch_of_one_who_may_pass() {
        let mut w = World { own: 7, ..World::default() };
        w.door_slots.insert(3, (0x10c80003, [10.0, 0.0, 20.0]));
        w.door_stats.insert(3, crate::DoorStats { flags: 0x40, exit: 0, key: 0, building: 0 });
        // (locked: it stays shut)
        w.tick_doors([10.0, 0.0, 21.0], NO_MESH_SPHERE);
        assert!(!w.doors_open.contains_key(&3));
        // (inside an owned building it opens)
        w.owned_inside = true;
        w.tick_doors([10.0, 0.0, 21.0], NO_MESH_SPHERE);
        assert!(w.doors_open.contains_key(&3));
        // (unlocked by the server, it opens for anybody; locked again, it does not)
        let mut w = World { own: 7, ..World::default() };
        w.door_slots.insert(3, (0x10c80003, [10.0, 0.0, 20.0]));
        w.approach_doors.insert(3);
        w.tick_doors([10.0, 0.0, 21.0], NO_MESH_SPHERE);
        assert!(w.doors_open.contains_key(&3));
    }

    /// `MAO_GAME`: the user's Inferno dungeon (2026-12-06). Its doors come in two pieces with a gap in their ids (0x10cbb293
    /// and 294 never told), and each keeps a number of its own whatever has come: 0x10cbb28c's slot stays at its place, it
    /// opens at a touch, and the character may cross from the entry room into the hall through it. Numbered along the runs
    /// that had come, 0x10cbb295 and 296 took the numbers of 28b and 28c: the user stood at 28c for half a minute, used
    /// an item on it twice, and went back out.
    #[test]
    fn a_generated_buildings_doors_keep_numbers_of_their_own() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let _one = crate::generated_tests::BUILDING.lock().unwrap_or_else(|e| e.into_inner());
        let db = ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap();
        // (a door as the server tells of it: the version, no owner, its place, no turn, and one stat: 0, its flags, unlocked)
        let door = |at: [f32; 3]| {
            let mut d = vec![0, 0, 0, 0, 0x0b, 0, 0, 0, 0, 0, 0, 0, 0];
            for v in at {
                d.extend_from_slice(&v.to_be_bytes());
            }
            d.extend_from_slice(&[0; 16 + 14]);
            for w in [2 * 0x3f1u32, 0, 0] {
                d.extend_from_slice(&w.to_be_bytes());
            }
            d
        };
        let crossing = |numbered_by_id: bool| {
            let mut w = World { own: 7, ..World::default() };
            // (a shop's door from before, whose last byte is 28c's: forgotten on the way in)
            w.door_ids.insert(0x10c1a58c);
            w.add(&crate::generated_tests::inferno_dungeon().frame(1));
            assert!(w.in_generated && w.door_ids.is_empty());
            w.in_generated = numbered_by_id;
            for (id, at) in crate::generated_tests::INFERNO_DOORS {
                w.add(&Message { kind: DOOR_FULL_UPDATE, identity: (DOOR_TYPE, id), data: door(at) }.frame(1));
            }
            let interior = crate::generated_tests::inferno_interior(&db);
            let mut rooms = crate::interior::RoomState::default();
            rooms.register(&interior, &w.door_slots);
            let passable = |n: u8| w.approach_doors.contains(&n);
            let numbers: std::collections::BTreeSet<u8> = crate::generated_tests::INFERNO_DOORS.iter().filter_map(|(id, _)| w.door_number(*id)).collect();
            (numbers.len(), w.door_number(0x10cbb28c).and_then(|n| w.door_slots.get(&n)).map(|s| s.1), rooms.allowed(&interior, 0, 1, &passable))
        };
        crate::set_generated(crate::generated_tests::inferno_dungeon().generated());
        let (now, before) = (crossing(true), crossing(false));
        crate::set_generated(None);
        assert_eq!(now, (11, Some([1870.0, 52.0, 75.0]), true));
        assert_eq!(before, (8, Some([1795.0, 52.0, 20.0]), false));
    }

    /// FUN_10001fba in the world: "On Self" is the character, "On Fight Target" finds nothing (the list fails), "On
    /// Target" the own character's selected target (none selected: the list fails; another's target: nothing), the
    /// user and secondary item are not known.
    #[test]
    fn the_world_picks_the_holder_on_self() {
        let mut w = World { own: 7, ..World::default() };
        w.stats.insert(54, 10);
        let own = (crate::requirements::CHARACTER, 7);
        assert_eq!(crate::requirements::evaluate(&[(0, 0, 0x13), (54, 5, 2)], own, &w), Ok(true));
        assert_eq!(crate::requirements::evaluate(&[(0, 0, 0x13), (54, 50, 2)], own, &w), Ok(false));
        assert_eq!(crate::requirements::evaluate(&[(0, 0, 0x6e), (54, 5, 2)], own, &w), Ok(false));
        assert_eq!(crate::requirements::evaluate(&[(0, 0, 0x12), (54, 5, 2)], own, &w), Ok(false));
        w.selected = Some(9);
        // (the target is not the client's own character: its above passes, its equality is not known)
        assert_eq!(crate::requirements::evaluate(&[(0, 0, 0x12), (54, 50, 2)], own, &w), Ok(true));
        assert!(crate::requirements::evaluate(&[(0, 0, 0x12), (54, 5, 0)], own, &w).is_err());
        // (selecting oneself: one's own stats; a told line names the target)
        w.selected = Some(7);
        assert_eq!(crate::requirements::evaluate_told(&[(0, 0, 0x12), (54, 50, 2)], own, &w), (Ok(false), vec![crate::requirements::Told::AtLeast { target: true, stat: 54, value: 51 }]));
        // (another character's target is nobody; an item has no target; the user and the secondary item are unknown)
        assert_eq!(world_pick(7, Some(own), (crate::requirements::CHARACTER, 8), 3), Some(None));
        assert_eq!(world_pick(7, Some(own), (0xc73d, 8), 3), Some(None));
        assert_eq!((world_pick(7, None, own, 2), world_pick(7, None, own, 4)), (None, None));
        assert_eq!(world_pick(7, None, own, 23), Some(None));
    }

    /// The world's answers to the evaluator's world operators: worn items by page, known and running nanos (one's own;
    /// another's running ones as heard of), perk locks (one's own only).
    #[test]
    fn the_world_answers_worn_nanos_and_locks() {
        use crate::requirements::Context;
        let mut w = World { own: 7, ..World::default() };
        let own = (crate::requirements::CHARACTER, 7);
        let other = (crate::requirements::CHARACTER, 8);
        w.worn.push(inventory::Entry { slot: 6, flags: 0, count: 1, container: (0x65, 7), low_id: 70254, high_id: 70251, quality: 20, extra: 0 });
        w.worn.push(inventory::Entry { slot: 16 + 3, flags: 0, count: 1, container: (0x65, 7), low_id: 500, high_id: 501, quality: 1, extra: 0 });
        assert_eq!((w.wears(own, 70254, 7), w.wears(own, 70254, 3), w.wears(own, 70251, 7), w.wears(own, 500, 3)), (Some(true), Some(false), Some(false), Some(true)));
        assert_eq!(w.wears(other, 70254, 7), None);
        w.program_ids.push(25994);
        assert_eq!((w.knows_nano(own, 25994), w.knows_nano(own, 1), w.knows_nano(other, 25994)), (Some(true), Some(false), Some(false)));
        w.nanos.push(211367);
        w.others_nanos.entry(8).or_default().insert(300, (1000, Instant::now()));
        assert_eq!((w.runs_nano(own, 211367), w.runs_nano(own, 300), w.runs_nano(other, 300), w.runs_nano(other, 211367)), (Some(true), Some(false), Some(true), Some(false)));
        w.perk_locks.insert(113, (Instant::now(), 10.0));
        assert_eq!((w.perk_locked(own, 113), w.perk_locked(own, 114), w.perk_locked(other, 113)), (Some(true), Some(false), Some(false)));
        // (30 backpack places; the two worn items above take none)
        w.worn.push(inventory::Entry { slot: inventory::BACKPACK_FIRST + 2, flags: 0, count: 1, container: (0x68, 7), low_id: 500, high_id: 501, quality: 1, extra: 0 });
        assert_eq!((w.free_places(own), w.free_places(other)), (Some(29), None));
    }

    /// FUN_100498ed / FUN_10080659: the page takes its class (implants also spirits, social also weapons and clothes),
    /// the place a bit of the mask, changed on the social page.
    #[test]
    fn a_wear_place_takes_its_page_s_classes() {
        // (a chest piece, place 3 of the clothes: there, not on the implant page's place 3, not on the weapons')
        assert!(fits_wear_place(2, 16 + 3, 1 << 3));
        assert!(!fits_wear_place(2, 32 + 3, 1 << 3) && !fits_wear_place(2, 3, 1 << 3));
        // (a spirit on the implant page; clothes on the social page; never place 0 of a page)
        assert!(fits_wear_place(5, 32 + 2, 1 << 2) && fits_wear_place(2, 48 + 3, 1 << 3) && !fits_wear_place(2, 16, 1));
        // (the social page drops bits 13 and 15; a weapon there takes 15 from bit 8 and 13 from bit 6)
        assert!(!fits_wear_place(2, 48 + 13, 1 << 13));
        assert!(fits_wear_place(1, 48 + 15, 0x100) && fits_wear_place(1, 48 + 13, 0x40) && !fits_wear_place(1, 48 + 8, 0x100));
        assert!(!fits_wear_place(1, 64, 0xffff));
    }

    /// N3Msg_DeleteItem: not a worn item, not a bag with something in it.
    #[test]
    fn a_delete_is_refused_for_worn_items_and_full_bags() {
        assert_eq!(delete_refusal(6, false), Some("Feedback_ItemsMustBeUnequippedToBeDeleted"));
        assert_eq!(delete_refusal(inventory::BACKPACK_FIRST, true), Some("Todeleteabagyoumustremoveallcontents"));
        assert_eq!(delete_refusal(inventory::BACKPACK_FIRST + 3, false), None);
    }

    /// FUN_1005a1e7: a trade starts while the two bodies are within 5 m of each other, sphere to sphere.
    #[test]
    fn a_trade_is_in_reach_within_five_metres() {
        let body = (1.0, 0.5);
        assert!(trade_in_reach([0.0; 3], body, [6.0, 0.0, 0.0], body));
        // (the bank: from the sphere's centre to where the character stood, less one radius)
        assert!(bank_in_reach([0.0; 3], body, [0.0; 3]));
        assert!(bank_in_reach([0.0; 3], (0.0, 1.0), [6.0, 0.0, 0.0]));
        assert!(!bank_in_reach([0.0; 3], (0.0, 1.0), [6.1, 0.0, 0.0]));
        // (team mates: the own team's, and in a raid the other teams')
        let mate = |id| crate::team::Mate { id, ..Default::default() };
        let mut team = crate::team::Team { members: vec![mate(1), mate(2)], ..Default::default() };
        team.others[3] = vec![mate(9)];
        assert!(team_mate(&team, 2) && !team_mate(&team, 9));
        team.raid = Some(0);
        assert!(team_mate(&team, 9) && !team_mate(&team, 5));
        assert!(!team_mate(&crate::team::Team::default(), 1));
        assert!(!trade_in_reach([0.0; 3], body, [6.1, 0.0, 0.0], body));
        assert!(trade_in_reach([0.0; 3], body, [0.0; 3], body));
        assert!(!trade_in_reach([0.0; 3], body, [0.0, 7.0, 0.0], body));
    }

    /// A door opens as the two body spheres meet and shuts on the first frame they do not (`Door_t`'s FUN_1007ff44: no timer),
    /// unless the server said it stays.
    #[test]
    fn a_door_is_held_open_by_the_touch() {
        // (spheres: a door's 3 m round, 2 m up; the character's 1 m round, 1 m up)
        let (door, own) = ((2.0, 3.0), (1.0, 1.0));
        assert!(door_touched([3.8, 0.0, 0.0], own, [0.0; 3], door));
        assert!(!door_touched([4.1, 0.0, 0.0], own, [0.0; 3], door));
        // (the height counts: the same place a floor below does not touch)
        assert!(!door_touched([3.0, -4.0, 0.0], own, [0.0; 3], door));
        let mut w = World { own: 7, ..World::default() };
        w.door_slots.insert(3, (0x10c80003, [0.0; 3]));
        w.door_spheres.insert(3, door);
        w.approach_doors.insert(3);
        w.tick_doors([5.0, 0.0, 0.0], own);
        assert!(!w.doors_open.contains_key(&3));
        w.tick_doors([3.0, 0.0, 0.0], own);
        assert!(w.doors_open.contains_key(&3));
        w.tick_doors([5.0, 0.0, 0.0], own);
        assert!(!w.doors_open.contains_key(&3), "shut as the character leaves");
        // (told to stay, it does)
        w.doors_stay.insert(3);
        w.tick_doors([3.0, 0.0, 0.0], own);
        w.tick_doors([5.0, 0.0, 0.0], own);
        assert!(w.doors_open.contains_key(&3));
    }
}

#[cfg(test)]
mod movement_tests {
    use super::*;

    #[test]
    fn speeds_follow_the_originals_formula() {
        let stats = |rs: i64, hp: i64, max: i64| BTreeMap::from([(156u32, rs), (27u32, hp), (1u32, max)]);
        // RunSpeed 275 at full health: 6 forward, 3.7 backwards
        let (run, back) = movement_speeds(&stats(275, 100, 100));
        assert!((run - 6.0).abs() < 0.01 && (back - 3.7).abs() < 0.01);
        // capped at 13 and 9.1
        let (run, back) = movement_speeds(&stats(5000, 100, 100));
        assert!((run - 13.0).abs() < 0.01 && (back - 9.1).abs() < 0.01);
        // nearly dead (1% health): the fall-off, 1.67 (the floor is 1.5)
        let (run, _) = movement_speeds(&stats(275, 1, 100));
        assert!((run - 1.673).abs() < 0.01, "{run}");
        // the rate: a 1.15-calibrated run at 6 units a second over the 5.0 reference, held at 1.3 past 4 units a second
        assert!((movement_rate(1.15, 100.0, 6.0, 5.0) - 1.3).abs() < 0.001);
        assert!((movement_rate(0.9, 100.0, 1.5, 1.5) - 0.9).abs() < 0.001);
        assert!((movement_rate(1.0, 200.0, 5.0, 5.0) - 0.5).abs() < 0.001);
    }

    /// Sneaking (FUN_1006c370 in mode 6): the sneak action moving and standing, a sidestep still the walk-left/right, and the
    /// mode's speed walking's 1.5 (FUN_1006f9eb). `MAO_GAME`: every body has the `sneakcool` animation.
    #[test]
    fn sneaking_plays_the_sneak_action_at_walking_speed() {
        use mao_formats::appearance::{Action, ATROX, FEMALE, MALE};
        assert_eq!(movement_action(Mode::Sneak, true, 0, false), Some(Action::Sneak));
        assert_eq!(movement_action(Mode::Sneak, true, 0, true), Some(Action::Sneak));
        // (backwards, the sneak plays reversed; forwards, sidestepping or in another mode it does not)
        assert!(movement_backwards(Mode::Sneak, true, 0, true));
        assert!(!movement_backwards(Mode::Sneak, true, 0, false));
        assert!(!movement_backwards(Mode::Sneak, true, 1, true));
        assert!(!movement_backwards(Mode::Walk, true, 0, true));
        assert!(!movement_backwards(Mode::Sneak, false, 0, true));
        // (the ground's idle loops; a death or sitting down is held at its end)
        assert!(held_loops(0xd7));
        assert!(!held_loops(0xd5) && !held_loops(0x1f4) && !held_loops(0xed));
        assert_eq!(movement_action(Mode::Sneak, false, 0, false), Some(Action::SneakStand));
        assert_eq!(movement_action(Mode::Sneak, true, -1, false), Some(Action::StrafeLeft));
        assert_eq!(movement_action(Mode::Run, true, 0, true), Some(Action::RunBack));
        assert_eq!(movement_action(Mode::Walk, false, 0, false), None);
        assert_eq!(movement_action(Mode::Swim, false, 1, false), Some(Action::IdleSwim));
        assert_eq!((Action::Sneak.reference_speed(), Action::SneakStand.reference_speed()), (Some(WALK_SPEED), None));
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = std::sync::Arc::new(ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap());
        let mut chars = Characters::new(db).unwrap();
        for (breed, sex) in [(1, MALE), (1, FEMALE), (ATROX, MALE)] {
            let name = mao_formats::appearance::animation_name(breed, sex, Action::Sneak);
            assert!(chars.loop_points(breed, sex, Action::Sneak).is_some(), "{name}");
        }
    }

    /// Flying (mode 7). The speed, FUN_1006f9eb: `RunSpeed / 275 + 7`, 15 at most and 1.5 at least. The animation: the fly
    /// action standing, moving, backing and sidestepping alike, not scaled by the speed. `MAO_GAME`: every body has the
    /// `hover-norm` animation, a whole loop of 2533 ms without loop notes, and `parts` poses a flying body by it (the feet
    /// drawn up under the body, not the standing pose).
    #[test]
    fn flying_has_its_speed_and_the_hover_action() {
        use mao_formats::appearance::{Action, ATROX, FEMALE, MALE};
        let stats = |rs: i64, hp: i64, max: i64| BTreeMap::from([(156u32, rs), (27u32, hp), (1u32, max)]);
        assert!((fly_speed(&stats(0, 100, 100)) - 7.0).abs() < 0.001);
        assert!((fly_speed(&stats(275, 100, 100)) - 8.0).abs() < 0.001);
        assert!((fly_speed(&stats(1100, 100, 100)) - 11.0).abs() < 0.001);
        // (15 at RunSpeed 2200 and over; running stops at 13)
        assert!((fly_speed(&stats(2200, 100, 100)) - 15.0).abs() < 0.001);
        assert!((fly_speed(&stats(5000, 100, 100)) - 15.0).abs() < 0.001);
        // (no stats at all: the reference speed)
        assert!((fly_speed(&BTreeMap::new()) - 7.0).abs() < 0.001);
        // (nearly dead, 1% health: the fall-off of FUN_1006f2fc, 3.67; the floor is 1.5)
        assert!((fly_speed(&stats(275, 1, 100)) - 3.673).abs() < 0.01, "{}", fly_speed(&stats(275, 1, 100)));
        assert!((fly_speed(&stats(-2000, 100, 100)) - 1.5).abs() < 0.001);
        for (moving, strafe, backing) in [(false, 0, false), (true, 0, false), (true, 0, true), (true, -1, false), (true, 1, false)] {
            assert_eq!(movement_action(Mode::Fly, moving, strafe, backing), Some(Action::Hover));
        }
        assert_eq!(Action::Hover.reference_speed(), None);
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = std::sync::Arc::new(ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap());
        let mut chars = Characters::new(db).unwrap();
        for (breed, sex) in [(1, MALE), (1, FEMALE), (ATROX, 1)] {
            let name = mao_formats::appearance::animation_name(breed, sex, Action::Hover);
            assert_eq!(chars.loop_points(breed, sex, Action::Hover), Some((0.0, 2533.0, 2533.0)), "{name}");
        }
        // (the posed body: hovering is not the standing pose)
        let lowest = |parts: &[Part]| parts.iter().flat_map(|p| p.vertices.iter().map(|v| v.position)).fold([f32::MAX; 3], |a, p| [a[0].min(p[0]), a[1].min(p[1]), a[2].min(p[2])]);
        let standing = chars.parts(1, 1, MALE, None, None, 0.0, 0.0, 100.0, &[], &[], &[], None, None, None, false, None, None, None).unwrap();
        let hovering = chars.parts(2, 1, MALE, movement_action(Mode::Fly, false, 0, false), None, 0.0, 0.0, 100.0, &[], &[], &[], None, None, None, false, None, None, None).unwrap();
        assert_eq!(chars.movement_keys.get(&2).map(|k| k.0), Some(Action::Hover));
        assert_ne!(lowest(&standing), lowest(&hovering));
    }

    /// Characters out of the view are not skinned and sent, and everyone on the screen is; one left out is still there for
    /// the effects and the name tags (its attach points where its body has them now, its size as it was last drawn), its
    /// animation goes on, and the first time anyone is drawn it is in full, wherever it stands.
    #[test]
    fn who_is_out_of_the_view_is_not_made() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = std::sync::Arc::new(ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap());
        let mut chars = Characters::new(db).ok();
        let mut w = World { own: 1, ..World::default() };
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let base = Message { kind: n3::ENTITY_INFO, identity: (0xc350, 1), data: hex("003a04206aca0000021c43f5f0c7410028f643dc31c6000000003f38bec4000000003f31371600000741094d6f7068696e673400001812410001000100000f7e00000000") }.entity_info().unwrap();
        // (players and creatures by turns in rings round the camera)
        for id in 2..=41u32 {
            let (r, a) = (8.0 + id as f32, id as f32 * 2.399_963);
            w.entities.insert(id, ([r * a.cos(), 0.0, r * a.sin()], 0));
            w.names.insert(id, (format!("one {id}"), id % 2 == 0));
            let mut info = n3::EntityInfo { breed: 1, sex: 2, ..base.clone() };
            if id % 2 == 1 {
                info.template = Some(GRID_TEMPLATE);
            }
            w.infos.insert(id, info);
        }
        let camera = mao_render::Camera::looking(mao_render::glam::Vec3::new(0.0, 0.0, 1.6), mao_render::glam::Vec3::new(1.0, 0.0, 1.6));
        let view = crate::sight::View::of(&camera, 16.0 / 9.0, None, 0.0);
        let mut update = |view| overlay_model(&w, &BTreeMap::new(), &mut chars, &|_| true, false, view);
        let ids = |ranges: &[(u32, std::ops::Range<usize>)]| ranges.iter().filter(|r| !r.1.is_empty()).map(|r| r.0).collect::<std::collections::BTreeSet<_>>();
        let (first, whole, made) = update(Some(&view));
        assert_eq!((ids(&made).len(), whole.len()), (40, 40), "everyone in full at first");
        let (second, casters, made) = update(Some(&view));
        let made = ids(&made);
        let on_screen = |id: &u32| {
            let p = w.entities[id].0;
            camera.project(mao_render::glam::Vec3::new(p[0], p[2], p[1] + 1.0), 16.0 / 9.0, 100.0).is_some_and(|s| s.iter().all(|c| (0.0..=1.0).contains(c)))
        };
        assert!((5..35).contains(&made.len()) && w.entities.keys().filter(|id| on_screen(id)).all(|id| made.contains(id)), "{made:?}");
        assert!(second.parts.len() < first.parts.len() && casters.len() == 40);
        for (c, before) in casters.iter().zip(&whole).filter(|(c, _)| !made.contains(&c.id)) {
            assert_eq!((c.id, c.size, c.body, c.translation), (before.id, before.size, before.body, before.translation));
            assert!(c.points.is_empty() && c.surface.surface().indices.is_empty());
            assert_eq!(c.attractors.iter().map(|a| &a.0).collect::<Vec<_>>(), before.attractors.iter().map(|a| &a.0).collect::<Vec<_>>());
            assert!(!c.attractors.is_empty(), "the attach points of {}", c.id);
        }
        // (with no view told yet, everyone)
        assert_eq!(ids(&update(None).2).len(), 40);
    }

    /// A player's head is a mesh hung on its body: the mouse's line through it meets the character by the head's own
    /// triangles, at once (the distance the original leaves at 0); through the chest it meets the body's box at its
    /// distance; over the head nothing.
    #[test]
    fn a_players_head_is_met_as_a_mesh_of_its_own() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = std::sync::Arc::new(ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap());
        let mut chars = Characters::new(db).unwrap();
        let parts = chars.parts(1, 1, mao_formats::appearance::MALE, None, None, 0.0, 0.0, 100.0, &[], &[], &[], None, None, None, false, None, None, None).unwrap();
        let cat = chars.cat_parts.get(&1).copied().unwrap();
        assert!(cat > 0 && cat < parts.len(), "the body's {cat} of {} parts", parts.len());
        // (standing at the origin, Z up)
        let swap = [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0];
        let caster = crate::blobshadow::Caster::new(&parts, &swap, false, cat);
        assert_eq!(caster.surface.skin().len(), cat);
        let piece = &caster.surface.worn()[0];
        let head: Vec<[f32; 3]> = piece.vertices.iter().map(|v| caster.surface.at(piece, v.position)).collect();
        let middle = [0, 1, 2].map(|k| head.iter().map(|p| p[k]).sum::<f32>() / head.len() as f32);
        assert!((1.4..2.0).contains(&middle[2]), "the head's middle at {middle:?}");
        let shape = |boxed: bool| crate::picking::Shape::Body {
            to_mesh: crate::picking::invert(&caster.body.place),
            lo: caster.body.lo,
            hi: caster.body.hi,
            mesh: Some(Arc::new(crate::picking::BodyMesh { posed: caster.surface.clone() })),
            boxed,
        };
        let chest = [0.0, 0.0, (caster.body.lo[1] + caster.body.hi[1]) * 0.5];
        let over = [middle[0], middle[1], caster.size.top + 0.3];
        for (dx, dy) in [(5.0, 0.0), (-5.0, 0.0), (0.0, 5.0), (0.0, -5.0)] {
            let through = |p: [f32; 3], boxed: bool| shape(boxed).hit([p[0] - dx, p[1] - dy, p[2]], [p[0] + dx, p[1] + dy, p[2]]);
            assert_eq!(through(middle, true), Some(0.0), "the head from ({dx}, {dy})");
            let at = through(chest, true).expect("the chest's box");
            assert!((4.0..5.0).contains(&at), "the chest's box from ({dx}, {dy}) at {at}");
            // (by its triangles the chest is no nearer than its box)
            let exact = through(chest, false).expect("the chest's triangles");
            assert!(exact >= at - 1e-3 && exact < 5.3, "the chest's skin from ({dx}, {dy}) at {exact}, the box at {at}");
            assert_eq!(through(over, true), None, "over the head from ({dx}, {dy})");
        }
    }

    /// `MAO_GAME`: a world character's body is the one FUN_100585bf asks for by its `Fatness` stat and robe flag (the
    /// thin, fat and robed bodies of every breed are in the database), and each build is a body of its own, drawn.
    #[test]
    fn a_characters_body_follows_its_build() {
        use mao_formats::appearance::{ATROX, FEMALE, MALE, NANOMAGE};
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = std::sync::Arc::new(ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap());
        let mut chars = Characters::new(db).unwrap();
        let named: Vec<Option<u32>> = ["solitus_male.cir", "solitus_male_thin.cir", "nanomage_female_fat.cir", "athrox_male_fat_robe.cir"].iter().map(|n| chars.index.find(0xf6952, n)).collect();
        assert!(named.iter().all(Option::is_some));
        let mut body = |breed: u8, sex: u8, build: i32, robe: i32| {
            (chars.build, chars.robe) = (build, robe);
            chars.body_instance(breed, sex)
        };
        assert_eq!(body(1, MALE, 1, 0), named[0]);
        assert_eq!(body(1, MALE, 0, 0), named[1]);
        assert_eq!(body(NANOMAGE, FEMALE, 2, 0), named[2]);
        assert_eq!(body(ATROX, 1, 2, 1), named[3]);
        // (a build with no name of its own is the medium body)
        assert_eq!(body(1, MALE, 3, 0), named[0]);
        // (each build its own body in the cache, and posed)
        for build in 0..3 {
            (chars.build, chars.robe) = (build, 0);
            assert!(chars.parts(10 + build as u32, 1, FEMALE, None, None, 0.0, 0.0, 100.0, &[], &[], &[], None, None, None, false, None, None, None).is_some());
        }
        assert_eq!(chars.bodies.keys().filter(|k| k.0 == 1 && k.1 == FEMALE).count(), 3);
    }

    /// `MAO_GAME`: a running body's poses of two updates are laid out alike, so the window moves it from the one to the
    /// other between them (`owntween`), and the pose between is written into the buffers the body has, with no upload
    /// (`Renderer::repose_follow`; skipped without a graphics device).
    #[test]
    fn a_running_bodys_poses_are_met_in_its_buffers() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = std::sync::Arc::new(ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap());
        let mut chars = Characters::new(db).unwrap();
        let pose = |chars: &mut Characters| {
            let parts = chars.parts(1, 1, mao_formats::appearance::MALE, Some(mao_formats::appearance::Action::Run), None, 0.0, 8.0, 100.0, &[], &[], &[], None, None, None, false, None, None, None).unwrap();
            Model { instances: (0..parts.len()).map(|k| (k, model::IDENTITY)).collect(), parts, ..Default::default() }
        };
        let first = pose(&mut chars);
        std::thread::sleep(Duration::from_millis(40));
        let second = pose(&mut chars);
        let points = |m: &Model| m.parts.iter().flat_map(|p| p.vertices.iter().map(|v| v.position)).collect::<Vec<_>>();
        assert!(points(&first).len() > 500 && points(&first) != points(&second), "the body runs on");
        let start = Instant::now();
        let mut tween = crate::owntween::Tween::default();
        tween.arrive(first.clone(), Some(start), start, false);
        assert!(tween.frame(start).is_none());
        tween.arrive(second.clone(), Some(start + Duration::from_millis(40)), start + Duration::from_millis(1), false);
        let between = tween.frame(start + Duration::from_millis(20)).expect("poses laid out alike").clone();
        assert!(points(&between) != points(&first) && points(&between) != points(&second));
        let Ok(gpu) = mao_render::Gpu::headless() else { return };
        let renderer = mao_render::Renderer::new(&gpu, mao_render::wgpu::TextureFormat::Rgba8Unorm);
        let mut scene = renderer.upload(&gpu, &Model::default(), &mut |_, _| None);
        renderer.reupload_follow(&gpu, &mut scene, &first, &mut |_, _| None);
        assert!(renderer.repose_follow(&gpu, &mut scene, &between), "written in place");
        assert!(renderer.repose_follow(&gpu, &mut scene, &second));
        // (what a frame's pose costs, with `--nocapture`: the body made a hundred times and written a hundred times)
        tween.arrive(first.clone(), Some(start + Duration::from_millis(80)), start + Duration::from_millis(41), false);
        let making = Instant::now();
        let made: Vec<Model> = (0..100).map(|k| tween.frame(start + Duration::from_millis(41) + Duration::from_micros(100 * k)).unwrap().clone()).collect();
        let (made_in, writing) = (making.elapsed(), Instant::now());
        for body in &made {
            assert!(renderer.repose_follow(&gpu, &mut scene, body));
        }
        eprintln!("a frame's pose: {} parts, {} points; made in {:.1} us, written in {:.1} us", first.parts.len(), points(&first).len(), made_in.as_secs_f64() * 1e4, writing.elapsed().as_secs_f64() * 1e4);
    }

    /// A jump on a vehicle body: the standing jump 0x9c, the moving one 0x9d (a sidestep alone is standing), the landings
    /// 0xbb, 0xb9 and 0xba by the movement, nothing once landed (FUN_1006dcdb, FUN_1006dd6a). `MAO_GAME`: a Phasefront
    /// hoverboard's body (template 270044) plays one of its tricks in the air and its run on landing; a hoverbike's
    /// (270812) has no jump and goes on with what plays.
    #[test]
    fn a_vehicle_jumps_with_its_bodys_animations() {
        use mao_formats::appearance::Action::*;
        assert_eq!(vehicle_jump_action(0.0, None), Some(0x9c));
        assert_eq!(vehicle_jump_action(500.0, Some(StrafeLeft)), Some(0x9c));
        assert_eq!(vehicle_jump_action(500.0, Some(Run)), Some(0x9d));
        assert_eq!(vehicle_jump_action(500.0, Some(WalkBack)), Some(0x9d));
        assert_eq!(vehicle_jump_action(AIR_MS + 1.0, None), Some(0xbb));
        assert_eq!(vehicle_jump_action(AIR_MS + 1.0, Some(Walk)), Some(0xb9));
        assert_eq!(vehicle_jump_action(AIR_MS + 1.0, Some(RunBack)), Some(0xba));
        assert_eq!(vehicle_jump_action(AIR_MS + LAND_MS, Some(Run)), None);
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = std::sync::Arc::new(ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap());
        let mut chars = Characters::new(db).unwrap();
        let tricks = [269085, 269086, 269087];
        let playing = |chars: &Characters, id: u32| chars.movement_keys.get(&id).map(|k| (k.1, k.2));
        assert!(chars.vehicle_parts(1, 1, mao_formats::appearance::MALE, 270044, None, Some(Duration::from_millis(100)), 0.0, 100.0, &[], &[], &[], None).is_some());
        assert!(playing(&chars, 1).is_some_and(|(tag, anim)| tag == 0x9c && tricks.contains(&anim)), "{:?}", playing(&chars, 1));
        chars.vehicle_parts(1, 1, mao_formats::appearance::MALE, 270044, Some(Run), Some(Duration::from_millis(1500)), 8.0, 100.0, &[], &[], &[], None).unwrap();
        assert_eq!(playing(&chars, 1), Some((0xba, 269079)));
        chars.vehicle_parts(1, 1, mao_formats::appearance::MALE, 270044, Some(Run), Some(Duration::from_millis(3000)), 8.0, 100.0, &[], &[], &[], None).unwrap();
        assert_eq!(playing(&chars, 1).map(|p| p.0), Some(20));
        // (the bike: standing, then a jump keeps its standing animation playing)
        chars.vehicle_parts(2, 1, mao_formats::appearance::MALE, 270812, None, None, 0.0, 100.0, &[], &[], &[], None).unwrap();
        let before = playing(&chars, 2);
        chars.vehicle_parts(2, 1, mao_formats::appearance::MALE, 270812, None, Some(Duration::from_millis(100)), 0.0, 100.0, &[], &[], &[], None).unwrap();
        assert_eq!(playing(&chars, 2), before);
    }

    /// `MAO_GAME`: a Yalmaha's wear list sets the body's `Scale` to 20 for as long as it is worn, and adds 300 `RunSpeed`
    /// (the user's of 2026-11-15, "Yalmaha XL - 29478", 117322, worn in place 1). Taken off, the scale is what it was, also
    /// when the server's full list said 20 in between (a zoning on the craft), and the speed in the air is the craft's
    /// 300 faster than without it.
    #[test]
    fn leaving_a_yalmaha_gives_the_size_back() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap();
        let entry = |slot: u32| inventory::Entry { slot, flags: 1, count: 1, container: (0, 0), low_id: 117322, high_id: 117322, quality: 30, extra: 0 };
        let mut w = World { own: 7, worn: vec![entry(93)], mods_dirty: true, ..World::default() };
        w.stats.extend([(360, 100), (156, 121), (27, 3840), (1, 3805), (0x36, 87)]);
        w.refresh_mods(&db);
        assert_eq!((w.stats[&360], w.item_mods.get(&156), w.saved_stats.is_empty()), (100, None, true));
        let on_foot = fly_speed(&moving_stats(&w.stats, &w.item_mods));
        (w.worn, w.mods_dirty) = (vec![entry(1)], true);
        w.refresh_mods(&db);
        assert_eq!((w.stats[&360], w.item_mods.get(&156), w.saved_stats.get(&360)), (20, Some(&300), Some(&Some(100))));
        assert!((fly_speed(&moving_stats(&w.stats, &w.item_mods)) - on_foot - 300.0 / 275.0).abs() < 0.001);
        // (zoning: the server's list of the stats has the 20; the worn list comes again, unchanged)
        w.stats.insert(360, 20);
        (w.worn, w.mods_dirty) = (vec![entry(1)], true);
        w.refresh_mods(&db);
        assert_eq!((w.stats[&360], w.saved_stats.get(&360)), (20, Some(&Some(100))));
        (w.worn, w.mods_dirty) = (vec![entry(93)], true);
        w.refresh_mods(&db);
        assert_eq!((w.stats[&360], w.item_mods.get(&156), w.saved_stats.is_empty(), w.crafts.get(&7)), (100, None, true, None));
        // (a stat that was not held is not held again; a list's end with nothing kept does nothing)
        w.temp_stat(500, Some(3));
        w.temp_stat(500, Some(4));
        assert_eq!(w.stats[&500], 4);
        w.temp_stat(500, None);
        assert_eq!(w.stats.get(&500), None);
        w.temp_stat(360, None);
        assert_eq!(w.stats[&360], 100);
    }

    /// `MAO_GAME`: a worn Yalmaha XL (96088, in a place under the backpack's) makes one's own character its craft, NPC
    /// template 99470 at scale 20; in the backpack or taken off it does not. The craft's body loads and, flying, plays the
    /// template's walk (it has no animation for the fly action, 179).
    /// `MAO_GAME`: Arete Landing's docker (template 0x44f1, the android's body) is told to hold no weapon. Attacking, it
    /// swings its `attack-push` (the template's animation for `unarmed-rswing`, 0x40a); in a fight it stands in its
    /// `idle_unarmed` after the `unarmed-start`, and plays `unarmed-stop` when the fight is over. Sent running, it runs.
    /// A swing has the whole body, the arms too, over the fight stance and over a run: the original's movement claims
    /// no layer (FUN_1006c370 hands `SetAnimation` its action's layer, `local_c`, which FUN_1003ca14 zeroes and
    /// FUN_10010cc2 sets to `~mask & 3`: nothing for a walk, a run, an idle or a stance; its `local_14`, the 2, is the
    /// range FUN_10010929 plays, `loopstart` to `loopend`). Until 2026-12-22 the movement claimed layer 2, the spine,
    /// the arms and the head, and a swing was left the legs: no attack showed in either hand.
    #[test]
    fn a_swing_has_the_arms_over_the_stance() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = std::sync::Arc::new(ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap());
        let mut chars = Characters::new(db).unwrap();
        // (a sword in the right hand's place, 6; a pistol in the left's, 8)
        for (who, weapon, slot) in [(1u32, 0x3c1ee, 6u32), (2, 0x1dadf, 8)] {
            // (the fight under way: the stance)
            chars.parts(who, 1, 2, None, None, 0.0, 0.0, 100.0, &[], &[], &[], None, None, Some((weapon, slot)), true, None, None, None).unwrap();
            chars.parts(who, 1, 2, None, None, 0.0, 0.0, 100.0, &[], &[], &[], None, Some((weapon, slot, Instant::now(), 0, 0xb)), Some((weapon, slot)), true, None, None, None).unwrap();
            let entries = &chars.stacks[&who].0.entries;
            let swing = entries.iter().find(|e| e.priority == -2).unwrap_or_else(|| panic!("no swing in place {slot}"));
            assert_eq!(swing.plays, 3, "the swing in place {slot} plays layers {} under {:?}", swing.plays, entries.iter().map(|e| (e.priority, e.claims)).collect::<Vec<_>>());
            // (and over a run)
            chars.parts(who, 1, 2, Some(mao_formats::appearance::Action::Run), None, 0.0, 5.0, 100.0, &[], &[], &[], None, Some((weapon, slot, Instant::now(), 0, 0xb)), Some((weapon, slot)), true, None, None, None).unwrap();
            let swing = chars.stacks[&who].0.entries.iter().rev().find(|e| e.priority == -2).unwrap();
            assert_eq!(swing.plays, 3, "the swing in place {slot} on the run");
        }
    }

    #[test]
    fn a_creature_with_no_weapon_swings_and_takes_its_stance() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = std::sync::Arc::new(ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap());
        let mut chars = Characters::new(db).unwrap();
        use mao_formats::appearance::Action;
        let playing = |chars: &Characters| chars.stacks[&7].0.entries.iter().map(|e| e.id).collect::<Vec<u32>>();
        let animation = |chars: &Characters, action: u32| chars.creatures[&0x44f1].as_ref().unwrap().0.variant(action, 7).unwrap();
        // (standing, at peace: its `idle-stand`)
        chars.creature_parts(7, 0x44f1, Action::Idle, 0.0, 1.0, &[], &[], None, None, None, &[]).unwrap();
        let (stand, start, stance, stop, push, run) = (animation(&chars, 120), animation(&chars, 0x406), animation(&chars, 0x407), animation(&chars, 0x408), animation(&chars, 0x40a), animation(&chars, 101));
        assert_eq!(playing(&chars), vec![stand]);
        // (the fight begins: the start, and the stance behind it)
        chars.creature_fight.insert(7, true);
        chars.creature_parts(7, 0x44f1, Action::Idle, 0.0, 1.0, &[], &[], None, None, None, &[]).unwrap();
        assert!(playing(&chars).contains(&start) && playing(&chars).contains(&stance), "{:?}", playing(&chars));
        assert_eq!(chars.movement_keys[&7].2, stance);
        // (an attack with no weapon item in the place, template 0: the push)
        chars.creature_parts(7, 0x44f1, Action::Idle, 0.0, 1.0, &[], &[], None, None, Some((0, 0, Instant::now(), 0, 0xb)), &[]).unwrap();
        assert!(playing(&chars).contains(&push), "{:?}", playing(&chars));
        // (sent running while it fights: its run)
        chars.creature_parts(7, 0x44f1, Action::Run, 0.0, 1.0, &[], &[], None, None, None, &[]).unwrap();
        assert_eq!(chars.movement_keys[&7].2, run);
        // (the fight is over: the stop, and standing as before)
        chars.creature_fight.insert(7, false);
        chars.creature_parts(7, 0x44f1, Action::Idle, 0.0, 1.0, &[], &[], None, None, None, &[]).unwrap();
        assert!(playing(&chars).contains(&stop), "{:?}", playing(&chars));
        assert_eq!(chars.movement_keys[&7].2, stand);
    }

    #[test]
    fn a_worn_yalmaha_is_its_craft() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = std::sync::Arc::new(ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap());
        let entry = |slot: u32| inventory::Entry { slot, flags: 1, count: 1, container: (0, 0), low_id: 96088, high_id: 96088, quality: 1, extra: 0 };
        let mut w = World { own: 7, worn: vec![entry(15)], mods_dirty: true, ..World::default() };
        w.refresh_mods(&db);
        assert_eq!(w.crafts.get(&7), Some(&(99470, 20)));
        (w.worn, w.mods_dirty) = (vec![entry(70)], true);
        w.refresh_mods(&db);
        assert_eq!(w.crafts.get(&7), None);
        let mut chars = Characters::new(db).unwrap();
        let parts = chars.creature_parts(7, 99470, mao_formats::appearance::Action::Hover, 0.0, 1.0, &[], &[], None, None, None, &[]).unwrap();
        let walk = chars.creatures.get(&99470).unwrap().as_ref().unwrap().0.animation(mao_formats::appearance::Action::Walk).unwrap();
        assert_eq!(chars.movement_keys.get(&7).map(|k| (k.0, k.2)), Some((mao_formats::appearance::Action::Hover, walk)));
        // (the craft at its scale: some two metres long, a fifth of the body's 11.4)
        let k = craft_scale(20)[0];
        let (lo, hi) = parts.iter().flat_map(|p| p.vertices.iter().map(|v| v.position)).fold(([f32::MAX; 3], [f32::MIN; 3]), |(lo, hi), p| ([lo[0].min(p[0]), lo[1].min(p[1]), lo[2].min(p[2])], [hi[0].max(p[0]), hi[1].max(p[1]), hi[2].max(p[2])]));
        let longest = (0..3).map(|i| (hi[i] - lo[i]) * k).fold(0.0f32, f32::max);
        assert!((2.0..2.6).contains(&longest), "{longest}");
    }

    #[test]
    fn the_character_moves_as_a_steered_vehicle() {
        // from rest to full speed (6) in half a second, by 1/60 s steps
        let mut v = [0.0; 2];
        let mut pushed = 0;
        for _ in 0..15 {
            v = vehicle_step(v, 0.0, 1, pushed, 6.0, 1.0 / 60.0);
            pushed = 1;
        }
        assert!((v[1] - 3.0).abs() < 1e-3, "{v:?}");
        for _ in 0..30 {
            v = vehicle_step(v, 0.0, 1, 1, 6.0, 1.0 / 60.0);
        }
        assert!((v[1] - 6.0).abs() < 1e-3);
        // turning a quarter while running: the velocity turns with the body at once, its speed kept (`SetRelRot`);
        // running backwards it points back along the new facing
        let turned = vehicle_step(vehicle_turned(v, std::f32::consts::FRAC_PI_2, 1), std::f32::consts::FRAC_PI_2, 1, 1, 6.0, 1.0 / 60.0);
        assert!((turned[0] - 6.0).abs() < 1e-4 && turned[1].abs() < 1e-4, "{turned:?}");
        let back = vehicle_turned([0.0, -3.5], std::f32::consts::FRAC_PI_2, -1);
        assert!((back[0] + 3.5).abs() < 1e-4 && back[1].abs() < 1e-4, "{back:?}");
        // a stop halts at once; a turn round starts from rest the other way
        assert_eq!(vehicle_step(v, 0.0, 0, 1, 6.0, 1.0 / 60.0), [0.0, 0.0]);
        assert!((vehicle_step(v, 0.0, -1, 1, 3.5, 1.0 / 60.0)[1] + 3.5 * 2.0 / 60.0).abs() < 1e-4);
        // the turn rates: 3.5 standing and 1.5 moving, or TurnSpeed / 11000 (halved while moving)
        let mut stats = BTreeMap::new();
        assert_eq!((turn_rate(&stats, false), turn_rate(&stats, true)), (3.5, 1.5));
        stats.insert(267, 22000);
        assert_eq!((turn_rate(&stats, false), turn_rate(&stats, true)), (2.0, 1.0));
    }

    /// A cast's looping gathering drops the movement it is set over (the stack's rule); once the gathering and the release
    /// have played out, the movement is set again, whole at once. (It was not: the caster lay in its bind pose, as if
    /// dead, after every cast, until it moved: the user's "lays down, looks like they have died".)
    #[test]
    fn the_movement_comes_back_after_a_cast() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = std::sync::Arc::new(ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap());
        let mut c = Characters::new(db).unwrap();
        let key = (mao_formats::appearance::Action::Idle, 0u8, 0u32);
        let (idle, gather, release) = (100u32, 200u32, 300u32);
        let drive = |c: &mut Characters, social: Option<((u32, f32), Instant)>, looping: bool| {
            c.social_looping = looping;
            c.drive(1, key, Some((idle, 1000.0)), (0.0, 0.0, 1000.0), 1.0, social, None, None);
        };
        let run = |c: &mut Characters, seconds: f32| {
            for _ in 0..(seconds * 60.0) as usize {
                c.stacks.get_mut(&1).unwrap().0.advance(1.0 / 60.0);
            }
        };
        let ids = |c: &Characters| c.stacks[&1].0.entries.iter().map(|e| e.id).collect::<Vec<_>>();
        drive(&mut c, None, false);
        run(&mut c, 1.0);
        // (the gathering loops and, faded in, drops the idle)
        let began = Instant::now();
        drive(&mut c, Some(((gather, 800.0), began)), true);
        run(&mut c, 2.0);
        assert_eq!(ids(&c), vec![gather]);
        // (no movement set again over the looping gathering: the two would drop each other)
        drive(&mut c, Some(((gather, 800.0), began)), true);
        assert_eq!(ids(&c), vec![gather]);
        // (the release: the gathering finishes its lap, the release plays once; then the idle is back, whole)
        drive(&mut c, Some(((release, 1200.0), began + Duration::from_secs(2))), false);
        run(&mut c, 3.0);
        assert!(ids(&c).is_empty());
        drive(&mut c, Some(((release, 1200.0), began + Duration::from_secs(2))), false);
        let entries = &c.stacks[&1].0.entries;
        assert_eq!(entries.iter().map(|e| (e.id, e.weight)).collect::<Vec<_>>(), vec![(idle, 1.0)]);
    }

    /// A cast that takes time has its caster gather, then release (`CastAnimation`).
    #[test]
    fn a_cast_gathers_then_releases() {
        // (CharCastNano_t: the gathering, `spell-sys` by the items' default 376, loops while the cast takes its time; then
        // the release at oneself, 378's `spell-self`, or at another, 377's `spell-dir`, once, from the cast's end)
        let began = Instant::now();
        let cast = CastAnimation { at_self: false, began, seconds: 2.0 };
        assert_eq!(cast.at(began + Duration::from_millis(1500)), Some(("spell-sys", began, true)));
        let end = began + Duration::from_secs(2);
        assert_eq!(cast.at(end + Duration::from_millis(100)), Some(("spell-dir", end, false)));
        assert_eq!(CastAnimation { at_self: true, ..cast }.at(end), Some(("spell-self", end, false)));
        assert_eq!(cast.at(end + CAST_RELEASE_KEPT), None);
        // (the world's character plays the cast's animations before any social; a cancel, 0x89, ends them)
        let mut w = World { own: 1, ..World::default() };
        w.socials.insert(9, ("wave", began));
        w.casting.insert(9, CastAnimation { at_self: true, began: Instant::now(), seconds: 30.0 });
        assert_eq!(w.social_now(9).map(|s| (s.0, s.2)), Some(("spell-sys", true)));
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, 9), data: (0..27).map(|k| if k == 4 { 0x89 } else { 0 }).collect() }.frame(1));
        assert_eq!(w.social_now(9).map(|s| s.0), Some("wave"));
    }

    /// A nano with no attack time (an item's, an aura's) shows no casting stance; one with a time does.
    #[test]
    fn only_a_nano_that_takes_time_shows_the_casting() {
        assert!(takes_time_to_cast(Some(100)));
        assert!(!takes_time_to_cast(Some(0)));
        assert!(!takes_time_to_cast(None));
        // (a cast's time: 3 s with no skill; 600 initiative takes 3 s off; above 1200 a sixth counts; the aggression
        // setting a second either way; never under the nano's own least)
        assert_eq!(cast_seconds(300, None, 0, 0), 3.0);
        assert_eq!(cast_seconds(300, None, 600, 0), 0.0);
        assert_eq!(cast_seconds(900, None, 1800, 0), 2.0);
        assert_eq!(cast_seconds(300, None, 0, 100), 2.0);
        assert_eq!(cast_seconds(300, None, 0, -100), 4.0);
        assert_eq!(cast_seconds(300, Some(100), 2000, 100), 1.0);
        assert_eq!(cast_seconds(300, Some(1_234_567_890), 2000, 0), 0.0);
    }

    /// A flying item lifts the character when the server has taken its move to a wear place, not while the move is
    /// only asked; taken off, it sets the character down when the server has taken that; and in a swap each item
    /// counts where it was until the answer.
    #[test]
    fn a_worn_item_flies_when_the_server_has_agreed() {
        let entry = |slot: u32, low_id: u32| inventory::Entry { slot, flags: 1, count: 1, container: (0, 0), low_id, high_id: low_id, quality: 1, extra: 0 };
        let mut wings = |template: u32| template == 7;
        // (in the backpack: no; worn and nothing asked: yes)
        assert!(!worn_flight(&[entry(73, 7)], &[], &mut wings));
        assert!(worn_flight(&[entry(1, 7)], &[], &mut wings));
        // (shown at place 1 by a move from 73 still asked: not yet; the server took it: now)
        assert!(!worn_flight(&[entry(1, 7)], &[(73, 1, false)], &mut wings));
        assert!(worn_flight(&[entry(1, 7)], &[], &mut wings));
        // (taken off, the move to the backpack still asked: still flying)
        assert!(worn_flight(&[entry(80, 7)], &[(1, 80, false)], &mut wings));
        assert!(!worn_flight(&[entry(80, 7)], &[], &mut wings));
        // (swapped for a key at 73: the wings count at 1 and the key at 73 until the answer)
        let swapped = [entry(73, 7), entry(1, 9)];
        assert!(worn_flight(&swapped, &[(73, 1, true)], &mut wings));
        assert!(!worn_flight(&swapped, &[], &mut wings));
        // (another item's move does not matter)
        assert!(worn_flight(&[entry(1, 7), entry(5, 9)], &[(70, 5, false)], &mut wings));
    }

    /// The character list's figure: of 115 draws 23 are a fidget, each its own, the rest the idle.
    #[test]
    fn the_list_figure_fidgets_one_time_in_five() {
        assert_eq!((0..0x73).filter(|r| fidget(*r).is_some()).count(), 23);
        assert_eq!((fidget(0), fidget(22), fidget(23), fidget(0x72)), (Some("angry"), Some("wave"), None, None));
        // (the draw wraps at 115)
        assert_eq!(fidget(0x73 + 3), Some("bow"));
    }

    /// The equipment's lock stops a move onto a wear place and off one, and nothing between the backpack's places.
    #[test]
    fn the_locked_equipment_stays_as_it_is() {
        let pack = inventory::BACKPACK_FIRST;
        let none = |_: u32| false;
        assert!(equipment_locked(true, &none, pack + 3, 6) && equipment_locked(true, &none, 6, pack + 3) && equipment_locked(true, &none, 6, 8));
        assert!(!equipment_locked(true, &none, pack + 3, pack + 9));
        assert!(!equipment_locked(false, &none, pack + 3, 6) && !equipment_locked(false, &none, 6, pack + 3));
        // (one place locked by its item's menu: nothing worn on it, nothing taken off it; the other places as ever, and
        // a backpack place of the same number is no wear place)
        let six = |p: u32| p == 6 || p == pack + 3;
        assert!(equipment_locked(false, &six, pack + 3, 6) && equipment_locked(false, &six, 6, pack + 9) && equipment_locked(false, &six, 6, 8));
        assert!(!equipment_locked(false, &six, pack + 3, 7) && !equipment_locked(false, &six, 7, pack + 3) && !equipment_locked(false, &six, pack + 3, pack + 9));
    }

    /// A numbered line of the chat server's: its fill-ins go in in their order, a number as a number, a text's
    /// number as that text; a line the game has no text for is none.
    #[test]
    fn the_chat_servers_numbered_lines() {
        use mao_net::chat::Fill;
        let get = |n: i32| match n {
            100 => Some("%s gave %d to %s.".to_string()),
            9 => Some("the bank".to_string()),
            _ => None,
        };
        assert_eq!(chat_system_text(&get, 100, &[Fill::Text("Zed".into()), Fill::Number(5), Fill::Message(9)]).as_deref(), Some("Zed gave 5 to the bank."));
        assert_eq!(chat_system_text(&get, 100, &[Fill::Text("Zed".into()), Fill::Number(u32::MAX), Fill::Message(8)]).as_deref(), Some("Zed gave -1 to ."));
        assert_eq!(chat_system_text(&get, 101, &[]), None);
    }

    /// The mouse's steering sends its turn's start only as the side changes and the side's stop when it ends, as a
    /// capture's steering reads: 13, 10, 13, 10 as the mouse wavers, then 11.
    #[test]
    fn the_mouse_turns_are_the_originals() {
        let mut side = 0;
        let mut sent = Vec::new();
        for steered in [Some(-0.1), Some(-0.2), Some(0.1), Some(0.0), Some(0.3), Some(-0.1), Some(0.2), None, None] {
            let (now, message) = mouse_turn(side, steered);
            side = now;
            sent.extend(message);
        }
        assert_eq!(sent, [13, 10, 13, 10, 11]);
        // (steering that only went left ends with the left turn's stop; none sends nothing)
        assert_eq!((mouse_turn(0, Some(-0.1)), mouse_turn(-1, None), mouse_turn(0, None), mouse_turn(0, Some(0.0))), ((-1, Some(13)), (0, Some(14)), (0, None), (0, None)));
    }

    /// The turn keys' messages are the original's: a left turn is 12 and ends with 14, a right one 9 and 11; and one
    /// turn's key let go for the other's starts the other.
    #[test]
    fn the_turn_messages_are_the_originals() {
        assert_eq!((turn_message(0, -1), turn_message(-1, 0)), (12, 14));
        assert_eq!((turn_message(0, 1), turn_message(1, 0)), (9, 11));
        assert_eq!((turn_message(-1, 1), turn_message(1, -1)), (9, 12));
    }

    /// One's own death: nothing while its animation plays, the white when it has played out, the word to the server
    /// three seconds on and once only; a death never seen to end counts as played out after six seconds; alive again,
    /// the next death starts anew.
    #[test]
    fn the_own_death_is_told_three_seconds_after_it_played_out() {
        let t = Instant::now();
        let s = Duration::from_secs_f32;
        let mut d = OwnDeath::default();
        assert_eq!(d.step(false, None, t), DeathStep::Nothing);
        assert_eq!(d.step(true, None, t), DeathStep::Nothing);
        assert_eq!(d.step(true, Some(false), t + s(1.0)), DeathStep::Nothing);
        assert_eq!(d.step(true, Some(true), t + s(2.0)), DeathStep::Whiten);
        assert_eq!(d.step(true, Some(true), t + s(4.9)), DeathStep::Nothing);
        assert_eq!(d.step(true, Some(true), t + s(5.0)), DeathStep::Tell);
        assert_eq!(d.step(true, Some(true), t + s(30.0)), DeathStep::Nothing);
        // (alive, then dead again with no animation seen)
        assert_eq!(d.step(false, None, t + s(40.0)), DeathStep::Nothing);
        assert_eq!(d.step(true, None, t + s(50.0)), DeathStep::Nothing);
        assert_eq!(d.step(true, None, t + s(55.9)), DeathStep::Nothing);
        assert_eq!(d.step(true, None, t + s(56.0)), DeathStep::Whiten);
        assert_eq!(d.step(true, None, t + s(59.0)), DeathStep::Tell);
    }

    #[test]
    fn sitting_is_held_until_getting_up() {
        let mut w = World { own: 1, ..World::default() };
        w.add(&n3::position_update(7, n3::movement::SIT, 0.0, [1.0, 2.0, 3.0], 0));
        assert_eq!(w.held_action(7), Some(0xd5));
        // (turning on the spot keeps it seated)
        for kind in [n3::movement::TURN_LEFT_START, n3::movement::TURN_RIGHT_START, n3::movement::TURN_RIGHT_STOP, n3::movement::HEADING] {
            w.add(&n3::position_update(7, kind, 1.0, [1.0, 2.0, 3.0], 0));
            assert_eq!(w.held_action(7), Some(0xd5));
        }
        // (the keys of a seated character of one's own: nothing but the turns gets through)
        assert_eq!(seated_keys(true, true, 1, true), (false, false, 0, false));
        // (the periodic report keeps it seated; getting up or walking does not)
        w.add(&n3::position_update(7, n3::movement::FULL, 0.0, [1.0, 2.0, 3.0], 0));
        assert_eq!(w.held_action(7), Some(0xd5));
        w.add(&n3::position_update(7, n3::movement::LEAVE_SIT, 0.0, [1.0, 2.0, 3.0], 0));
        assert_eq!(w.held_action(7), None);
    }

    /// The original's captures (names blanked): one's own character comes back sitting after a logout by `/camp` (the
    /// 2026-10-31 08:42 login: its full update's movement mode is 8) and standing otherwise (the 15:05 login, mode 3).
    /// The new dynel takes the mode as it is (Gamecode FUN_1007835c, FUN_1006f587): already down, in the ground's idle,
    /// seated for the play loop (`own_seat`) and nothing to send. The server's 0x57, its answer to the sit toggle's,
    /// stands it up; sleeping or lounging, the same 0x57 only sits it up.
    #[test]
    fn one_logged_off_by_camp_comes_back_sitting() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        const CAMPED: &str = "003a00006ac80000028f45431cc94188e14844575a53000000003f3ad3e8000000003f2f04ac000006490b414141414141414141410000181241000000ab00002c74000000000126045803f90429037903e0035adc1f98000000000000640020000000002a00000000000000008000000008010001000100010001000000030000000000000000000000000000000000009d5006c100002b5b0000cf1b000366c700000000000c0956000c09560000cf1b000373eb0000000000092de600092de60000cf1b00041c94000000000009267a0009267a0000cf1b00042baa0000000000091d7e00091d7e0000cf1b0003185e0000000000091c5200091c520000cf1b0003186a0000000000091a5e00091a5e0000cf1b0003689400000000001f116a001f116a0000cf1b0003688000000000001f1106001f11060000cf1b000348e000000000001f10a2001f10a20000cf1b0003689200000000001f086e001f086e000017a60000000000041f9300000000000000010000b48b00000000000000020000b2e000000000000000030000b48c00000000000000040000b48d0000000000001b970000009d50000000000401000448dd000000000202000409f3000000000205000477e000000000000500047dce00000000000500044cb80000000000000000020000";
        const STANDING: &str = "003a00006ac80000021c43db3d084102992643d9b59900000000bf2b3025800000003f3e57ef00000f290641414141410000181241000000ab000025cf0000000000e6042d04210416042e04420430dc1559000000000000640071000000002a80000000000000000000000003010001000100010001000000030000000000000000000000000000000000009eb20615000007e20000cf1b00042bc200000000001d6e6e001d6e6e000017a6000000000003da0700000000000000010003da0500000000000000020003da0600000000000000030000000000000000000000040003da090000000000001f880000009eb200000000040100040175000000000202000409f700000000020300045ff100000000000500047f3a00000000000500044cb8000000000005000467a800000000000000000000";
        let own = 0x4bc80;
        let mut w = World { own, ..World::default() };
        w.add(&Message { kind: n3::ENTITY_INFO, identity: (n3::CHARACTER, own), data: hex(CAMPED) }.frame(1));
        assert_eq!(w.infos.get(&own).and_then(|i| i.move_mode), Some(8));
        assert_eq!(w.own_seat.take(), Some(true));
        assert_eq!(w.held_action(own), Some(0xd7));
        // (the turns and the reports keep it down; the forward key does nothing seated, as when sat down by the key)
        for kind in [n3::movement::TURN_LEFT_START, n3::movement::TURN_LEFT_STOP, n3::movement::FULL] {
            w.add(&n3::position_update(own, kind, 1.0, [1.0, 2.0, 3.0], 0));
        }
        assert_eq!((w.own_seat, w.held_action(own)), (None, Some(0xd7)));
        assert_eq!(seated_keys(true, false, 0, false), (false, false, 0, false));
        // (the server's 0x57 stands it up)
        w.add(&n3::action(own, n3::STAND));
        assert_eq!((w.own_seat.take(), w.held_action(own)), (Some(false), None));
        // (sitting down again by the key, the server's 0x56 agrees; its 0x57 to a sleeper only sits it up)
        w.add(&n3::position_update(own, n3::movement::SIT, 0.0, [1.0, 2.0, 3.0], 0));
        w.add(&n3::action(own, 0x56));
        assert_eq!((w.own_seat.take(), w.held_action(own)), (Some(true), Some(0xd5)));
        w.resting.insert(own, 0xf);
        w.add(&n3::action(own, n3::STAND));
        assert_eq!((w.own_seat, w.held_action(own)), (None, Some(0xd5)));
        // (a login after a `/quit` or a lost connection: standing, and a seat the client still thought it had is gone)
        let own = 0x4bc82;
        let mut w = World { own, ..World::default() };
        w.seated.insert(own);
        w.add(&Message { kind: n3::ENTITY_INFO, identity: (n3::CHARACTER, own), data: hex(STANDING) }.frame(1));
        assert_eq!(w.infos.get(&own).and_then(|i| i.move_mode), Some(3));
        assert_eq!((w.own_seat.take(), w.held_action(own)), (Some(false), None));
        // (another character announced sitting is drawn so; the play loop's own sitting is not touched by it)
        w.add(&Message { kind: n3::ENTITY_INFO, identity: (n3::CHARACTER, 0x4bc80), data: hex(CAMPED) }.frame(1));
        assert_eq!((w.own_seat, w.held_action(0x4bc80)), (None, Some(0xd7)));
        // (`MAO_GAME`: the bodies have the ground's idle a login in the sit mode plays)
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = std::sync::Arc::new(ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap());
        let mut chars = Characters::new(db).unwrap();
        for (breed, sex) in [(1, mao_formats::appearance::MALE), (1, mao_formats::appearance::FEMALE), (mao_formats::appearance::ATROX, 1)] {
            assert!(chars.ensure_action_file(breed, sex, 0xd7).is_some(), "{breed} {sex}");
        }
    }

    #[test]
    fn a_corpse_names_itself() {
        let hex = "00000000080000000b000000000000000042449be54167ab1442b70037000000003ec6fc78000000003f6be00f0020d97c0000000000000000006f000046f200000000001818050000001700000000000002bd00000000000002be00000000000002bf000000000000019c00000001000001680000005a000000df000000000000003b00000001000000040000000600000059000000010000019f0000c350000001a07b15cf090000002a000058f50000003d000000010000000800004650000000220000003c0000001d52656d61696e73206f6620566976697061726f7573204c697a617264000000000200000032000003f100000003000007e20000cf273a4acb800000000400000000000000010000000000000000000000000000000000000000000001f600000001000000040000590a000000000000c3507b15cf09000017a600000000000000000000000000000001000000000000000000000002000000000000000000000003000000000000000000000004000000000000000000000000";
        let data: Vec<u8> = (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect();
        assert_eq!(corpse_name(&data).as_deref(), Some("Remains of Viviparous Lizard"));
        // (NPC-022: read field by field, a message too short has none)
        assert_eq!(corpse_name(&data[..120]), None);
        assert_eq!(corpse_name(&[0, 0, 0, 2, b'x', 0]), None);
    }

    /// `MAO_CAPTURE=<a capture's dump.txt>`: the capture's server messages through the world. Every one the world has
    /// that a corpse names is that corpse's body, and none that died is left lying once its despawn has come and no
    /// corpse of its lies there. (The corpses that name one the world has not: the dead of before the arrival, and a
    /// corpse announced again after its body went.) The own character is never a corpse's body, and nothing but its
    /// own leaving takes it out of the world: the arete-20261030-1655 capture has a death of it, the corpse and the
    /// corpse's despawn after the character was set down elsewhere.
    #[test]
    fn a_captures_dead_become_their_remains() {
        let Some(path) = std::env::var_os("MAO_CAPTURE") else { return };
        let text = String::from_utf8_lossy(&std::fs::read(path).unwrap()).into_owned();
        let hex = |s: &str| (0..s.len() / 2).filter_map(|i| u8::from_str_radix(s.get(2 * i..2 * i + 2)?, 16).ok()).collect::<Vec<u8>>();
        let mut w = World::default();
        let (mut died, mut gone) = (std::collections::BTreeSet::new(), std::collections::BTreeSet::new());
        let (mut named, mut linked, mut strangers) = (0, 0, 0);
        let mut lost: Vec<String> = Vec::new();
        for line in text.lines() {
            // (`#201 1793397525.597 S>C c3 kind 2b333d6e identity (c350,7b082893) 13 bytes: 0000...`)
            let mut words = line.split_whitespace();
            let (Some(_), Some(_), Some(way), Some(_), Some("kind"), Some(kind), Some("identity"), Some(identity)) = (words.next(), words.next(), words.next(), words.next(), words.next(), words.next(), words.next(), words.next()) else { continue };
            let Some((kind, (kind_of, id))) = u32::from_str_radix(kind, 16).ok().zip(identity.trim_matches(|c| c == '(' || c == ')').split_once(',').and_then(|(a, b)| Some((u32::from_str_radix(a, 16).ok()?, u32::from_str_radix(b, 16).ok()?)))) else { continue };
            let data = hex(line.rsplit_once("bytes: ").map_or("", |p| p.1).trim());
            if way == "C>S" {
                if w.own == 0 && kind_of == 0xc350 {
                    w.own = id;
                }
                continue;
            }
            let m = Message { kind, identity: (kind_of, id), data };
            let (had, own_corpse) = (w.entities.contains_key(&w.own), w.corpses.get(&w.own).copied());
            w.add(&m.frame(1));
            // (the own character is in the world from its first announcement on, whatever comes and goes around it)
            if had && !w.entities.contains_key(&w.own) && kind != 0x43197d22 {
                lost.push(format!("{kind:08x} of ({kind_of:x},{id:x}), the own corpse {own_corpse:x?}"));
            }
            // (what the world entry tells of the character's health, and the health's own messages: `MAO_CAPTURE_HEALTH`)
            if std::env::var_os("MAO_CAPTURE_HEALTH").is_some() && id == w.own && (kind == inventory::WORLD_ENTRY || kind == 0x5e477770 && m.data.len() >= 5 && m.data[1..5] == [0, 0, 0, 99]) {
                eprintln!("{kind:08x} of the own character: health {:?} of {:?}, dead {}, a corpse's body {}", w.stats.get(&27), w.stats.get(&1), w.dead.contains_key(&w.own), w.corpses.contains_key(&w.own));
            }
            if kind == 0x5e477770 && m.data.len() >= 5 && m.data[1..5] == [0, 0, 0, 99] && id != w.own {
                died.insert(id);
            }
            if kind == 0x36510078 && kind_of == 0xc350 {
                gone.insert(id);
            }
            if kind == 0x4f474e05 && kind_of == 0xc76a {
                match mao_net::n3::corpse_of(&m.data) {
                    // (the own character's corpse is nobody's body: the character lives on elsewhere)
                    Some(dead) if dead == w.own => {}
                    Some(dead) if w.entities.contains_key(&dead) => {
                        named += 1;
                        linked += (w.corpses.get(&dead) == Some(&id)) as u32;
                    }
                    Some(_) => strangers += 1,
                    None => {}
                }
            }
        }
        let left: Vec<u32> = w.dead.keys().copied().filter(|d| gone.contains(d) && !w.corpses.get(d).is_some_and(|c| w.objects.contains_key(c))).collect();
        eprintln!("{} died; {named} corpses named one the world had, {linked} of those are its body; {strangers} named one it had not; {} left lying with no corpse after their despawn", died.len(), left.len());
        assert!(linked == named, "{linked} of {named}");
        assert!(left.is_empty(), "{left:x?}");
        assert!(lost.is_empty(), "the own character was taken out of the world by {lost:?}");
        assert!(!w.corpses.contains_key(&w.own), "the own character is a corpse's body");
    }

    /// The original's capture: the shop Antonio Stacklund keeps is announced as his (the NPC's identity where a
    /// machine's place would be). Its template is kept for the prices, and nothing is drawn or set down for it: the
    /// NPC is the shop.
    #[test]
    fn an_npcs_shop_is_no_machine_in_the_world() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let mut w = World { own: 1, ..World::default() };
        w.add(&Message { kind: 0x7f544905, identity: (0xc75b, 0x1324d839), data: hex("000000000b0000c3507b0828a10020da15000f424f000000000040000023790000000080023203000000170003ca30000002bd00000001000002be0003ca30000002bf0003ca300000019c00000001000001f500000002000001f400000000000000000000000200000032000003f100000003") }.frame(1));
        assert_eq!(w.vendor_templates.get(&0x1324d839), Some(&0x3ca30));
        assert!(!w.props.contains_key(&0x1324d839) && !w.objects.contains_key(&0x1324d839) && !w.vendors.contains_key(&0x1324d839));
    }

    /// A level-up as the original's capture of 2026-10-30 has it (level 2, 145 experience): the experience's line
    /// comes before the level's, and below level 4 the line about the points after it.
    #[test]
    fn a_level_up_tells_the_experience_first() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let mut w = World { own: 7, ..World::default() };
        w.add(&Message { kind: 0x7f405a16, identity: (0xc350, 7), data: hex("0000000002000011b2000005aa000005aa00000fd2000000000000000400000091") }.frame(1));
        assert_eq!((w.stats.get(&54), w.stats.get(&53)), (Some(&2), Some(&0x11b2)));
        let kinds: Vec<crate::chatwindow::Kind> = w.game_lines.iter().map(|l| l.kind).collect();
        assert_eq!(kinds, [crate::chatwindow::Kind::Combat, crate::chatwindow::Kind::System, crate::chatwindow::Kind::System]);
    }

    /// `MAO_GAME`: with only a pistol in the hands Brawl and Dimach are not available (the pistol's "can" flags
    /// lack their bits) though the server lists them; a katana in the other hand lets both through, and so do bare
    /// hands. The pistol's own fling shot is never refused by it.
    #[test]
    fn a_special_needs_a_weapon_that_lets_it() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = Arc::new(mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap());
        let _ = ITEM_DB.set(db);
        let entry = |slot: u32, low_id: u32| inventory::Entry { slot, flags: 0, count: 1, container: (0, 0), low_id, high_id: low_id, quality: 1, extra: 0 };
        let clear = super::door_tests::clear;
        let mut w = World { own: 7, specials_told: Some(vec![142, 144, 150]), ..World::default() };
        w.objects.insert(7, [0.0; 3]);
        w.objects.insert(9, [1.0, 0.0, 0.0]);
        assert_eq!((w.special_refusal(142, Some(9), &clear), w.special_refusal(144, Some(9), &clear)), (None, None));
        w.worn = vec![entry(6, 121567)];
        assert!(matches!(w.special_refusal(142, Some(9), &clear), Some(l) if !l.is_empty()) && matches!(w.special_refusal(144, Some(9), &clear), Some(l) if !l.is_empty()));
        assert_eq!(w.special_refusal(150, Some(9), &clear), None);
        w.worn.push(entry(8, 121969));
        assert_eq!((w.special_refusal(142, Some(9), &clear), w.special_refusal(144, Some(9), &clear)), (None, None));
        // (CMB-022: Brawl's own item, as the server lists it, reaches 3 m past the attacker's body: an object 6 m away
        // is out of reach, one 3.5 m away is not)
        w.worn.clear();
        w.special_items.insert(142, 0x11294);
        w.objects.insert(7, [0.0; 3]);
        w.objects.insert(9, [6.0, 0.0, 0.0]);
        assert!(matches!(w.special_refusal(142, Some(9), &clear), Some(l) if l.len() == 1));
        w.objects.insert(9, [3.5, 0.0, 0.0]);
        assert_eq!(w.special_refusal(142, Some(9), &clear), None);
    }

    /// A door's sound is due when it opens and when it closes, at the door's place; a door without a sound of that
    /// kind says nothing. `MAO_GAME`: the common door template's pair.
    #[test]
    fn a_door_sounds_as_it_opens_and_closes() {
        let mut w = World { own: 7, ..World::default() };
        let at = [10.0, 0.0, 20.0];
        w.door_slots.insert(3, (0x10c80003, at));
        w.door_slots.insert(4, (0x10c80004, [50.0, 0.0, 50.0]));
        w.door_sounds.insert(3, (11, 22));
        w.door_sounds.insert(4, (0, 44));
        w.doors_open.insert(3, Instant::now() + Duration::from_secs(60));
        w.doors_open.insert(4, Instant::now() + Duration::from_secs(60));
        w.tick_doors([500.0, 0.0, 500.0], NO_MESH_SPHERE);
        assert_eq!(std::mem::take(&mut w.door_sounds_due), vec![(11, at)]);
        w.tick_doors([500.0, 0.0, 500.0], NO_MESH_SPHERE);
        assert!(w.door_sounds_due.is_empty());
        w.doors_open.clear();
        w.tick_doors([500.0, 0.0, 500.0], NO_MESH_SPHERE);
        assert_eq!(std::mem::take(&mut w.door_sounds_due), vec![(22, at), (44, [50.0, 0.0, 50.0])]);
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap();
        assert_eq!(door_sound_pair(&db, 41565), (0xcfde8382, 0xc16f0487));
        assert!(!table_door_sounds(&db, 6553).is_empty());
    }

    #[test]
    fn a_running_creature_slows_when_near_death() {
        // (NPC-017: RunSpeed 550 runs at 7; at 15% health or more the same; at 7.5% health half of RunSpeed + 1000 less
        // 1000, -225, so 4.18; walking is 1.5)
        assert!((creature_run_speed(550, None) - 7.0).abs() < 1e-4);
        assert!((creature_run_speed(550, Some((150, 1000))) - 7.0).abs() < 1e-4);
        assert!((creature_run_speed(550, Some((75, 1000))) - (5.0 - 225.0 / 275.0)).abs() < 1e-4);
        assert_eq!(PATH_SPEED, 1.5);
    }

    #[test]
    fn a_pet_walks_the_path_it_is_sent_round_a_corner() {
        // (the 2026-10-31 capture's pet 0x7b1e6d64, sent running round a building: a `FollowTarget` of type 2 whose target
        // is the pet itself, its place, and six places to go by: (883.3, 916.6), (854.1, 879.9), (853.1, 919.9) ...)
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let pet = 0x7b1e6d64;
        let mut w = World { own: 1, ..World::default() };
        w.entities.insert(pet, ([870.0, 31.8, 900.0], 0));
        w.add(&Message { kind: 0x260f3671, identity: (0xc350, pet), data: hex("0002190000c3507b1e6d6400000000445cd3a041fe7ae2446527eb06445cd3a041fee148446527eb4455840042033334445bfc0044554400420333344465fc0044566c004203333444689c0044569400420d9629446c5c00445994714210df9844661ecc") }.frame(1));
        // it is put where the message has it, its body drawn where it was to catch up
        let placed = w.entities[&pet].0;
        assert_eq!(w.drawn.get(&pet), Some(&[870.0, 31.8, 900.0]));
        // and two seconds on it is ten metres along the way to the second place (a run with nothing known of it: 5 a second)
        for _ in 0..20 {
            w.walk_paths(0.1, [0.0; 3], &Footing::NONE);
        }
        let at = w.entities[&pet].0;
        let (dx, dz): (f32, f32) = (854.1 - 883.3, 879.9 - 916.6);
        let length: f32 = (dx * dx + dz * dz).sqrt();
        let along = ((at[0] - 883.3) * dx + (at[2] - 916.6) * dz) / length;
        let off = ((at[0] - 883.3) * dz - (at[2] - 916.6) * dx).abs() / length;
        assert!((placed[0] - 883.3).abs() < 0.1 && (placed[2] - 916.6).abs() < 0.1 && (along - 10.0).abs() < 0.2 && off < 0.2, "put at {placed:?}; two seconds on at {at:?}: {along} along, {off} off");
        // (its height stays its own with no ground known: the places are a metre over the ground, 32.8 where it stands at 31.8)
        assert!((at[1] - placed[1]).abs() < 1e-4 && (placed[1] - 31.86).abs() < 0.01, "{placed:?} {at:?}");
        // it goes round the corner: by every place in turn, never further from the path than the metre a place is reached at
        let places = [[883.3, 916.6], [854.1, 879.9], [853.1, 919.9], [857.7, 930.4], [858.3, 945.4], [870.3, 920.5f32]];
        let from_path = |x: f32, z: f32| {
            places.windows(2).map(|w| {
                let (ax, az, bx, bz) = (w[0][0], w[0][1], w[1][0], w[1][1]);
                let t = (((x - ax) * (bx - ax) + (z - az) * (bz - az)) / ((bx - ax).powi(2) + (bz - az).powi(2))).clamp(0.0, 1.0);
                (x - (ax + (bx - ax) * t)).hypot(z - (az + (bz - az) * t))
            }).fold(f32::MAX, f32::min)
        };
        let mut furthest: f32 = 0.0;
        let mut seconds: f32 = 2.0;
        while w.paths.contains_key(&pet) && seconds < 60.0 {
            w.walk_paths(0.05, [0.0; 3], &Footing::NONE);
            seconds += 0.05;
            let at = w.entities[&pet].0;
            furthest = furthest.max(from_path(at[0], at[2]));
        }
        // (the way is 46.9 + 40.0 + 11.5 + 15.0 + 27.6 = 141 metres, less the last metre and what the corners save:
        // some 27.5 seconds at 5 a second)
        let end = w.entities[&pet].0;
        assert!(furthest < 1.01 && (27.0..28.2).contains(&seconds) && (end[0] - 870.3).hypot(end[2] - 920.5) < 1.0, "{furthest} off the path, {seconds} s, ended at {end:?}");
    }

    /// The other things a `FollowTarget` says, as the original takes them (the captures' forms: FUN_1007382c, FUN_1007034b).
    #[test]
    fn a_path_message_stops_places_and_sets_on_the_ground() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let place = |p: [f32; 3]| p.iter().map(|v| format!("{:08x}", v.to_bits())).collect::<String>();
        let mut w = World { own: 1, ..World::default() };
        w.names.insert(8, ("Someone".into(), true));
        for id in [1, 7, 8] {
            w.entities.insert(id, ([10.0, 5.0, 10.0], 0));
        }
        let say = |w: &mut World, id: u32, data: String| w.add(&Message { kind: 0x260f3671, identity: (0xc350, id), data: hex(&data) }.frame(1));
        // a stop (type 2 following nobody, no places): the creature is where the message has it, its path gone
        w.paths.insert(7, Route::Waypoints(vec![[50.0, 5.0, 10.0]]));
        say(&mut w, 7, format!("000219000000000000000040000000{}00", place([12.0, 5.0, 10.0])));
        assert!(!w.paths.contains_key(&7) && w.entities[&7].0 == [12.0, 5.0, 10.0] && w.drawn.get(&7) == Some(&[10.0, 5.0, 10.0]), "{:?} {:?}", w.paths.get(&7), w.entities[&7]);
        // a full stop at a place (its one place, where it is): the same
        say(&mut w, 7, format!("000215000000000000000000000000{0}01{0}", place([13.0, 5.0, 10.0])));
        assert!(!w.paths.contains_key(&7) && w.entities[&7].0 == [13.0, 5.0, 10.0]);
        // a creature told to follow another character goes by its places and nowhere without them: it does not come
        // up to the other (the four metres' rule is the players' vehicle's)
        say(&mut w, 7, format!("0002190000c35000000001{}{}00", "00000000", place([13.0, 5.0, 10.0])));
        assert!(!w.paths.contains_key(&7));
        say(&mut w, 7, format!("0002190000c35000000001{}{}02{}{}", "00000000", place([13.0, 5.0, 10.0]), place([13.0, 6.0, 10.0]), place([13.0, 6.0, 40.0])));
        assert_eq!(w.paths.get(&7), Some(&Route::Waypoints(vec![[13.0, 6.0, 40.0]])));
        // a player told to follow another goes after it; told to follow itself, or nobody, it stands
        say(&mut w, 8, format!("0002190000c35000000001{}{}00", "00000000", place([10.0, 5.0, 10.0])));
        assert_eq!(w.paths.get(&8), Some(&Route::Chase(1)));
        say(&mut w, 8, format!("00011902{}{}", place([10.0, 5.0, 10.0]), place([10.0, 5.0, 40.0])));
        assert!(!w.paths.contains_key(&8));
        // one's own character is not walked
        say(&mut w, 1, format!("00011902{}{}", place([20.0, 5.0, 10.0]), place([10.0, 5.0, 40.0])));
        assert!(!w.paths.contains_key(&1) && w.entities[&1].0 == [10.0, 5.0, 10.0]);
        // a message for a creature the client has not: nothing
        say(&mut w, 9, format!("00011902{}{}", place([20.0, 5.0, 10.0]), place([10.0, 5.0, 40.0])));
        assert!(!w.paths.contains_key(&9) && !w.entities.contains_key(&9));
        // the ground: a path's first place is 0.9 over a slope that rises 0.1 a metre along z; the creature is set on the
        // slope under it (found within 1.5 under the place) and walks up the slope, not up to its places a metre over it
        let slope = |p: [f32; 3]| 4.0 + 0.1 * (p[2] - 10.0);
        let below = |p: [f32; 3], depth: f32| Some(slope(p)).filter(|h| (p[1] - depth..=p[1]).contains(h));
        let under = |p: [f32; 3]| Some(slope(p));
        let ground = Footing { below: &below, under: &under };
        say(&mut w, 7, format!("00011802{}{}", place([13.0, 4.9, 10.0]), place([13.0, 7.9, 40.0])));
        w.walk_paths(0.0, [0.0; 3], &ground);
        assert!((w.entities[&7].0[1] - 4.0).abs() < 1e-4, "{:?}", w.entities[&7].0);
        for _ in 0..10 {
            w.walk_paths(1.0, [0.0; 3], &ground);
        }
        let at = w.entities[&7].0;
        assert!((at[2] - 25.0).abs() < 1e-3 && (at[1] - 5.5).abs() < 1e-3, "{at:?}");
        // (stopped at a place: on the ground under it when that is within 1.5, else at the place's own height)
        say(&mut w, 7, format!("000215000000000000000000000000{0}01{0}", place([13.0, 5.0, 10.0])));
        w.walk_paths(1.0, [0.0; 3], &ground);
        assert_eq!(w.entities[&7].0, [13.0, 4.0, 10.0]);
        say(&mut w, 7, format!("000215000000000000000000000000{0}01{0}", place([13.0, 9.0, 10.0])));
        w.walk_paths(1.0, [0.0; 3], &ground);
        assert_eq!(w.entities[&7].0, [13.0, 9.0, 10.0]);
    }

    #[test]
    fn creatures_walk_their_paths() {
        // walked at 1.5 m/s toward the path's end, and stopped once within a metre of it (FUN_10070562)
        let mut w = World { own: 1, ..World::default() };
        w.entities.insert(7, ([0.0; 3], 0));
        w.paths.insert(7, Route::Waypoints(vec![[0.0, 0.0, 3.0]]));
        w.walk_paths(1.0, [50.0, 0.0, 0.0], &Footing::NONE);
        assert!((w.entities[&7].0[2] - 1.5).abs() < 1e-4);
        for _ in 0..30 {
            w.walk_paths(0.1, [50.0, 0.0, 0.0], &Footing::NONE);
        }
        let z = w.entities[&7].0[2];
        assert!(z > 2.0 && z < 2.16 && !w.paths.contains_key(&7), "{z}");
        // a player after oneself: stops 4 m short (FUN_100706ce), measured in three dimensions
        w.paths.insert(7, Route::Chase(1));
        for _ in 0..40 {
            w.walk_paths(1.0, [0.0, 0.0, 20.0], &Footing::NONE);
        }
        assert!((w.entities[&7].0[2] - 16.0).abs() < 1e-3);
        // (3 m along and 3 up is 4.24 m: it comes on, where on the flat it would have stood; 2.5 along and 3 up it stands)
        w.walk_paths(1.0, [0.0, 3.0, 19.0], &Footing::NONE);
        let z = w.entities[&7].0[2];
        assert!(z > 16.1 && z < 16.3, "{z}");
        w.walk_paths(1.0, [0.0, 3.0, z + 2.5], &Footing::NONE);
        assert!((w.entities[&7].0[2] - z).abs() < 1e-4);
        w.entities.get_mut(&7).unwrap().0 = [0.0, 0.0, 16.0];
        // sent running (the path message's mode 0x19): 5 a second with nothing known of it, and its own run speed
        // (a captured announcement's RunSpeed of 30: 30 / 275 + 5) once it is announced; sent walking again, 1.5
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let path = |mode: &str| Message { kind: 0x260f3671, identity: (0xc350, 7), data: hex(&format!("0001{mode}02410000000000000000000000410000000000000042c80000")) }.frame(1);
        w.add(&path("19"));
        w.walk_paths(1.0, [50.0, 0.0, 0.0], &Footing::NONE);
        assert!((w.entities[&7].0[2] - 5.0).abs() < 1e-3, "{:?}", w.entities[&7].0);
        let info = Message { kind: 0x271b3a6b, identity: (0xc350, 7), data: hex("003a0a224acb0020da15455ffedf4223dc28444ff918000000003f35f9ab000000003f340eef0000058813576f756e64656420446f636b776f726b657200108c120100000000890bb80000000100201400048448005a001f000000001c0000000000000000800000000801000100010001000100000002000000009cc21e000003f1000017a600000000000482830000000000000001000482810000000000000002000482820000000000000003000482800000000000000004000482840000000000000bd3000003213600000000020000009cc200000000040000000000") }.entity_info().unwrap();
        assert_eq!(info.run_speed, Some(30));
        w.infos.insert(7, info);
        w.walk_paths(1.0, [50.0, 0.0, 0.0], &Footing::NONE);
        assert!((w.entities[&7].0[2] - (10.0 + 30.0 / 275.0)).abs() < 1e-3);
        w.add(&path("18"));
        w.walk_paths(1.0, [50.0, 0.0, 0.0], &Footing::NONE);
        assert!((w.entities[&7].0[2] - 1.5).abs() < 1e-3);
    }

    #[test]
    fn the_shuttle_pads_teleport_is_a_move_within_the_playfield() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        // (the 2026-11-08 capture's last message: the Unicorn shuttle pad in ICC HQ sends a `c7a0` teleport with every id zero,
        // into an instance not made yet; the original client crashed on it. Here it is a move to the pad's place, nothing more.)
        let shuttle = hex("0045454000425000004458800000000000bf31dbb0800000003f382052610000c7a00000000000000000000000000000000000000000000000000000000000000000000000000000000c454540004250000044588000");
        let mut w = World { own: 0x39c16ee4, ..World::default() };
        w.entities.insert(0x39c16ee4, ([3182.0, 36.0, 880.0], 0));
        w.add(&Message { kind: 0x43197d22, identity: (0xc350, 0x39c16ee4), data: shuttle }.frame(1));
        let (p, _) = w.own_teleport.take().expect("a move within the playfield");
        assert!((p[0] - 3156.0).abs() < 0.01 && (p[1] - 52.0).abs() < 0.01 && (p[2] - 866.0).abs() < 0.01, "{p:?}");
        assert!(w.playfield_stopped.is_none() && w.entities.contains_key(&0x39c16ee4));
    }

    #[test]
    fn the_server_teleports_dynels() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        // (the 16:55 capture's move in a generated mission, c7a0: own character 0x7b1a0021 put at (121.4, 148.4, 87.8) facing 0)
        let mission = hex("0042f2dd0843146a3d42af80c40000000000000000000000003f800000610000c7a000000000000000000000000000000000000000000000000000000000000186a7000000000000001042f2dd084314752042af80c400000000");
        let mut w = World { own: 0x7b1a0021, ..World::default() };
        w.entities.insert(0x7b1a0021, ([10.0, 0.0, 10.0], 0));
        w.entities.insert(0x7b000001, ([20.0, 0.0, 20.0], 0));
        w.add(&Message { kind: 0x43197d22, identity: (0xc350, 0x7b1a0021), data: mission.clone() }.frame(1));
        let (p, q) = w.own_teleport.take().unwrap();
        assert!((p[0] - 121.43).abs() < 0.01 && (p[2] - 87.75).abs() < 0.01);
        assert_eq!(q, [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(w.entities[&0x7b1a0021].0, p);
        assert!(w.playfield_stopped.is_none() && w.entities.contains_key(&0x7b000001));
        // (another character moved the same way is put there at once, its path dropped; one the client does not have is not made)
        w.paths.insert(0x7b000001, Route::Waypoints(vec![[30.0, 0.0, 30.0]]));
        w.add(&Message { kind: 0x43197d22, identity: (0xc350, 0x7b000001), data: mission.clone() }.frame(1));
        assert_eq!(w.entities[&0x7b000001].0, p);
        assert!(!w.paths.contains_key(&0x7b000001) && w.own_teleport.is_none());
        w.add(&Message { kind: 0x43197d22, identity: (0xc350, 0x7b000002), data: mission }.frame(1));
        assert!(!w.entities.contains_key(&0x7b000002));
        // (a zoning to playfield 0x1bbd: another character's is left to its Despawn; one's own stops the playfield, its dynels gone)
        let zoning = hex("004560b583424efae1444484de00000000bf0d22f0800000003f559487610000c79c00001bbd000000000000000000009c5000001bbd0000000000000000000186a100011bbd000000083f00000000000000");
        w.add(&Message { kind: 0x43197d22, identity: (0xc350, 0x7b000001), data: zoning.clone() }.frame(1));
        assert_eq!(w.entities[&0x7b000001].0, p);
        assert!(w.playfield_stopped.is_none());
        w.add(&Message { kind: 0x43197d22, identity: (0xc350, 0x7b1a0021), data: zoning }.frame(1));
        assert!(w.playfield_stopped.is_some() && w.own_teleport.is_none());
        assert_eq!(w.entities.keys().copied().collect::<Vec<_>>(), vec![0x7b1a0021]);
    }

    #[test]
    fn a_move_start_cancels_the_cast_and_the_use() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let mut w = World { own: 0x4bc82, ..World::default() };
        w.nano_casts.gather(0x4bc82, 0x1234, &|_, _| None);
        w.socials.insert(0x4bc82, ("spell-dir", Instant::now()));
        w.socials.insert(9, ("spell-self", Instant::now()));
        // (the 15:05 capture's 0x89 then 0x92, as the server sends them on every move start)
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, 0x4bc82), data: hex("000000008900000000000000000000000000000000000000000000") }.frame(1));
        assert!(w.nano_casts.casts.is_empty() && !w.socials.contains_key(&0x4bc82) && w.socials.contains_key(&9));
        w.socials.insert(0x4bc82, ("wave", Instant::now()));
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, 0x4bc82), data: hex("000000008900000000000000000000000000000000000000000000") }.frame(1));
        assert!(w.socials.contains_key(&0x4bc82));
        // (the 08:42 capture's 0x92 naming the item used out of the open container of handle 0x70: that container refreshed;
        // any 0x92 ends the item use timer)
        w.loots = vec![Loot { identity: (0xc76a, 5), handle: 0x70, entries: Vec::new() }];
        w.timers.add(500, 0, crate::timers::ITEM, 0x40);
        assert!(w.timers.has(crate::timers::ITEM));
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, 0x4bc82), data: hex("000000009200000000000000000000000000000000000000000000") }.frame(1));
        assert!(!w.loot_changed && !w.timers.has(crate::timers::ITEM));
        w.add(&Message { kind: 0x5e477770, identity: (0xc350, 0x4bc82), data: hex("0000000092000000000000006b0070000100000000000000000000") }.frame(1));
        assert!(w.loot_changed && !w.loots.is_empty());
    }
}

#[cfg(test)]
mod prop_anim_tests {
    use super::prop_anim_time;

    /// The hit that kills the client's own character names what it died of: the game's line is told once, the health
    /// is nothing, and the death's own message makes the character dead (no moving, attacking or using until the
    /// server gives it health or a place again).
    #[test]
    fn the_own_death_is_told_and_leaves_no_health() {
        let hex = |s: &str| -> Vec<u8> { (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect() };
        let (own, robot) = (0x7b1e5338u32, 0x7b431329u32);
        let mut w = super::World { own, ..Default::default() };
        w.stats.insert(27, 7);
        // (an `AttackInfo` from the robot on the own character: 7 points, the reason 4, a weapon)
        let hit = format!("0000000007ffffffff000000000000c350{own:08x}000000040000000300000000");
        w.add(&super::Message { kind: 0x46002f16, identity: (0xc350, robot), data: hex(&hit) }.frame(own));
        assert_eq!(w.stats.get(&27), Some(&0));
        let told = w.game_lines.len();
        assert!(told >= 1);
        // (the same reason again: a second line, as FUN_1005b3d8 tells each message's reason, DTH-004)
        w.add(&super::Message { kind: 0x46002f16, identity: (0xc350, robot), data: hex(&hit) }.frame(own));
        assert_eq!(w.game_lines.iter().filter(|l| l.text == crate::feedback::death(4).unwrap()).count(), 2);
        // (the death: `CharacterAction` 99 from the own character with its animation)
        w.entities.insert(own, ([3493.4, 5.1, 878.6], 0));
        w.add(&super::Message { kind: 0x5e477770, identity: (0xc350, own), data: hex("000000006300000000000000000000000000000000000001f40000") }.frame(own));
        assert!(w.own_dead && w.dead_health == 0);
        // (its corpse, which names it, where it fell: the character is not that corpse's body, and stays in the world
        // when the server takes the corpse away, as it does once the character is set down far from it)
        let corpse = format!("00000000080000000b0000000000000000455a567a40a38520445ba9990000000000{}0000019f0000c350000001a0{own:08x}0000002a0000170c", "00");
        w.add(&super::Message { kind: 0x4f474e05, identity: (0xc76a, 0x103e821), data: hex(&corpse) }.frame(own));
        assert!(!w.corpses.contains_key(&own) && w.objects.contains_key(&0x103e821));
        assert!((w.entities[&own].0[0] - 3493.4).abs() < 0.01);
        w.add(&super::Message { kind: 0x36510078, identity: (0xc76a, 0x103e821), data: hex("01") }.frame(own));
        assert!(w.entities.contains_key(&own) && !w.objects.contains_key(&0x103e821));
        // (a hit on somebody else that kills tells the client nothing of a death)
        let mut w = super::World { own, ..Default::default() };
        let other = format!("0000000007ffffffff000000000000c350{robot:08x}000000040000000300000000");
        w.add(&super::Message { kind: 0x46002f16, identity: (0xc350, own), data: hex(&other) }.frame(own));
        assert!(w.game_lines.iter().all(|l| l.text != crate::feedback::death(4).unwrap()));
    }

    /// A built-in machine is used by the id the server gave its record: by the record's place among its kind in the
    /// table, not by the number in its table id (Arete Landing: the machines' numbers skip 5; the runs are those of a
    /// live entering, 2026-11-10, and the original's capture has the sixth machine announced as `first + 5` where the
    /// table has number 6).
    #[test]
    fn a_built_in_machine_goes_by_its_place_in_the_table() {
        let mut w = super::World { own: 1, ..Default::default() };
        w.instance_runs = vec![(0xc748, 0, 1, 0x10c16884), (0xc73d, 1, 1, 0x58b158e2), (0xc75b, 2, 8, 0x1324d82c), (0xc73d, 0xa, 0x10, 0x58b158e3), (0xc748, 0x1a, 1, 0x10c16885)];
        let row = |kind: u32, number: u32| (kind, 0xc000_1999 | number << 16, [0.0f32; 3], 0u32, String::new());
        w.table = vec![row(0xc73d, 0x10)];
        w.table.extend([0, 1, 2, 3, 4, 6, 7, 8].map(|n| row(0xc75b, n)));
        w.table.extend((0..0x10).map(|n| row(0xc73d, n)));
        assert_eq!(w.used(0xc75b, 0xc006_1999), (0xc75b, 0x1324d831));
        assert_eq!(w.used(0xc75b, 0xc008_1999), (0xc75b, 0x1324d833));
        assert_eq!(w.used(0xc75b, 0xc000_1999), (0xc75b, 0x1324d82c));
        // (the terminals: the first of the table has a run of its own, the others follow in the second)
        assert_eq!(w.used(0xc73d, 0xc010_1999), (0xc73d, 0x58b158e2));
        assert_eq!(w.used(0xc73d, 0xc000_1999), (0xc73d, 0x58b158e3));
        // (a thing that is not the table's keeps its id)
        assert_eq!(w.used(0xc73d, 0x58b15906), (0xc73d, 0x58b15906));
        // An item let go over a built-in object is used on the server's identity for it, as a click's use is (a lock pick
        // on the Merchant's Strongbox went to the client's own id and did nothing); a character stays a character.
        let pick = (0x68, 0x42);
        assert_eq!(w.item_used_on(1, 7, pick, (0xc73d, 0xc010_1999)), mao_net::n3::use_item_on(1, 7, pick, (0xc73d, 0x58b158e2)));
        assert_eq!(w.item_used_on(1, 7, pick, (mao_net::n3::CHARACTER, 0x7b1e5470)), mao_net::n3::use_item_on_character(1, 7, pick, (mao_net::n3::CHARACTER, 0x7b1e5470)));
    }

    /// A new level's message (this client's test character reaching level 3, 2026-11-10: the first 28 bytes as the trace
    /// showed them, the rest laid out as the original's capture has it) gives the character its level, its experience
    /// and the span the experience bar shows.
    #[test]
    fn a_new_level_sets_the_experience_span() {
        let hex = |s: &str| -> Vec<u8> { (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect() };
        let mut w = super::World { own: 7, ..Default::default() };
        w.stats.extend([(54, 2), (52, 4240), (57, 1450), (350, 4050)]);
        w.add(&super::Message { kind: 0x7f405a16, identity: (0xc350, 7), data: hex("00000000030000209b0000109000000fd200001bee000000000000000400000104") }.frame(7));
        let stat = |k: u32| w.stats.get(&k).copied();
        assert_eq!((stat(54), stat(52), stat(53), stat(57), stat(350)), (Some(3), Some(4240), Some(8347), Some(4050), Some(7150)));
        assert_eq!(crate::stats::experience(&w.stats), (Some(190), Some(3100)));
        // (the experience that made the level, 0x104, then the level's line and, below level 4, the points')
        assert_eq!(w.game_lines.len(), 3);
        // (another character's level is not the client's)
        let mut w = super::World { own: 7, ..Default::default() };
        w.add(&super::Message { kind: 0x7f405a16, identity: (0xc350, 8), data: hex("00000000030000209b0000109000000fd200001bee000000000000000400000104") }.frame(7));
        assert!(!w.stats.contains_key(&54) && w.game_lines.is_empty());
    }

    /// `MAO_GAME`: a thing the server tells of (a gas fire of Arete Landing, as the original's capture of 2026-10-30 has
    /// it) is drawn by its template's model and can be used; when the server takes it away it is gone.
    #[test]
    fn a_thing_told_of_goes_when_the_server_takes_it_away() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let _ = super::ITEM_DB.set(std::sync::Arc::new(mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap()));
        let hex = |s: &str| -> Vec<u8> { (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect() };
        let mut w = super::World { own: 1, ..Default::default() };
        let told = "000000000b0000000000000000456318f3422ba0324450cde2000000003b521a7100000000bf7fffaa0020da15000f424f00000000006f0000237900000000800a222100000017000483cb000002bd00000001000002be000483cb000002bf000483cb0000019c00000001000001f500000000000001f40000000000000000";
        w.add(&super::Message { kind: 0x3b11256f, identity: (0xc73d, 0x58dd9b36), data: hex(told) }.frame(1));
        assert!(w.props.contains_key(&0x58dd9b36) && w.objects.contains_key(&0x58dd9b36));
        // (told to stand still: `AnimPlay` and `AnimPos` 0)
        assert_eq!(w.prop_anim.get(&0x58dd9b36).map(|a| (a.0, a.1)), Some((0, 0)));
        w.add(&super::Message { kind: 0x36510078, identity: (0xc73d, 0x58dd9b36), data: vec![1] }.frame(1));
        assert!(!w.props.contains_key(&0x58dd9b36) && !w.objects.contains_key(&0x58dd9b36) && !w.terminals.contains_key(&0x58dd9b36));
    }

    /// A thing's model stands still unless its `AnimPlay` says otherwise (Gamecode FUN_10088970): a crate's doors stay
    /// shut, a looping one follows the clock, an opening one runs once to its end and stays there.
    #[test]
    fn a_things_model_plays_as_its_stats_say() {
        // (no play: the first pose, or the end with `AnimPos` 2)
        assert_eq!(prop_anim_time(0, 0, 5.0, 7.3, 1.0), None);
        assert_eq!(prop_anim_time(1, 0, 5.0, 7.3, 1.0), None);
        assert_eq!(prop_anim_time(1, 2, 5.0, 7.3, 1.0), Some(1.0));
        // (round and round, forward and backward)
        assert_eq!(prop_anim_time(2, 0, 5.0, 7.25, 1.0), Some(7.25));
        assert_eq!(prop_anim_time(4, 0, 5.0, 7.25, 1.0), Some(0.75));
        // (once: opening from the start, closing from the end)
        assert_eq!(prop_anim_time(3, 1, 0.25, 7.3, 1.0), Some(0.25));
        assert_eq!(prop_anim_time(3, 1, 5.0, 7.3, 1.0), Some(1.0));
        assert_eq!(prop_anim_time(5, 2, 0.25, 7.3, 1.0), Some(0.75));
        assert_eq!(prop_anim_time(5, 2, 5.0, 7.3, 1.0), Some(0.0));
        // (a model without an animation)
        assert_eq!(prop_anim_time(2, 0, 5.0, 7.3, 0.0), None);
    }
}

#[cfg(test)]
mod org_answer_tests {
    /// `/tower`: `create` whatever is selected and `terminate` with a tower selected are the server's commands,
    /// in any case of the letters, only as the whole rest of the line; everything else is the service towers'
    /// command, said to be none without a pet, said to be wrong when it is no pet command.
    /// A site stands in for its tower when the tower is no character here, from 35 m to the bound, on the list's own
    /// playfield.
    #[test]
    fn a_site_stands_in_for_a_tower_out_of_sight() {
        let site = |tower: u32, x: f32| mao_net::landcontrol::Tower { site: (0xc354, tower), tower: (0xc350, tower), position: [x, 0.0, 0.0], mesh: 201334, record: 201637, scale: 1.09, side: 0, class: 4 };
        let mut w = World { own: 1, playfield: 655, tower_playfield: 655, ..World::default() };
        w.entities.insert(1, ([0.0; 3], 0));
        w.towers.insert(655, vec![site(10, 20.0), site(11, 40.0), site(12, 300.0), site(13, 900.0), site(14, 50.0)]);
        // (the tower of site 14 is in sight)
        w.entities.insert(14, ([50.0, 0.0, 0.0], 0));
        let ids = |w: &World| w.tower_stand_ins().iter().map(|s| s.0 & 0x7fff_ffff).collect::<Vec<u32>>();
        assert_eq!(ids(&w), [11, 12]);
        assert_eq!(w.tower_stand_ins()[0], (11 | 0x8000_0000, 201637, [40.0, 0.0, 0.0], 1.09));
        // (another playfield's list is not this one's)
        w.playfield = 540;
        assert!(w.tower_stand_ins().is_empty());
    }

    /// The towers' lightning rolls through each fifth second of the clock, between towers that are characters here
    /// and less than 50 m apart.
    #[test]
    fn the_towers_lightning_rolls_in_each_fifth_second() {
        let site = |tower: u32, x: f32| mao_net::landcontrol::Tower { site: (0xc354, tower), tower: (0xc350, tower), position: [x, 0.0, 0.0], mesh: 201334, record: 201637, scale: 1.09, side: 0, class: 4 };
        let mut w = World { own: 1, playfield: 655, tower_playfield: 655, ..World::default() };
        w.towers.insert(655, vec![site(10, 0.0), site(11, 40.0), site(12, 95.0), site(13, 20.0)]);
        // (the tower of site 13 is no character here; 12 is 55 m from 11 and 95 m from 10)
        for (id, x) in [(10, 0.0), (11, 40.0), (12, 95.0)] {
            w.entities.insert(id, ([x, 0.0, 0.0], 0));
        }
        let second = |w: &mut World| {
            for _ in 0..60 {
                w.tower_lightning(1.0 / 60.0);
            }
            std::mem::take(&mut w.tower_bolts_made)
        };
        // (the clock's first second is one of them: 0 % 5)
        let first = second(&mut w);
        assert!(!first.is_empty() && first.len() < 12, "{first:?}");
        assert!(first.iter().all(|&(a, b)| (a, b) == (10, 11) || (a, b) == (11, 10)), "{first:?}");
        // (the four seconds after it roll nothing)
        w.tower_clock = 1.01;
        for _ in 0..3 {
            assert!(second(&mut w).is_empty());
        }
        w.tower_clock = 5.01;
        assert!(!(0..4).flat_map(|_| { w.tower_clock = 5.01; second(&mut w) }).collect::<Vec<_>>().is_empty());
        // (a pass of the loop however long is one round; another playfield's list is not this one's)
        w.tower_clock = 10.01;
        w.playfield = 540;
        assert!(second(&mut w).is_empty());
    }

    /// `MAO_GAME`: each of the fourteen reasons has a text in the game's texts; none past them.
    #[test]
    fn the_attack_refusals_have_their_texts() {
        assert_eq!((super::attack_refusal(0), super::attack_refusal(15)), (None, None));
        assert_eq!((super::attack_refusal(10), super::attack_refusal(13)), (Some("Feedback_DefenseShieldEnabled"), Some("Feedback_TowersCanOnlyBeAttackedWhenGaslevelBelow75")));
        if std::env::var_os("MAO_GAME").is_some() && let Some(texts) = crate::feedback::texts() {
            for reason in 1..=14 {
                let name = super::attack_refusal(reason).unwrap();
                assert!(texts.named(110, name).is_some(), "{name}");
            }
        }
    }

    #[test]
    fn the_tower_line_goes_three_ways() {
        use super::{TowerStep, tower_step};
        assert_eq!((tower_step("create", false, false), tower_step("CREATE", true, true)), (TowerStep::Server("tower create"), TowerStep::Server("tower create")));
        assert_eq!(tower_step("Terminate", true, false), TowerStep::Server("tower terminate"));
        assert_eq!(tower_step("terminate", false, false), TowerStep::Say("Feedback_YouHaveNoServiceTower"));
        assert_eq!(tower_step("create now", true, false), TowerStep::Say("Feedback_YouHaveNoServiceTower"));
        assert_eq!(tower_step("info", false, true), TowerStep::Say("Feedback_InvalidTowerCommand"));
        match tower_step("all terminate", false, true) {
            TowerStep::Command(line) => assert_eq!((line.names, line.command), (vec!["all".to_string()], 10)),
            other => panic!("{other:?}"),
        }
        // (no tower selected: `terminate` is the service towers' own)
        assert!(matches!(tower_step("terminate", false, true), TowerStep::Command(line) if line.command == 10 && line.names.is_empty()));
    }

    use super::*;

    #[test]
    fn an_organizations_info_is_a_page_and_types_are_roman() {
        assert_eq!((roman(1), roman(4), roman(9), roman(14), roman(1994), roman(3999)), ("I".into(), "IV".into(), "IX".into(), "XIV".into(), "MCMXCIV".into(), "MMMCMXCIX".into()));
        assert_eq!((roman(0), roman(4000)), ("0".to_string(), "4000".to_string()));
        let info = n3::OrgInfo { organization: (0xdeaa, 1), name: "Testers".into(), governing_form: "Republic".into(), leader: "Abc".into(), rank: "Member".into(), areas: vec![n3::OrgArea { playfield: 0, name: "Site 4".into(), level: 120, kind: 4 }], ..Default::default() };
        let page = org_info_page(&info);
        for part in ["Testers", "Republic", "Abc", "Member", "Site 4", "IV", "120", "<br>"] {
            assert!(page.contains(part), "{part}: {page}");
        }
        assert!(!page.contains("\r\n"));
        // (no rank and no areas: neither part)
        let bare = org_info_page(&n3::OrgInfo { name: "Testers".into(), ..Default::default() });
        assert!(!bare.contains("Site") && bare.len() < page.len());
    }
}
