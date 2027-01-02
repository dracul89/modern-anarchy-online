//! N3 messages (frame kind 10): the game world's traffic. The body is a
//! `u32` message type, the identity of the object it concerns (a `u32`
//! type, 0xc350 for characters, and a `u32` instance) and the rest.
//!
//! Only what the captures show is decoded so far.

use crate::frame::{Frame, N3};

pub const CHARACTER: u32 = 0xc350;

/// A character or creature's description (its position among other
/// things; its name is at the end).
pub const ENTITY_INFO: u32 = 0x271b3a6b;
/// The client's own position update.
pub const POSITION_UPDATE: u32 = 0x54111123;
/// Movement types of a [`POSITION_UPDATE`] (`Movement_n::MovementAction_e`): the start/stop and turn types from when the original
/// client sends them in the captures; `FULL` from `n3EngineClientAnarchy_t::CheckMotionUpdate` and `StartTeleportTry` in
/// Gamecode.dll, which send `MovementChanged(0x16)`.
pub mod movement {
    pub const FORWARD_START: u8 = 1;
    pub const FORWARD_STOP: u8 = 2;
    pub const BACKWARD_START: u8 = 3;
    pub const BACKWARD_STOP: u8 = 4;
    /// The strafes (`MovementType`): the captures carry them for the other characters about.
    pub const STRAFE_RIGHT_START: u8 = 5;
    pub const STRAFE_RIGHT_STOP: u8 = 6;
    pub const STRAFE_LEFT_START: u8 = 7;
    pub const STRAFE_LEFT_STOP: u8 = 8;
    /// The turns, by the original's transition table (Gamecode FUN_1006cb58): case 9 is `TurnRightStartTransitionAction_t`
    /// (10 the mouse's), 11 the right turn's stop (taken only while turning right), 0xc `TurnLeftStartTransitionAction_t`
    /// (0xd the mouse's), 0xe the left turn's stop. The captures agree: the heading (twice the angle of the rotation's y
    /// and w) grows from a 9 to its 11 and falls from a 12 to its 14, and the 9s and 11s, the 12s and 14s come in pairs.
    /// Until 2026-11-15 a left turn was sent as 9, a right one as 11 and every stop as 12: the server took each stop for
    /// a left turn begun and walked its own copy of the character round in a circle from there, into whatever stood
    /// beside the path (the user was zoned by a Whom-Pah seven metres off: the server's place for the character in its
    /// teleport message was the booth's).
    pub const TURN_RIGHT_START: u8 = 9;
    pub const TURN_RIGHT_STOP: u8 = 11;
    pub const TURN_LEFT_START: u8 = 12;
    pub const TURN_LEFT_STOP: u8 = 14;
    /// The mouse's turns (cases 10 and 0xd, `MouseTurnRightStartTransitionAction_t` and its left twin). Steering
    /// with the mouse (`N3Msg_MouseMovement`, Gamecode 0x100196b3) sends one only as the turn changes sides: a
    /// movement to the right while the character turns left or not at all sends 10, one to the left while it turns
    /// right or not at all sends 13, and every other movement only turns the character where it is (the periodic
    /// report tells the server). Letting go (`N3Msg_EndMouseMovement` 0x10019aa0) sends the stop of the side it was
    /// on, 11 or 14. A capture's steering reads 13, 10, 13, 10 ... as the mouse wavers, then 11.
    pub const MOUSE_TURN_RIGHT_START: u8 = 10;
    pub const MOUSE_TURN_LEFT_START: u8 = 13;
    /// The jump's start (`JumpStartTransitionAction_t`, case 0xf of the table; the captures show 15 as the height begins
    /// to rise). Its end, case 0x10 (`JumpStopTransitionAction_t`), is the character's own business: the original sends
    /// no 16 in any capture (some 870 jumps), and nothing else as it lands.
    pub const JUMP_START: u8 = 15;
    pub const JUMP: u8 = JUMP_START;
    /// The full position report: the original sends it after 5 s in motion without another movement message, when the heading
    /// turns more than 0.17 rad within 0.25 s, and at once to ask the server to zone (a teleport try, when the character touches
    /// a door or stands in a zone's teleportal).
    pub const FULL: u8 = 22;
    /// The periodic report while moving is the full one.
    pub const UPDATE: u8 = FULL;
    /// Every movement ended at once (`FullStopTransitionAction_t`, case 0x15 of the table).
    pub const FULL_STOP: u8 = 0x15;
    /// Switching the movement mode (cases 0x17..0x1d: frozen, walk, run, swim, crawl, sneak, fly).
    pub const WALK_MODE: u8 = 0x18;
    pub const RUN_MODE: u8 = 0x19;
    /// Swimming, and leaving it for the walk or run before (`SwitchToSwimModeTransitionAction_t`,
    /// `LeaveSwimModeTransitionAction_t`: the character asks for them as its vehicle enters and leaves deep liquid).
    pub const SWIM_MODE: u8 = 0x1a;
    pub const LEAVE_SWIM: u8 = 0x23;
    /// A new heading while standing: the left turn's stop, which carries the heading.
    pub const HEADING: u8 = TURN_LEFT_STOP;
    /// Sitting down on the ground and getting up (`SwitchToSitGroundModeTransitionAction_t`, `LeaveSitModeTransitionAction_t`:
    /// `N3Msg_StartCamping` sends the first, `N3Msg_MovementChanged(0x1e)`).
    pub const SIT: u8 = 30;
    pub const LEAVE_SIT: u8 = 37;
}

/// The server's announcement of the playfield the character is in (at login
/// and after zoning): the identity's instance is the playfield number and
/// the data holds the arrival position.
pub const PLAYFIELD: u32 = 0x5f4b1a39;

/// The server's game clock (`GameTimeMessage`): the handler at 0x10039800 in Gamecode gives `GameTime_t::Update` the
/// message's float (seconds into the 27-hour day), the day period, the day count and the server's time.
pub const GAME_TIME: u32 = 0x5f52412e;

/// The first thing the client sends after entering.
pub const READY: u32 = 0x570c2039;

/// The inside of an owned building ([`Message::owned_building`]).
#[derive(Clone, Debug, PartialEq)]
pub struct OwnedBuilding {
    /// The instance's number (the proxy's).
    pub instance: u32,
    /// The playfield whose rooms it is.
    pub template: u32,
    /// The playfield the building stands in and a place there, when the message says (version 4).
    pub outside: Option<((u32, u32), [f32; 3])>,
}

/// A generated building's layout ([`Message::generated`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Generated {
    /// The building's size in 10-unit blocks.
    pub width: u16,
    pub height: u16,
    /// How far up each floor is.
    pub floor_step: u16,
    /// The playfield whose rooms are copied.
    pub template: u32,
    pub ambient: [u8; 3],
    pub rooms: Vec<GeneratedRoom>,
}

/// One room of a [`Generated`] building: the template room, its floor, its block on the grid and its quarter turns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GeneratedRoom {
    pub room: u16,
    pub floor: i8,
    pub x: u8,
    pub y: u8,
    pub turn: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub kind: u32,
    pub identity: (u32, u32),
    pub data: Vec<u8>,
}

impl Message {
    pub fn parse(frame: &Frame) -> Option<Message> {
        if frame.kind != N3 || frame.body.len() < 12 {
            return None;
        }
        let long = |at: usize| u32::from_be_bytes(frame.body[at..at + 4].try_into().unwrap());
        Some(Message { kind: long(0), identity: (long(4), long(8)), data: frame.body[12..].to_vec() })
    }

    /// A frame from a character (`source`) to the server.
    pub fn frame(&self, source: u32) -> Frame {
        let mut body = self.kind.to_be_bytes().to_vec();
        body.extend_from_slice(&self.identity.0.to_be_bytes());
        body.extend_from_slice(&self.identity.1.to_be_bytes());
        body.extend_from_slice(&self.data);
        Frame { kind: N3, source, destination: 2, body }
    }

    /// The position of a [`POSITION_UPDATE`]: the movement type, the
    /// rotation (a quaternion, x y z w) and the position. The same message
    /// goes both ways (the server sends other characters' to the client).
    pub fn movement(&self) -> Option<(u8, [f32; 4], [f32; 3])> {
        if self.kind != POSITION_UPDATE || self.data.len() < 30 {
            return None;
        }
        let f = |at: usize| f32::from_be_bytes(self.data[at..at + 4].try_into().unwrap());
        Some((self.data[1], [f(2), f(6), f(10), f(14)], [f(18), f(22), f(26)]))
    }

    /// The rotation of an [`ENTITY_INFO`] (a quaternion, x y z w), found
    /// where the captures put it, after the position.
    pub fn rotation(&self) -> Option<[f32; 4]> {
        if self.kind != ENTITY_INFO || self.data.len() < 38 {
            return None;
        }
        let f = |at: usize| f32::from_be_bytes(self.data[at..at + 4].try_into().unwrap());
        Some([f(22), f(26), f(30), f(34)])
    }

    /// The position of an [`ENTITY_INFO`]: `x y z` (the world is Y-up).
    /// Found by where the captures put it; the fields before it
    /// (a byte, a flag byte, a word, the playfield instance) aren't
    /// understood yet.
    pub fn position(&self) -> Option<[f32; 3]> {
        if self.kind != ENTITY_INFO || self.data.len() < 22 {
            return None;
        }
        let f = |at: usize| f32::from_be_bytes(self.data[at..at + 4].try_into().unwrap());
        Some([f(10), f(14), f(18)])
    }
}

/// The client's first message after entering the world.
pub fn ready(character: u32) -> Frame {
    Message { kind: READY, identity: (CHARACTER, character), data: vec![1] }.frame(character)
}

/// The action a new connection starts with (`0x57`, sent after ready as the
/// original does): characters enter the world in a state where the server
/// ignores their movement, and this frees them.
pub const STAND: u8 = 0x57;

/// `CharacterActionType.Logout` (named so in the AOSharp sources): the character sits and the
/// server starts a logout countdown (about 30 s) that standing up (`STAND`) cancels. The server
/// answers with a `0x7a` (StopLogout) broadcast. This is what the original sends at the end of a
/// session: players sit to log out.
pub const LOGOUT: u8 = 0x78;
/// `N3Msg_StopCamping` (Gamecode 0x1001cb63): the timed logout given up (CharacterAction 0x79).
pub const STOP_LOGOUT: u8 = 0x79;

/// The character tells the server it lies dead (`CharacterAction` 0x98, the protocol's `Die`): the original's `CharDie_t`
/// sends it for the client's own character three seconds after its death's animation has played out (its frame,
/// Gamecode FUN_1007bad5: `FUN_10072a88(identity, no target, 0, 0x98, no parameters, "")`), and the server then sets the
/// character down where it comes back to life. Without it the server waits a minute.
pub const DIE: u8 = 0x98;

/// The battlestation's queue (the signup terminal's window, GUI.dll `SignupTerminal_c`): the character joins it
/// (`N3Msg_AddToQueue`, Gamecode 0x1001d76c), asks how it stands (`N3Msg_GetInfo`, 0x1001da73) and leaves it
/// (`N3Msg_LeaveQueue`, 0x1001dca0).
pub const QUEUE_JOIN: u8 = 0xfd;
pub const QUEUE_INFO: u8 = 0xfe;
pub const QUEUE_LEAVE: u8 = 0xff;

/// One of the queue's three actions. Each is `FUN_10072a88(own identity, own identity, 0, the action, (0, side), "")`:
/// a `CharacterAction` whose target is the character itself and whose second parameter is the side (0 for the two
/// that have none). From the decompile alone: none is in a capture.
pub fn queue_action(character: u32, code: u8, side: u32) -> Frame {
    character_action(character, u32::from(code), (CHARACTER, character), (0, side))
}

/// A `CharacterAction` as its class writes it (`CharacterActionIIR_t`, made by Gamecode FUN_10072a88 and written by
/// 0x100729bc): the lead byte 0, the action (a whole word: the laser target's are above 0xff), a word of 0, the
/// first identity, the second (two words: an identity, or two parameters) and an empty text's length.
pub fn character_action(character: u32, action: u32, first: (u32, u32), second: (u32, u32)) -> Frame {
    let mut data = vec![0u8; 27];
    data[1..5].copy_from_slice(&action.to_be_bytes());
    for (at, word) in [(9, first.0), (13, first.1), (17, second.0), (21, second.1)] {
        data[at..at + 4].copy_from_slice(&word.to_be_bytes());
    }
    Message { kind: 0x5e477770, identity: (CHARACTER, character), data }.frame(character)
}

/// `SpawnMech` (`464d000a`, Gamecode's `SpawnMechIIR_t`, made by FUN_10079d57 for `N3Msg_ActivateMech`; its reader
/// FUN_10079c1d takes one number): the vehicle ordered, a finished global research goal's number, or 0 to leave the
/// vehicle the character sits in. From the decompile alone: none is in a capture.
pub fn spawn_mech(character: u32, vehicle: u32) -> Frame {
    let mut data = vec![0u8];
    data.extend_from_slice(&vehicle.to_be_bytes());
    Message { kind: 0x464d000a, identity: (CHARACTER, character), data }.frame(character)
}

/// `QueueUpdate` (`2c2f061c`, Gamecode's `QueueUpdateIIR_t`: its reader FUN_10131ddd takes one number after the
/// header's byte): the character's place in the battlestation's queue, below 0 when it is in it already.
pub const QUEUE_UPDATE: u32 = 0x2c2f061c;

pub fn queue_place(m: &Message) -> Option<i32> {
    (m.kind == QUEUE_UPDATE).then(|| m.data.get(1..5).map(|b| i32::from_be_bytes(b.try_into().unwrap()))).flatten()
}

/// A `5e477770` action message (the action byte after four zero bytes, 27
/// bytes of data).
pub fn action(character: u32, code: u8) -> Frame {
    let mut data = vec![0u8; 27];
    data[4] = code;
    Message { kind: 0x5e477770, identity: (CHARACTER, character), data }.frame(character)
}

/// `5e477770` action `0x13`: cast a nano program (by its id) at a character, or at oneself when `target` is `None`. The layout
/// is from the captured casts: four zero bytes, the action, four zero bytes, the target identity (type, id; zeros for none), the
/// nano identity (type `0xcf1b`, id) and two zero bytes.
pub fn cast_nano(character: u32, target: Option<u32>, nano: u32) -> Frame {
    let mut data = vec![0u8; 5];
    data[4] = 0x13;
    data.extend_from_slice(&[0; 4]);
    let (kind, id) = target.map_or((0, 0), |t| (CHARACTER, t));
    for word in [kind, id, 0xcf1b, nano] {
        data.extend_from_slice(&word.to_be_bytes());
    }
    data.extend_from_slice(&[0; 2]);
    Message { kind: 0x5e477770, identity: (CHARACTER, character), data }.frame(character)
}

/// The text of a `ChatText` (`5f4b442a`: the game's own lines, such as "Tarasque is no longer immortal."): two zero bytes, the text's
/// length and the text.
pub fn chat_text(data: &[u8]) -> Option<String> {
    let n = *data.get(2)? as usize;
    let text = data.get(3..3 + n)?;
    (data[..2] == [0, 0] && n > 0).then(|| String::from_utf8_lossy(text).into_owned())
}

/// The plain text of a `FormatFeedback` (`206b4b73`: "You successfully perform a Quick Bash attack."): the message is a compact
/// markup of tags and strings, and a string is a letter `s`, its length with the closing zero counted, the characters and a zero.
/// The first such string of printable text is returned (lines made of several parts, with names and numbers, are not rebuilt).
pub fn feedback_text(data: &[u8]) -> Option<String> {
    for i in 7..data.len().saturating_sub(3) {
        if data[i] != b's' {
            continue;
        }
        let n = data[i + 1] as usize;
        let (start, end) = (i + 2, i + 1 + n);
        if n < 4 || end >= data.len() || data[end] != 0 {
            continue;
        }
        let text = &data[start..end];
        if text.iter().all(|b| (0x20..0x7f).contains(b)) && text[0].is_ascii_alphabetic() {
            return Some(String::from_utf8_lossy(text).into_owned());
        }
    }
    None
}

/// `CharacterAction` (`5e477770`) action `0x69` (`InfoRequest`): asks for a character's or creature's info packet (the original sends it
/// when it targets something: the answer carries the target's health). The target is `(0xc350, id)`; the parameters are zero.
pub fn info_request(character: u32, target: u32) -> Frame {
    let mut data = vec![0u8; 5];
    data[4] = 0x69;
    data.extend_from_slice(&[0; 4]);
    for word in [CHARACTER, target, 0, 0] {
        data.extend_from_slice(&word.to_be_bytes());
    }
    data.extend_from_slice(&[0; 2]);
    Message { kind: 0x5e477770, identity: (CHARACTER, character), data }.frame(character)
}

/// `CharacterAction` (`5e477770`) action `0x106`: the duel (Gamecode `N3Msg_Duel_Challenge` 0x1001d335 and its four
/// neighbours, all through FUN_10072a88): a challenge names the challenged character as the target with the first
/// parameter 0; accepting (1), refusing (2), stopping (3) and proposing a draw (4) have no target. The second
/// parameter is 0 but for the refusal the client sends by itself with the `AutoRejectDuel` option on (FUN_1005bd68: 1).
/// Built from the decompile and tried live between two of this client (2026-11-10); no capture has one.
pub fn duel(character: u32, target: Option<u32>, what: u32, flag: u32) -> Frame {
    let mut data = vec![0u8; 5];
    data[1..5].copy_from_slice(&DUEL.to_be_bytes());
    data.extend_from_slice(&[0; 4]);
    for word in [target.map_or(0, |_| CHARACTER), target.unwrap_or(0), what, flag] {
        data.extend_from_slice(&word.to_be_bytes());
    }
    data.extend_from_slice(&[0; 2]);
    Message { kind: 0x5e477770, identity: (CHARACTER, character), data }.frame(character)
}

/// The duel's `CharacterAction` number.
pub const DUEL: u32 = 0x106;

/// `N3Msg_RequestClaims` (Gamecode 0x1001db10) and `N3Msg_RequestClaimsDBCheck` (0x1001dbd8): `CharacterAction` 0x107
/// and 0x108, the character itself as the target and no parameters (both through FUN_10072a88). The first asks the server to hand
/// over what the account has claimed (GUI.dll sends it when the daily rewards' window goes, `~BrowserWindow_c`
/// 0x1010fcc1); the second to look for what is waiting (the menu's "Pending Rewards",
/// `BrowserModule_c::SlotCheckRewardsActivated` 0x1010a9e1). The original client's captures have five of them, each
/// with the character's own identity as the target (`0000000107 00000000 0000c350 7b1a0021 ...`); until 2026-11-18
/// the target was left zero here ("no capture has one": they had not been looked for).
pub const REQUEST_CLAIMS: u32 = 0x107;
pub const REQUEST_CLAIMS_CHECK: u32 = 0x108;

pub fn claims(character: u32, check: bool) -> Frame {
    let mut data = vec![0u8; 27];
    data[1..5].copy_from_slice(&(if check { REQUEST_CLAIMS_CHECK } else { REQUEST_CLAIMS }).to_be_bytes());
    data[9..13].copy_from_slice(&CHARACTER.to_be_bytes());
    data[13..17].copy_from_slice(&character.to_be_bytes());
    Message { kind: 0x5e477770, identity: (CHARACTER, character), data }.frame(character)
}

/// The pet duel's `CharacterAction`s (Gamecode `N3Msg_PetDuel_Challenge` 0x1001d083, `Accept` 0x1001d124, `Refuse`
/// 0x1001d1d7, `Stop` 0x1001d286, all through FUN_10072a88 as the duel's): a challenge is action `0xef` with the
/// challenged character as the target; accepting and refusing are both `0xf0`, with the first parameter 1 and 0;
/// stopping is `0xf1`. `what`: 0 challenge, 1 accept, 2 refuse, 3 stop. Built from the decompile: no capture has one.
pub fn pet_duel(character: u32, target: Option<u32>, what: u32) -> Frame {
    let (action, first) = match what {
        0 => (PET_DUEL_CHALLENGE, 0),
        1 => (PET_DUEL_ANSWER, 1),
        2 => (PET_DUEL_ANSWER, 0),
        _ => (PET_DUEL_STOP, 0),
    };
    let target = target.filter(|_| what == 0);
    let mut data = vec![0u8; 5];
    data[1..5].copy_from_slice(&action.to_be_bytes());
    data.extend_from_slice(&[0; 4]);
    for word in [target.map_or(0, |_| CHARACTER), target.unwrap_or(0), first, 0] {
        data.extend_from_slice(&word.to_be_bytes());
    }
    data.extend_from_slice(&[0; 2]);
    Message { kind: 0x5e477770, identity: (CHARACTER, character), data }.frame(character)
}

/// The pet duel's `CharacterAction` numbers: the three the client sends, and the two more the server tells with (the
/// result of a pet duel, and one's own challenge on its way).
pub const PET_DUEL_CHALLENGE: u32 = 0xef;
pub const PET_DUEL_ANSWER: u32 = 0xf0;
pub const PET_DUEL_STOP: u32 = 0xf1;
pub const PET_DUEL_RESULT: u32 = 0xf3;
pub const PET_DUEL_CHALLENGED: u32 = 0xf8;

/// The `CharacterAction`s Gamecode's text commands make (`N3Msg_TextCommand` 0x10017743 → FUN_1003fe10, each built
/// with FUN_10072a88 as the others here: the action, then the number of the chat window the command was typed in
/// where most actions have nothing, nobody as the target, and nobody or a number as the second identity):
/// `/played` is [`TEXT_PLAYED`], `/born` [`TEXT_BORN`], `/team loot` [`TEXT_TEAM_LOOT`], `/team loot <order>` from the
/// team's leader [`TEXT_TEAM_LOOT_SET`] with the order's number, `/bank info` [`TEXT_BANK_INFO`], `/version`
/// [`TEXT_VERSION`]. Built from the disassembly: no capture has one.
pub fn text_command(character: u32, action: u8, window: u32, value: u32) -> Frame {
    let mut data = vec![0u8; 5];
    data[4] = action;
    for word in [window, 0, 0, 0, value] {
        data.extend_from_slice(&word.to_be_bytes());
    }
    data.extend_from_slice(&[0; 2]);
    Message { kind: 0x5e477770, identity: (CHARACTER, character), data }.frame(character)
}

/// `/items` and `/items list` (Gamecode FUN_1004b6c9): `CharacterAction` 0xf4, with nothing else in it.
pub const TEXT_ITEMS_LIST: u8 = 0xf4;
pub const TEXT_PLAYED: u8 = 0x85;
pub const TEXT_BORN: u8 = 0x86;
/// `/version` (FUN_1003fe10 at 0x1003fec0: the command named "version", then the action with an empty text).
pub const TEXT_VERSION: u8 = 0x9d;
pub const TEXT_TEAM_LOOT: u8 = 0x91;
pub const TEXT_TEAM_LOOT_SET: u8 = 0x7f;
pub const TEXT_BANK_INFO: u8 = 0x5c;
/// `/rp` (GUI.dll FUN_100b27c2 turns bit 0x200 of the character's stat 673 over and hands the new value to
/// `N3Msg_EventFeedback` with the event 0x46; Gamecode 0x1001cc3d sends it, when it differs from the stat, as this
/// action with the value as the second identity's number). Sent with [`text_command`] and no window.
pub const ROLE_PLAY: u8 = 0xa6;
/// The stat `/rp` turns a bit of, and the bit.
pub const ROLE_PLAY_STAT: u32 = 673;
pub const ROLE_PLAY_BIT: u32 = 0x200;

/// `RaidCmdIIR_c` (`n3InfoItemRemote_t::MapToKey` of the name) and the server's `RaidIIR_c`.
pub const RAID_COMMAND: u32 = 0x4e525e58;
pub const RAID_ANSWER: u32 = 0x3b3b2878;

/// One of the raid's commands (Gamecode FUN_100a3a86 makes `RaidCmdIIR_c` for the own character, FUN_100a3a3f packs
/// it: the command's number as a word, an identity, and for number 5 two more). The numbers: 1 make the team a
/// raid, 2 list, 4 move a member (the identity is the character's number and the team's, 0 to 6), 5 a corpse's loot
/// access (the corpse, the place in it with a flag, the character), 6 ask for the raid locks; 3 is never sent.
/// `/raid` sends them (the text interpreter FUN_1003fe10) and so do the raid window's buttons and the corpse's
/// looter menu (`N3Msg_CreateRaid` 0x1001856a, `N3Msg_RequestRaidLocks`, `N3Msg_MoveRaidMember`,
/// `N3Msg_SetLootAccess`). Built from the code alone: no capture has one, and none was sent to a server yet.
pub fn raid_command(character: u32, command: u32, ids: [(u32, u32); 3]) -> Frame {
    let mut data = vec![0u8];
    data.extend_from_slice(&command.to_be_bytes());
    for id in &ids[..if command == 5 { 3 } else { 1 }] {
        data.extend_from_slice(&id.0.to_be_bytes());
        data.extend_from_slice(&id.1.to_be_bytes());
    }
    Message { kind: RAID_COMMAND, identity: (CHARACTER, character), data }.frame(character)
}

/// What the server's `RaidIIR_c` says (its reader FUN_100a3b2e: a short for the type, and for type 1 the lock list,
/// FUN_1005731b: a word that has to be 1, the count, and for each lock two identities and a time, FUN_10057277).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RaidAnswer {
    /// Type 0: the team is a raid now.
    Created,
    /// Type 1: the character's raid locks: the playfield's identity, a second identity and the server's time the
    /// lock runs out at.
    Locks(Vec<((u32, u32), (u32, u32), u32)>),
}

/// A [`RAID_ANSWER`]'s data read; nothing for a type the client does not act on (the original ignores them too).
/// From the code alone: no capture has one.
pub fn raid_answer(data: &[u8]) -> Option<RaidAnswer> {
    let word = |at: usize| data.get(at..at + 4).map(|b| u32::from_be_bytes(b.try_into().unwrap()));
    match u16::from_be_bytes(data.get(1..3)?.try_into().ok()?) {
        0 => Some(RaidAnswer::Created),
        1 => {
            if word(3)? != 1 {
                return Some(RaidAnswer::Locks(Vec::new()));
            }
            let count = word(7)? as usize;
            Some(RaidAnswer::Locks(
                (0..count.min(data.len() / 20))
                    .map_while(|k| {
                        let at = 11 + 20 * k;
                        Some(((word(at)?, word(at + 4)?), (word(at + 8)?, word(at + 12)?), word(at + 16)?))
                    })
                    .collect(),
            ))
        }
        _ => None,
    }
}

/// `OrgClientIIR_c` (`7f4b3108`, `n3InfoItemRemote_t::MapToKey("OrgClientIIR_c")`: the name's bytes laid over one
/// another four by four): one of the organization's commands (Gamecode FUN_101266b4 makes it, FUN_1012653f packs
/// it: the command's number as a byte, an identity, the chat window's number, then a text for the commands in
/// [`ORG_WITH_TEXT`] and a byte for number 10). Built from the disassembly: no capture has one.
pub fn org_command(character: u32, command: u8, target: (u32, u32), window: u32, text: &str, flag: bool) -> Frame {
    let mut data = vec![0u8, command];
    for word in [target.0, target.1, window] {
        data.extend_from_slice(&word.to_be_bytes());
    }
    if ORG_WITH_TEXT.contains(&command) {
        data.extend_from_slice(&(text.len() as u16).to_be_bytes());
        data.extend_from_slice(text.as_bytes());
    } else if command == 10 {
        data.push(flag as u8);
    }
    Message { kind: 0x7f4b3108, identity: (CHARACTER, character), data }.frame(character)
}

/// What the server answers `/org info` with: `OrgServerIIR_c` (`64582a07`) of type 2 (Gamecode FUN_10126d95 reads it:
/// after the type and two identities, the second the organization's, seven texts and a list of the areas the
/// organization controls; FUN_10126f5a makes the info page of them).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OrgInfo {
    pub organization: (u32, u32),
    pub name: String,
    pub description: String,
    pub objective: String,
    pub history: String,
    pub governing_form: String,
    pub leader: String,
    /// The asking character's rank in it.
    pub rank: String,
    pub areas: Vec<OrgArea>,
}

/// An area an organization controls (FUN_1012905a: the playfield, an identity, the area's name, its level and its
/// type, which the page shows in Roman numerals).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OrgArea {
    pub playfield: u32,
    pub name: String,
    pub level: u32,
    pub kind: u32,
}

/// The pieces of an `OrgServer` message's body after its type and identities.
struct OrgReader<'a> {
    data: &'a [u8],
    at: usize,
}

impl OrgReader<'_> {
    fn u32(&mut self) -> Option<u32> {
        let v = u32::from_be_bytes(self.data.get(self.at..self.at + 4)?.try_into().ok()?);
        self.at += 4;
        Some(v)
    }
    fn u16(&mut self) -> Option<u16> {
        let v = u16::from_be_bytes(self.data.get(self.at..self.at + 2)?.try_into().ok()?);
        self.at += 2;
        Some(v)
    }
    /// A text: its length in two bytes, then its bytes (FUN_10038af8).
    fn text(&mut self) -> Option<String> {
        let length = self.u16()? as usize;
        let text = String::from_utf8_lossy(self.data.get(self.at..self.at + length)?).into_owned();
        self.at += length;
        Some(text)
    }
    /// A list's length: the word is (length + 1) x 1009.
    fn count(&mut self) -> Option<usize> {
        let word = self.u32()?;
        (word % 0x3f1 == 0 && word / 0x3f1 >= 1 && word / 0x3f1 - 1 < 0x7531).then(|| (word / 0x3f1 - 1) as usize)
    }
}

/// The type of an `OrgServer` message's data, and the organization it is about.
fn org_server(data: &[u8], kind: u8) -> Option<(OrgReader<'_>, (u32, u32))> {
    if data.get(1) != Some(&kind) {
        return None;
    }
    let mut r = OrgReader { data, at: 10 };
    let organization = (r.u32()?, r.u32()?);
    Some((r, organization))
}

/// An `OrgServer` message of type 2 read ([`OrgInfo`]).
pub fn org_info(data: &[u8]) -> Option<OrgInfo> {
    let (mut r, organization) = org_server(data, 2)?;
    let (name, description, objective, history, governing_form, leader, rank) = (r.text()?, r.text()?, r.text()?, r.text()?, r.text()?, r.text()?, r.text()?);
    let mut areas = Vec::new();
    for _ in 0..r.count().unwrap_or(0) {
        let playfield = r.u32()?;
        r.at += 8;
        let name = r.text()?;
        let (level, kind) = (r.u32()?, r.u32()?);
        areas.push(OrgArea { playfield, name, level, kind });
    }
    Some(OrgInfo { organization, name, description, objective, history, governing_form, leader, rank, areas })
}

/// What the server answers `/org contract` with: `OrgServer` type 1, the organization's contract as a container of
/// items (Gamecode FUN_10126d95: a `NewInventory_t` of the organization's identity read by FUN_1002a5db, each item a
/// place and then what a character's items are in the world's first message, [`crate::inventory::Entry`]). The
/// organization and its items.
pub fn org_contract(data: &[u8]) -> Option<((u32, u32), Vec<crate::inventory::Entry>)> {
    let (mut r, organization) = org_server(data, 1)?;
    let mut entries = Vec::new();
    for _ in 0..r.count()? {
        let slot = r.u32()?;
        let (flags, count) = (r.u16()?, r.u16()?);
        let container = (r.u32()?, r.u32()?);
        let (low_id, high_id, quality, extra) = (r.u32()?, r.u32()?, r.u32()?, r.u32()?);
        entries.push(crate::inventory::Entry { slot, flags, count, container, low_id, high_id, quality, extra });
    }
    Some((organization, entries))
}

/// A question an `OrgServer` message has the interface ask (Gamecode FUN_10126d95 reads them, FUN_10126f5a hands them
/// on: types 5, 7 and 8 as the interface's messages 0xf9, 0xfa and 0xfb, type 9 as `GlobalSignals_c` +0x24c). After
/// the type and the two identities, type 5 has a text and a number, types 7 and 8 a number, type 9 nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OrgAsk {
    /// Type 5: an invitation into the organization of that name, with its tax.
    Invitation { organization: (u32, u32), name: String, tax: u32 },
    /// Type 7: leaving, with tax still owed.
    LeavePayTax { organization: (u32, u32), tax: u32 },
    /// Type 8: the organization's tax has changed.
    TaxChanged { tax: u32 },
    /// Type 9: a promotion to confirm; the member is the message's first identity.
    Promotion { member: (u32, u32) },
}

/// An `OrgServer` message of type 5, 7, 8 or 9 read ([`OrgAsk`]). Built from the disassembly: no capture has one.
pub fn org_ask(data: &[u8]) -> Option<OrgAsk> {
    let kind = *data.get(1)?;
    let mut first = OrgReader { data, at: 2 };
    let member = (first.u32()?, first.u32()?);
    let (mut r, organization) = org_server(data, kind)?;
    match kind {
        5 => Some(OrgAsk::Invitation { organization, name: r.text()?, tax: r.u32()? }),
        7 => Some(OrgAsk::LeavePayTax { organization, tax: r.u32()? }),
        8 => Some(OrgAsk::TaxChanged { tax: r.u32()? }),
        9 => Some(OrgAsk::Promotion { member }),
        _ => None,
    }
}

/// The organization commands whose message carries a text (FUN_1012653f's and FUN_101265fe's cases).
pub const ORG_WITH_TEXT: [u8; 13] = [1, 7, 9, 0xd, 0x11, 0x13, 0x14, 0x17, 0x18, 0x19, 0x1a, 0x1b, 0x1c];

/// `CharacterAction` (`5e477770`) action `0x9a`: resets a skill, giving its IP back (`N3Msg_ResetSkill`, Gamecode
/// 0x1001ce37: no target, the first parameter nothing and the second the skill's stat; stat 0 is the full reset of
/// every ability and skill). Built from the decompile: no capture has one.
pub fn reset_skill(character: u32, stat: u32) -> Frame {
    let mut data = vec![0u8; 5];
    data[4] = 0x9a;
    data.extend_from_slice(&[0; 4]);
    for word in [0, 0, 0, stat] {
        data.extend_from_slice(&word.to_be_bytes());
    }
    data.extend_from_slice(&[0; 2]);
    Message { kind: 0x5e477770, identity: (CHARACTER, character), data }.frame(character)
}

/// What an `InfoPacket` (`4d38242e`) says of a character or creature: the health and its maximum, and for a character
/// the profession and the level (a monster's level byte is 1 whatever its level). Read by [`InfoBody`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Info {
    pub monster: bool,
    pub profession: u8,
    pub level: u8,
    pub health: u32,
    pub max_health: u32,
}

pub fn info_packet(data: &[u8]) -> Option<Info> {
    let body = InfoBody::read(data)?;
    Some(Info { monster: body.flags & 0x10 != 0, profession: body.bytes[0], level: body.bytes[1], health: body.words[0] as u32, max_health: body.words[1] as u32 })
}

/// An organization's tower field as the info packet lists it (`GridDestination_t`, read by Gamecode FUN_1012905a: a
/// word, an identity, the name, two words). The info view shows the names (`MastersOf`); what the numbers are was not
/// read (the captured ones: 610, a 0xc354 identity, "Avid Crater", 132, 4).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GridDestination {
    pub number: i32,
    pub identity: (u32, u32),
    pub name: String,
    pub values: [i32; 2],
}

/// An `InfoPacket`'s body as Gamecode reads it (FUN_10045f6c), after the message's lead byte. Every one of the 251
/// packets of the captures (flags 0x40, 0x41, 0x43, 0x50, 0x70) reads so to its last byte. In its order:
/// * the flags; with 0x40 a byte (`+1`, else 0);
/// * three bytes (`+0x32` the profession, `+0x33` the level, `+0x34` the title's level); when the `+1` byte is 0 a
///   byte that is dropped; a byte (`+0x35`); a short (`+0x30`, the side's experience bonus);
/// * four words (`+0x20`: the health, its maximum, a word, and for a member the organization's number);
/// * four texts (`+0x48`, `+0x64`, `+0x80`, `+4`; each a `u16` length and the bytes);
/// * with flag 1 a text (`+0x9c`, the rank in the organization), with flag 2 as well the organization's tower fields
///   (FUN_1012916a: a count as `(n + 1) * 0x3f1`), then a word (`+0x38`);
/// * with flag 4 the towers as items (FUN_10046894: a count the same way, each `GameData`'s `ACGItem_t`: the low and
///   the high template, the quality, masked to 0x1ff when above it, and a word that is dropped; a high template of 0
///   is the low one);
/// * with flag 8 a word and a byte; with flag 0x20 twelve words (`+0xe0`);
/// * three words (`+0x3c`); without flag 0x10 eight more (`+0x110`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InfoBody {
    pub flags: u8,
    pub bytes: [u8; 3],
    pub side_xp: u16,
    pub words: [i32; 4],
    pub texts: [String; 4],
    pub rank: Option<String>,
    pub fields: Vec<GridDestination>,
    pub towers: Vec<(u32, u32, u32)>,
    pub three: [i32; 3],
    pub eight: Option<[i32; 8]>,
    /// Whether the body was there to its end (a cut packet keeps what was read).
    pub whole: bool,
}

impl InfoBody {
    pub fn read(data: &[u8]) -> Option<InfoBody> {
        let mut at = 1usize;
        let mut body = InfoBody::default();
        // (the head, as far as the health and its maximum, has to be there; the rest is kept as far as it goes)
        body.head(data, &mut at)?;
        body.whole = body.rest(data, &mut at).is_some();
        Some(body)
    }

    fn head(&mut self, data: &[u8], at: &mut usize) -> Option<()> {
        self.flags = byte(data, at)?;
        let one = if self.flags & 0x40 != 0 { byte(data, at)? } else { 0 };
        self.bytes = [byte(data, at)?, byte(data, at)?, byte(data, at)?];
        if one == 0 {
            byte(data, at)?;
        }
        byte(data, at)?;
        self.side_xp = u16::from_be_bytes(data.get(*at..*at + 2)?.try_into().ok()?);
        *at += 2;
        for w in &mut self.words[..2] {
            *w = int(data, at)?;
        }
        Some(())
    }

    fn rest(&mut self, data: &[u8], at: &mut usize) -> Option<()> {
        for w in &mut self.words[2..] {
            *w = int(data, at)?;
        }
        for t in &mut self.texts {
            *t = short_text(data, at)?;
        }
        let counted = |data: &[u8], at: &mut usize| -> Option<usize> {
            let n = int(data, at)? as u32;
            (n.is_multiple_of(0x3f1) && n / 0x3f1 >= 1 && n / 0x3f1 - 1 < 0x7531).then(|| (n / 0x3f1 - 1) as usize)
        };
        if self.flags & 1 != 0 {
            self.rank = Some(short_text(data, at)?);
            if self.flags & 2 != 0 {
                for _ in 0..counted(data, at)? {
                    let number = int(data, at)?;
                    let identity = (int(data, at)? as u32, int(data, at)? as u32);
                    let name = short_text(data, at)?;
                    self.fields.push(GridDestination { number, identity, name, values: [int(data, at)?, int(data, at)?] });
                }
            }
            int(data, at)?;
        }
        if self.flags & 4 != 0 {
            for _ in 0..counted(data, at)? {
                let (low, high, quality) = (int(data, at)? as u32, int(data, at)? as u32, int(data, at)? as u32);
                int(data, at)?;
                self.towers.push((low, if high == 0 { low } else { high }, if quality > 0x1ff { quality & 0x1ff } else { quality }));
            }
        }
        if self.flags & 8 != 0 {
            int(data, at)?;
            byte(data, at)?;
        }
        if self.flags & 0x20 != 0 {
            for _ in 0..12 {
                int(data, at)?;
            }
        }
        for w in &mut self.three {
            *w = int(data, at)?;
        }
        if self.flags & 0x10 == 0 {
            let mut eight = [0i32; 8];
            for w in &mut eight {
                *w = int(data, at)?;
            }
            self.eight = Some(eight);
        }
        Some(())
    }
}

fn byte(data: &[u8], at: &mut usize) -> Option<u8> {
    let v = *data.get(*at)?;
    *at += 1;
    Some(v)
}

fn int(data: &[u8], at: &mut usize) -> Option<i32> {
    let v = i32::from_be_bytes(data.get(*at..*at + 4)?.try_into().ok()?);
    *at += 4;
    Some(v)
}

fn short_text(data: &[u8], at: &mut usize) -> Option<String> {
    let n = u16::from_be_bytes(data.get(*at..*at + 2)?.try_into().ok()?) as usize;
    let s = String::from_utf8_lossy(data.get(*at + 2..*at + 2 + n)?).trim_end_matches('\0').to_string();
    *at += 2 + n;
    Some(s)
}

/// What a character's info packet says beyond [`Info`] (a packet without flag 0x10; [`InfoBody`] has the layout): the
/// title's level, the side's experience bonus, the first name, the last name and the legacy title (the first three
/// texts; every captured packet has them empty), for a member of an organization the rank and, when the packet has
/// them, the organization's tower fields; the character's towers as items; and the records: the three words (invaders
/// killed, killed by invaders, the alien level) and the eight after them (duels won and lost, a word, solo and team
/// kills among them).
///
/// Until 2026-12-13 the texts of a character of no organization were read four bytes early (the fourth word was taken
/// for a member's alone), and the lists were not read: a packet with them (flags 0x43, 0x47) gave no records.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CharacterInfo {
    pub profession: u8,
    pub level: u8,
    pub title_level: u8,
    /// The side's experience bonus, in hundredths of a percent (`N3Msg_GetInfoPacketSideXpBonus`: the info's `+0x30`).
    pub side_xp: u16,
    pub first: String,
    pub last: String,
    pub legacy: String,
    pub rank: Option<String>,
    pub invaders_killed: u32,
    pub killed_by_invaders: u32,
    pub ai_level: u32,
    pub duel_wins: u32,
    pub duel_losses: u32,
    pub solo_kills: u32,
    pub team_kills: u32,
    /// The names of the organization's tower fields (`N3Msg_GetGridDestinationList`: the info view's `MastersOf`).
    pub masters_of: Vec<String>,
    /// The character's towers as items: low and high template and quality (`N3Msg_GetInfoPacketACGItemData`).
    pub towers: Vec<(u32, u32, u32)>,
}

pub fn character_info(data: &[u8]) -> Option<CharacterInfo> {
    let body = InfoBody::read(data)?;
    if body.flags & 0x40 == 0 || body.flags & 0x10 != 0 {
        return None;
    }
    let [first, last, legacy, _] = body.texts.clone();
    let mut info = CharacterInfo { profession: body.bytes[0], level: body.bytes[1], title_level: body.bytes[2], side_xp: body.side_xp, first, last, legacy, rank: body.rank.clone(), ..Default::default() };
    info.masters_of = body.fields.iter().map(|f| f.name.clone()).collect();
    info.towers = body.towers.clone();
    if let Some(eight) = body.eight {
        info.invaders_killed = body.three[0] as u32;
        info.killed_by_invaders = body.three[1] as u32;
        info.ai_level = body.three[2] as u32;
        info.duel_wins = eight[0] as u32;
        info.duel_losses = eight[1] as u32;
        info.solo_kills = eight[3] as u32;
        info.team_kills = eight[4] as u32;
    }
    Some(info)
}

/// `CharacterAction` (`5e477770`) action `0x105`: asks for what a character wears (Gamecode's
/// `n3EngineClientAnarchy_t::N3Msg_Inspect` 0x1001ddd4: the action on the character's identity, nothing else). GUI.dll
/// sends it for `/inspect <the character's number>` (FUN_100b280d), which is what the info page's "Inspect Equipment"
/// link runs; the answer is `Inspect` (`5a585f65`, [`inspect_items`]).
pub fn inspect_request(character: u32, target: u32) -> Frame {
    let mut data = vec![0u8; 5];
    data[1..5].copy_from_slice(&0x105u32.to_be_bytes());
    data.extend_from_slice(&[0; 4]);
    for word in [CHARACTER, target, 0, 0] {
        data.extend_from_slice(&word.to_be_bytes());
    }
    data.extend_from_slice(&[0; 2]);
    Message { kind: 0x5e477770, identity: (CHARACTER, character), data }.frame(character)
}

/// One worn item of an `Inspect` answer.
#[derive(Debug, PartialEq, Eq)]
pub struct Inspected {
    pub slot: u32,
    pub low_id: u32,
    pub high_id: u32,
    pub ql: u32,
}

/// `Inspect` (`5a585f65`): the identity inspected, a count, then 32-byte records (slot, flags, an identity, low id, high id, quality, 0).
pub fn inspect_items(data: &[u8]) -> Vec<Inspected> {
    let word = |at: usize| u32::from_be_bytes(data[at..at + 4].try_into().unwrap());
    let mut items = Vec::new();
    let mut at = 13;
    while at + 32 <= data.len() {
        items.push(Inspected { slot: word(at), low_id: word(at + 16), high_id: word(at + 20), ql: word(at + 24) });
        at += 32;
    }
    items
}

/// `CharacterAction` (`5e477770`) action `0x41` (`RemoveFriendlyNano`): ends a running nano program. The same layout as a cast with no
/// target: the nano identity `(0xcf1b, id)` in the two parameters (the captured cancels are `0x42aba`, `0x42af6`...).
pub fn cancel_nano(character: u32, nano: u32) -> Frame {
    let mut data = vec![0u8; 5];
    data[4] = 0x41;
    data.extend_from_slice(&[0; 4]);
    for word in [0, 0, 0xcf1b, nano] {
        data.extend_from_slice(&word.to_be_bytes());
    }
    data.extend_from_slice(&[0; 2]);
    Message { kind: 0x5e477770, identity: (CHARACTER, character), data }.frame(character)
}

/// `CharacterAction` (`5e477770`) action `0x70` (`DeleteItem`): destroys the item in an inventory place. The target is `(0x68, place)`
/// and both parameters are the item's id (low and high: the same for a plain item), as in the captured delete.
pub fn delete_item(character: u32, place: u32, low: u32, high: u32) -> Frame {
    delete_item_at(character, (0x68, place), low, high)
}

/// The same for an item by its own identity (Gamecode `N3Msg_DeleteItem` 0x1001c864 sends the identity the item
/// has in its view, unchanged): `(0x6b, handle << 16 | place)` in a bag, chest or corpse, `(0x69, place)` in the
/// bank, `(0x6e, place)` in the overflow. A capture has one inside a backpack, with the server's answer: the same
/// action and target, its parameters zero.
pub fn delete_item_at(character: u32, item: (u32, u32), low: u32, high: u32) -> Frame {
    let mut data = vec![0u8; 5];
    data[4] = 0x70;
    data.extend_from_slice(&[0; 4]);
    for word in [item.0, item.1, low, high] {
        data.extend_from_slice(&word.to_be_bytes());
    }
    data.extend_from_slice(&[0; 2]);
    Message { kind: 0x5e477770, identity: (CHARACTER, character), data }.frame(character)
}

/// `CharacterAction` (`5e477770`) action `0xb3` (`UsePerk`): uses a perk. The target is the character itself (the perk acts on the
/// current target the server knows from `set_target`); the first parameter is the perk's id and the second its four-letter hash as
/// ASCII (big-endian), as in the captured uses (`0x2991` with `QISH`, `0x2994` with `DBSH`).
pub fn use_perk(character: u32, perk: u32, hash: [u8; 4]) -> Frame {
    let mut data = vec![0u8; 5];
    data[4] = 0xb3;
    data.extend_from_slice(&[0; 4]);
    for word in [CHARACTER, character, perk, u32::from_be_bytes(hash)] {
        data.extend_from_slice(&word.to_be_bytes());
    }
    data.extend_from_slice(&[0; 2]);
    Message { kind: 0x5e477770, identity: (CHARACTER, character), data }.frame(character)
}

/// `PetCommand` (`6b333303`, `PetCommandIIR_c`): a command to the character's pets: a zero byte, 1, the command, 0, the pets (an
/// empty list: all of them; the server takes the target it knows) and two zeros, as the 2026-10-31 capture's `/pet attack`.
pub fn pet_command(character: u32, command: u32) -> Frame {
    pet_command_text(character, 1, command, &[], "")
}

/// `PetCommandIIR_c` whole, as its writer packs it (Gamecode FUN_10076600; the reader FUN_100766ec agrees): a word
/// that is 1 for a typed `/pet` command and 0 for one the interface makes, the command, a value (0), the pets
/// counted `(n + 1) * 0x3f1` (none: all of them), whether the pets are towers (0), and a text behind its length,
/// which is the name of command 15, rename. The capture's eleven `/pet attack` confirm the part without pets or
/// text; a command with a text was never captured.
pub fn pet_command_text(character: u32, first: u32, command: u32, pets: &[(u32, u32)], text: &str) -> Frame {
    pet_command_full(character, first, command, 0, pets, false, text)
}

/// [`pet_command_text`] with its value (`cycle`'s 1 or 0, `social`'s number) and the tower word: 1 when the pet is a
/// service tower (`N3Msg_SendPetCommand` asks `N3Msg_IsPetTower`, Gamecode 0x10016d1e: `PetType` 15).
pub fn pet_command_full(character: u32, first: u32, command: u32, value: u32, pets: &[(u32, u32)], tower: bool, text: &str) -> Frame {
    let mut data = vec![0u8];
    for word in [first, command, value, (pets.len() as u32 + 1) * 0x3f1] {
        data.extend_from_slice(&word.to_be_bytes());
    }
    for pet in pets {
        data.extend_from_slice(&pet.0.to_be_bytes());
        data.extend_from_slice(&pet.1.to_be_bytes());
    }
    data.extend_from_slice(&u32::from(tower).to_be_bytes());
    data.extend_from_slice(&(text.len() as u32).to_be_bytes());
    data.extend_from_slice(text.as_bytes());
    Message { kind: 0x6b333303, identity: (CHARACTER, character), data }.frame(character)
}

/// `SetNameIIR_t` (`734e5a7b`, the name's `MapToKey`): the message's character has a new name. Its reader
/// (Gamecode FUN_10077090): a word for the kind of name, a byte, the name behind a word's length (1 to 31), an
/// identity and a word; the apply (FUN_10077207) hands kind and name to the character's name setter, FUN_1005bb92.
/// The kind and the name. In no capture: from the code alone.
pub fn set_name(m: &Message) -> Option<(u32, String)> {
    if m.kind != 0x734e5a7b {
        return None;
    }
    let word = |at: usize| m.data.get(at..at + 4).map(|b| u32::from_be_bytes(b.try_into().unwrap()));
    let length = word(6).filter(|n| (1..0x20).contains(n))? as usize;
    Some((word(1)?, String::from_utf8_lossy(m.data.get(10..10 + length)?).into_owned()))
}

/// `PetCommand` to one pet, as the pet window's buttons send it: `N3Msg_SendPetCommand` (Gamecode 0x1001b2ea) puts the pet in the
/// list and `PetCommandIIR_c`'s writer (FUN_100766ec reads it back) gives the first word (the caller's 0 here, where `/pet`
/// passes 1), the command, 0, the pets counted `(n + 1) * 0x3f1`, whether the pet is a tower (0) and an empty text.
/// Not captured: the 2026-10-31 capture's commands were all `/pet` ones.
#[cfg(test)]
mod pet_command_tests {
    /// NPC-005: the capture's typed `/pet attack` (2026-10-31, 25 bytes after the header) is what the writer makes; a
    /// social to one pet carries its value and the pet, a tower's command its tower word.
    #[test]
    fn a_pet_command_is_packed_as_the_writer_packs_it() {
        let data = |f: super::Frame| super::Message::parse(&f).unwrap().data;
        let attack = data(super::pet_command_full(7, 1, 7, 0, &[], false, ""));
        assert_eq!(attack, [0, 0, 0, 0, 1, 0, 0, 0, 7, 0, 0, 0, 0, 0, 0, 3, 0xf1, 0, 0, 0, 0, 0, 0, 0, 0]);
        let social = data(super::pet_command_full(7, 1, 9, 62, &[(0xc350, 5)], true, ""));
        assert_eq!(&social[9..13], &62u32.to_be_bytes());
        assert_eq!(&social[13..17], &(2 * 0x3f1u32).to_be_bytes());
        assert_eq!(&social[25..29], &1u32.to_be_bytes());
    }
}

pub fn pet_command_to(character: u32, command: u32, pet: (u32, u32)) -> Frame {
    pet_command_text(character, 0, command, &[pet], "")
}

/// `AddPet` (`194e4f76`) and `RemovePet` (`58742a0f`), to the character: the pet's identity after a header byte (the 2026-10-31
/// capture: `01 0000c350 7b1e6d64`). `Some((true, pet))` for an added pet, `Some((false, pet))` for a removed one.
pub fn pet_change(m: &Message) -> Option<(bool, (u32, u32))> {
    let added = match m.kind {
        0x194e4f76 => true,
        0x58742a0f => false,
        _ => return None,
    };
    let word = |at: usize| m.data.get(at..at + 4).map(|b| u32::from_be_bytes(b.try_into().unwrap()));
    Some((added, (word(1)?, word(5)?)))
}

/// `N3Teleport` (`43197d22`): the server moves a dynel. N3.dll's `n3TeleportIIR_t::ReadSubClass` (0x10029e7f) reads, after
/// the header byte: the destination (3 floats, +0x18), the rotation (a quaternion x y z w, +0x24), a `PlayfieldProxy_t`
/// (FUN_10038402, +0x34: the version byte `'a'`, the playfield identity, the server id, the group id and an identity: `9c50`
/// with the playfield's id, or all zero), two more identities (+0x4c, +0x54) and a byte string (an int length, then the bytes,
/// kept when under 0x3e9: `3f000000 0` before a zoning, the arrival point in a move within the server, the destination again
/// in a generated mission). `WriteSubClass` (0x10029f1b) writes the same.
#[derive(Clone, Debug, PartialEq)]
pub struct Teleport {
    pub position: [f32; 3],
    pub rotation: [f32; 4],
    /// The playfield identity: `c79c` plain, `c79e` instanced, `c79f` generated, `c7a0` the same playfield (all zero ids).
    pub playfield: (u32, u32),
    pub server: u32,
    pub group: u32,
    /// The proxy's last identity (+0x44): its instance zero means a move inside the playfield (`Activate` tests +0x48).
    pub proxy: (u32, u32),
    /// The identities at +0x4c and +0x54 (not understood: the second is `186a1` before most zonings, `186a7` in a mission).
    pub unknown: [(u32, u32); 2],
    pub tail: Vec<u8>,
}

impl Teleport {
    /// `n3TeleportIIR_t::Activate` (0x10029f87): with the proxy's instance zero the dynel is put at the destination with the
    /// rotation at once (`UpdateLastAllowedPosition`, `SetRelPosRot`); otherwise, for the client's own character only, the
    /// playfield is stopped for the zoning that follows (`n3EngineClient_t::StartTeleport`).
    pub fn within_playfield(&self) -> bool {
        self.proxy.1 == 0
    }
}

/// Reads an `N3Teleport` (`None` for another kind, or for a proxy whose version is not `'a'`, which the original throws on).
pub fn teleport(m: &Message) -> Option<Teleport> {
    if m.kind != 0x43197d22 {
        return None;
    }
    let word = |at: usize| m.data.get(at..at + 4).map(|b| u32::from_be_bytes(b.try_into().unwrap()));
    let f = |at: usize| word(at).map(f32::from_bits);
    let position = [f(1)?, f(5)?, f(9)?];
    let rotation = [f(13)?, f(17)?, f(21)?, f(25)?];
    if *m.data.get(29)? != b'a' {
        return None;
    }
    let length = word(70)? as usize;
    let tail = if length < 0x3e9 { m.data.get(74..74 + length)?.to_vec() } else { Vec::new() };
    Some(Teleport { position, rotation, playfield: (word(30)?, word(34)?), server: word(38)?, group: word(42)?, proxy: (word(46)?, word(50)?), unknown: [(word(54)?, word(58)?), (word(62)?, word(66)?)], tail })
}

/// `CharacterAction` `0x51` (`UseItemOnItem`): one item used on another, a tradeskill combine: the two items' identities (the
/// 2026-10-31 capture: backpack places `0x56` and `0x43`, two pattern pieces joined).
pub fn use_item_on_item(character: u32, item: (u32, u32), target: (u32, u32)) -> Frame {
    let mut data = vec![0u8; 5];
    data[4] = 0x51;
    data.extend_from_slice(&[0; 4]);
    for word in [item.0, item.1, target.0, target.1] {
        data.extend_from_slice(&word.to_be_bytes());
    }
    data.extend_from_slice(&[0; 2]);
    Message { kind: 0x5e477770, identity: (CHARACTER, character), data }.frame(character)
}

/// `CharacterAction` `0x35` (`N3Msg_JoinItems`, Gamecode 0x1001bb2a): two stacks made one. Built with FUN_10072a88 as
/// [`use_item_on_item`] is (the target identity, 0, the action, the parameters' identity): the target is the stack that
/// stays, the one the held stack was let go on, and the parameters name the held stack, which goes into it (GUI.dll
/// 0x100ccbc3: the held item's identity pushed first, so the second argument; the server's answer is the same action,
/// which FUN_1004a12e carries out: the parameters' item is added to the target's and removed). The Arete Landing
/// capture has three in the inventory (`(0x68, place)` both; the server answers each with the same bytes); inside a
/// bag both are `(0x6b, handle << 16 | place)`, which no capture has.
pub fn join_items(character: u32, onto: (u32, u32), held: (u32, u32)) -> Frame {
    let mut data = vec![0u8; 5];
    data[4] = 0x35;
    data.extend_from_slice(&[0; 4]);
    for word in [onto.0, onto.1, held.0, held.1] {
        data.extend_from_slice(&word.to_be_bytes());
    }
    data.extend_from_slice(&[0; 2]);
    Message { kind: 0x5e477770, identity: (CHARACTER, character), data }.frame(character)
}

/// `CharacterAction` `0x34` (`N3Msg_SplitItem`, Gamecode 0x1001bd13): `count` taken off a stack as a stack of its own.
/// The target is the stack's identity and the parameters are `(0, count)` (the function's local pair `-0x18` zero,
/// `-0x14` the count, handed to FUN_10072a88 as the parameters). The client has split its own copy before it sends
/// (FUN_1004a2bf: the new stack at the first free place). The Arete Landing capture has one in the inventory (three
/// off `(0x68, 0x41)`; the server answers nothing); a stack of a bag is `(0x6b, handle << 16 | place)`.
pub fn split_item(character: u32, item: (u32, u32), count: u32) -> Frame {
    let mut data = vec![0u8; 5];
    data[4] = 0x34;
    data.extend_from_slice(&[0; 4]);
    for word in [item.0, item.1, 0, count] {
        data.extend_from_slice(&word.to_be_bytes());
    }
    data.extend_from_slice(&[0; 2]);
    Message { kind: 0x5e477770, identity: (CHARACTER, character), data }.frame(character)
}

/// The tradeskill window's `CharacterAction`s (Gamecode builds them with FUN_10072a88 as for [`use_item_on_item`]: the action,
/// 0, a first identity, a second one as the two parameters): `N3Msg_InsertSourceAnalyzerItem` (0x10029a53) is `0xdc`
/// (`TradeskillSourceChanged`) with nobody first and the item second (none: taken out), `N3Msg_InsertTargetAnalyzerItem`
/// (0x10029af4) `0xdd` the same, and `N3Msg_BuildAnalyzerItem(ql)` (0x10029b95) `0xde` with `(0, ql)` first and nobody
/// second; the 2026-10-30 capture's: `dc` with `(0x68, 0x5a)`, `dc` with nothing, `de` with `(0, 1)`.
pub fn tradeskill(character: u32, action: u8, first: (u32, u32), second: (u32, u32)) -> Frame {
    let mut data = vec![0u8; 5];
    data[4] = action;
    data.extend_from_slice(&[0; 4]);
    for word in [first.0, first.1, second.0, second.1] {
        data.extend_from_slice(&word.to_be_bytes());
    }
    data.extend_from_slice(&[0; 2]);
    Message { kind: 0x5e477770, identity: (CHARACTER, character), data }.frame(character)
}

/// The server's tradeskill answers, `CharacterAction` `0xdf` to `0xe4` to the character: `(action, first identity, the two
/// parameters)`. Gamecode's handler (FUN_1005d61f, cases 0x1005f1a1..0x1005f212) passes them on to the window as: `0xdf`
/// (`TradeskillSource`) and `0xe0` (`TradeskillTarget`) the second parameter (how many processes the item is used in),
/// `0xe1` (`TradeskillNotValid`) nothing, `0xe2` (`TradeskillOutOfRange`) the second parameter (the level the source must
/// have), `0xe3` (`TradeskillRequirement`) the parameters (a skill and the value needed), `0xe4` (`TradeskillResult`) the
/// first parameter, the first identity's type, the second parameter and its instance (the result's lowest and highest
/// quality and its low and high templates). The 2026-10-30 capture's: `df` 0x154, `e0` 1, `e1`, `e3` (0xa5, 60) and
/// (0xa0, 25), `e4` with `(1, 0x26ad0)` and `(1, 0x26ad0)`.
pub fn tradeskill_reply(m: &Message) -> Option<(u8, (u32, u32), (u32, u32))> {
    if m.kind != 0x5e477770 || m.data.len() < 25 || !(0xdf..=0xe4).contains(&m.data[4]) || m.data[..4] != [0; 4] {
        return None;
    }
    let word = |at: usize| u32::from_be_bytes(m.data[at..at + 4].try_into().unwrap());
    Some((m.data[4], (word(9), word(13)), (word(17), word(21))))
}

/// `CharacterAction` `0xbb` (`N3Msg_TrainPerk`, Gamecode FUN_10053422) or `0xbc` (`N3Msg_UntrainPerk`, FUN_100534d2): train a perk
/// rank, or untrain one, by its id in the second parameter (the 2026-10-31 capture: rank `0x7d` both ways). The server echoes it.
pub fn train_perk(character: u32, perk: u32, train: bool) -> Frame {
    let mut data = vec![0u8; 27];
    data[4] = if train { 0xbb } else { 0xbc };
    data[21..25].copy_from_slice(&perk.to_be_bytes());
    Message { kind: 0x5e477770, identity: (CHARACTER, character), data }.frame(character)
}

/// `CharSecSpecAttack` (`51492120`): a weapon special attack at a target: a zero byte, the target identity and the skill's stat (the
/// captured ones: 142 Brawl, 144 Dimach, 147 Fast Attack, 148 Burst, 150 Fling Shot).
pub fn special_attack(character: u32, target: (u32, u32), stat: u32) -> Frame {
    let mut data = vec![0u8];
    for word in [target.0, target.1, stat] {
        data.extend_from_slice(&word.to_be_bytes());
    }
    Message { kind: 0x51492120, identity: (CHARACTER, character), data }.frame(character)
}

/// `ClientMoveItemToInventory` (`5469373f`): moves the item in inventory place `from` to place `to` (a wear slot or a place of the
/// backpack: wearing, taking off and rearranging). The captured moves are `(0x68, 0x59)` to `0x14` and `(0x68, 0x53)` to `1`: a
/// zero byte, the source identity (type `0x68` and the place) and the destination place.
pub fn move_item(character: u32, from: u32, to: u32) -> Frame {
    let mut data = vec![0u8];
    for word in [0x68, from, to] {
        data.extend_from_slice(&word.to_be_bytes());
    }
    Message { kind: 0x5469373f, identity: (CHARACTER, character), data }.frame(character)
}

/// `ClientMoveItemToInventory` (`5469373f`) for an item named by its identity (`N3Msg_MoveItemToInventory`: the bank's items, as
/// the server's `Bank` message names them) into place `to` of the inventory (`0x6f`: any free place).
pub fn move_to_inventory(character: u32, item: (u32, u32), to: u32) -> Frame {
    let mut data = vec![0u8];
    for word in [item.0, item.1, to] {
        data.extend_from_slice(&word.to_be_bytes());
    }
    Message { kind: 0x5469373f, identity: (CHARACTER, character), data }.frame(character)
}

/// `ClientMoveItemToInventory` for an item in a container the character used (a corpse, a bag): the source is `(0x6b, handle << 16
/// | place)`, the container's handle from its `InventoryUpdate` and the item's place in it, and the destination `0x6f` (any free
/// place). Checked against the captured loot of a corpse (handle `0x70`, places 1, 0, 3, 2).
pub fn take_from_container(character: u32, handle: u32, place: u32) -> Frame {
    let mut data = vec![0u8];
    for word in [0x6b, handle << 16 | (place & 0xffff), 0x6f] {
        data.extend_from_slice(&word.to_be_bytes());
    }
    Message { kind: 0x5469373f, identity: (CHARACTER, character), data }.frame(character)
}

/// `5e477770` action `0x1c`: the answer to a team invitation from `inviter`, 1 to join, 0 not to (the Arete Landing capture:
/// `00 | 0000001c | 0 | c350 inviter | 0 | 00000001 | 0000`).
pub fn team_reply(character: u32, inviter: u32, join: bool) -> Frame {
    let mut data = vec![0u8; 27];
    data[4] = 0x1c;
    data[9..13].copy_from_slice(&CHARACTER.to_be_bytes());
    data[13..17].copy_from_slice(&inviter.to_be_bytes());
    data[21..25].copy_from_slice(&(join as u32).to_be_bytes());
    Message { kind: 0x5e477770, identity: (CHARACTER, character), data }.frame(character)
}

/// `5e477770` action `0x18`: leave the team (no target).
pub const LEAVE_TEAM: u8 = 0x18;

/// `5e477770` action `0x1a`: ask `target` to join one's team (Gamecode `N3Msg_TeamJoinRequest` 0x1001b9b2: the
/// character asked as the target, the first parameter 0 and the second the caller's flag, which the team window's
/// Recruit button and the team search's invite both pass as 0). The same action comes from the server to the one
/// asked, naming who asks. Built from the decompile, then tried live (2026-11-10).
pub fn team_invite(character: u32, target: u32) -> Frame {
    team_action(character, 0x1a, target)
}

/// `5e477770` action `0x16`: the leader puts `target` out of the team (Gamecode `N3Msg_KickTeamMember` 0x1001b7a0:
/// the member as the target, no parameters; nothing is sent for oneself). Built from the decompile.
pub fn team_kick(character: u32, target: u32) -> Frame {
    team_action(character, 0x16, target)
}

/// `5e477770` action `0x19`: the leader makes `target` the team's leader (Gamecode `N3Msg_TransferTeamLeadership`
/// 0x1001b8ff: the same shape). Built from the decompile.
pub fn team_leader(character: u32, target: u32) -> Frame {
    team_action(character, 0x19, target)
}

/// A team action that names a character and has no parameters.
fn team_action(character: u32, action: u8, target: u32) -> Frame {
    let mut data = vec![0u8; 27];
    data[4] = action;
    data[9..13].copy_from_slice(&CHARACTER.to_be_bytes());
    data[13..17].copy_from_slice(&target.to_be_bytes());
    Message { kind: 0x5e477770, identity: (CHARACTER, character), data }.frame(character)
}

/// `Skill` (`3e205660`): raise skills with IP, each skill with its new trained value (the Arete Landing capture: the six
/// abilities from 15, 6, 10, 3, 3, 3 to 18, 9, 13, 6, 6, 6 as `00 | 00000006 | 00000010 00000012 | ...`). The server answers
/// with the same pairs and the IP left (stat 53).
pub fn raise_skills(character: u32, raises: &[(u32, u32)]) -> Frame {
    let mut data = vec![0u8];
    data.extend_from_slice(&(raises.len() as u32).to_be_bytes());
    for &(stat, value) in raises {
        data.extend_from_slice(&stat.to_be_bytes());
        data.extend_from_slice(&value.to_be_bytes());
    }
    Message { kind: 0x3e205660, identity: (CHARACTER, character), data }.frame(character)
}

/// `52526858`: use something (a door, a terminal, an item; talk to an NPC): action 3 on the
/// target's identity. `sequence` counts the character's uses from 1 (as the original's capture
/// shows); the server echoes the message back with the first byte 0.
pub fn use_object(character: u32, sequence: u32, target: (u32, u32)) -> Frame {
    let mut data = vec![1u8];
    for word in [0, sequence, 3, 1, CHARACTER, character, target.0, target.1] {
        data.extend_from_slice(&word.to_be_bytes());
    }
    Message { kind: 0x52526858, identity: (CHARACTER, character), data }.frame(character)
}

/// `52526858` action 5: use an item on something (`N3Msg_UseItemOnItem`, Gamecode 0x1002695c): a zero flag, the item's identity
/// (`(0x68, place)` in the backpack, `(0x6b, handle << 16 | place)` in an open container) and the target's. The original entering
/// the Garden of Lord Galahad (2026-10-31): the key, `(0x6b, 0x00700006)`, used on the statue `(0xc73d, 0x58f37539)`.
pub fn use_item_on(character: u32, sequence: u32, item: (u32, u32), target: (u32, u32)) -> Frame {
    use_item_action(character, sequence, 5, item, target)
}

/// `52526858` action 0x20: use an item on a character (`N3Msg_UseItemOnCharacter`, Gamecode 0x10026a2b; GUI.dll's
/// FUN_100cbcb5 for an item let go over one): the same words as [`use_item_on`]. The original's capture of 2026-10-30
/// has one: the backpack's `(0x68, 0x48)` on another character.
pub fn use_item_on_character(character: u32, sequence: u32, item: (u32, u32), target: (u32, u32)) -> Frame {
    use_item_action(character, sequence, 0x20, item, target)
}

fn use_item_action(character: u32, sequence: u32, action: u32, item: (u32, u32), target: (u32, u32)) -> Frame {
    let mut data = vec![1u8];
    for word in [0, sequence, action, 0, CHARACTER, character, item.0, item.1, target.0, target.1] {
        data.extend_from_slice(&word.to_be_bytes());
    }
    Message { kind: 0x52526858, identity: (CHARACTER, character), data }.frame(character)
}

/// `DropTemplateIIR_t`'s number: its class name through `MapToKey`.
pub const DROP_TEMPLATE: u32 = 0x3a243f41;

/// `DropTemplateIIR_t`: an item put on the ground (`N3Msg_DropItem`, Gamecode 0x10027e1f, which builds it with
/// FUN_100732c6 and sends it to the character's observers). Its writer, FUN_10073244, puts the item's identity and
/// the place's x, y and z as floats, nothing after. **No capture has one**: the zero byte before the fields is what
/// every other message of the kind has there, and is not known of this one.
pub fn drop_template(character: u32, item: (u32, u32), position: [f32; 3]) -> Frame {
    let mut data = vec![0u8];
    for word in [item.0, item.1] {
        data.extend_from_slice(&word.to_be_bytes());
    }
    for c in position {
        data.extend_from_slice(&c.to_be_bytes());
    }
    Message { kind: DROP_TEMPLATE, identity: (CHARACTER, character), data }.frame(character)
}

/// `ClientGetItemIIR_t`'s number: its class name through `MapToKey`.
pub const CLIENT_GET_ITEM: u32 = 0x37136c6b;

/// `ClientGetItemIIR_t`: the Pick-Up action on the selection (`N3Msg_GetItem`, Gamecode 0x10027d76, which builds it with
/// FUN_100152c1 and sends it to the character's observers). Its writer, FUN_100152a5 (the class's vtable +0x20), puts
/// the target's identity and nothing else. **No capture has one**: the zero byte before it is what every other message
/// of the kind has there, as for [`drop_template`].
pub fn client_get_item(character: u32, target: (u32, u32)) -> Frame {
    let mut data = vec![0u8];
    for word in [target.0, target.1] {
        data.extend_from_slice(&word.to_be_bytes());
    }
    Message { kind: CLIENT_GET_ITEM, identity: (CHARACTER, character), data }.frame(character)
}

/// `Mail` (`333b2867`) asking a mail terminal for the inbox: action 1 and eight zero bytes (as the
/// original sends it, after using the terminal). The answer is a `Mail` with action 0 and a list
/// (empty in the capture: `00 00 00 | 00 00 03 f1`).
pub fn mail_request(character: u32) -> Frame {
    let mut data = vec![0u8, 0, 1];
    data.extend_from_slice(&[0; 8]);
    Message { kind: 0x333b2867, identity: (CHARACTER, character), data }.frame(character)
}

/// `Trade` (`36284f6e`): the header byte, an `i32` 2, an action byte (0 open, 1 accept, 2 decline, 3 confirm,
/// 4 complete, 5 add item, 6 remove item, 7 update credits) and four `i32` parameters. A shop is a trade with the
/// booth: the server opens it (parameters: the booth's identity, then the temporary bag's), the client closes it
/// with a decline (`0, 1`: as captured) and, from the AOSharp definitions, accepts with the booth's identity.
pub fn trade(character: u32, action: u8, params: [u32; 4]) -> Frame {
    let mut data = vec![0u8];
    data.extend_from_slice(&2u32.to_be_bytes());
    data.push(action);
    for p in params {
        data.extend_from_slice(&p.to_be_bytes());
    }
    Message { kind: 0x36284f6e, identity: (CHARACTER, character), data }.frame(character)
}

/// The NPC chat (`Knubot`) messages: the header byte, an `i16` 2 (as aosharp sends them to the live servers), the NPC, then
/// the message's own fields; from the character (Gamecode's `N3Msg_NPCChat*` pass the character and the NPC).
fn knubot(character: u32, kind: u32, npc: (u32, u32), tail: &[u32]) -> Frame {
    let mut data = vec![0u8];
    data.extend_from_slice(&2i16.to_be_bytes());
    for word in [npc.0, npc.1].iter().chain(tail) {
        data.extend_from_slice(&word.to_be_bytes());
    }
    Message { kind, identity: (CHARACTER, character), data }.frame(character)
}

/// `KnubotOpenChatWindow` (`3b132d64`): starts talking to an NPC (two zero words).
pub fn npc_chat_open(character: u32, npc: (u32, u32)) -> Frame {
    knubot(character, 0x3b132d64, npc, &[0, 0])
}

/// `KnubotAnswer` (`2103247d`): the answer chosen, counted from 0 in the last `KnubotAnswerList`
/// (`N3Msg_SendNPCChatAnswer`).
pub fn npc_chat_answer(character: u32, npc: (u32, u32), answer: u32) -> Frame {
    knubot(character, 0x2103247d, npc, &[answer])
}

/// `KnubotCloseChatWindow` (`270a4c62`): the window closed (`N3Msg_NPCChatCloseWindow`: a zero and an empty string).
pub fn npc_chat_close(character: u32, npc: (u32, u32)) -> Frame {
    knubot(character, 0x270a4c62, npc, &[0, 0])
}

/// `KnubotStartTrade` (`7864401d`): Give, asking the NPC for its trade (`N3Msg_NPCChatStartTrade`: no slots, an empty text).
pub fn npc_trade_start(character: u32, npc: (u32, u32)) -> Frame {
    knubot(character, 0x7864401d, npc, &[0, 0])
}

/// `KnubotTrade` (`3a1b2c0c`): an inventory item put into the NPC trade (action 0, `N3Msg_NPCChatAddTradeItem`) or taken
/// out (1, `N3Msg_NPCChatRemoveTradeItem`): the action, an empty identity, the item `(0x68, slot)`.
pub fn npc_trade_item(character: u32, npc: (u32, u32), action: u32, slot: u32) -> Frame {
    knubot(character, 0x3a1b2c0c, npc, &[action, 0, 0, 0x68, slot])
}

/// `KnubotFinishTrade` (`55682b24`): the trade's end (`N3Msg_NPCChatEndTrade`): whether it is declined, and the credits given.
pub fn npc_trade_finish(character: u32, npc: (u32, u32), credits: u32, accept: bool) -> Frame {
    knubot(character, 0x55682b24, npc, &[if accept { 0 } else { 1 }, credits])
}

/// `KnubotNPCDescription` (`000a0c5a`): asks for the NPC's description (`N3Msg_NPCChatRequestDescription`).
pub fn npc_chat_describe(character: u32, npc: (u32, u32)) -> Frame {
    knubot(character, 0x000a0c5a, npc, &[])
}

/// Closes a shop (or declines a trade): action 2 with parameters `0, 1`, as the original sends it.
pub fn trade_decline(character: u32) -> Frame {
    trade(character, 2, [0, 1, 0, 0])
}

/// `ClientContainerAddItem` (`1f4d5f7e`): puts the item at `source` into the container `target` (the
/// capture: an inventory item `(0x68, slot)` into a bag `(0xc749, id)`).
pub fn container_add_item(character: u32, target: (u32, u32), source: (u32, u32)) -> Frame {
    let mut data = vec![0u8];
    for word in [target.0, target.1, source.0, source.1] {
        data.extend_from_slice(&word.to_be_bytes());
    }
    Message { kind: 0x1f4d5f7e, identity: (CHARACTER, character), data }.frame(character)
}

/// The action and the number of messages in a `Mail` reply (`333b2867`, server to client): a header byte,
/// an `i16` action and an array counted the way the protocol counts (`(n + 1) * 0x3f1`). The captured
/// reply to an empty inbox is `00 | 00 00 | 00 00 03 f1`: action 0, no messages.
pub fn mail_count(data: &[u8]) -> Option<(i16, usize)> {
    let action = i16::from_be_bytes(data.get(1..3)?.try_into().ok()?);
    let marker = i32::from_be_bytes(data.get(3..7)?.try_into().ok()?);
    usize::try_from(marker / 0x3f1 - 1).ok().map(|n| (action, n))
}

/// `Mail` (`333b2867`) sending a mail: action 6, the recipient, subject and body (each with an `i16`
/// length), the attached item's identity (an inventory slot is `(0x68, slot)`; `(0, 0)` for none), the
/// credits and whether it goes express. The credits are signed: a negative number is cash on delivery, what the
/// receiver is to pay (GUI.dll FUN_1010733d hands `N3Msg_SendMail` the C.O.D. field's number negated). Free accounts
/// are refused ("Sending mail is limited to paying customers"): the server answers with a `FormatFeedback`.
pub fn mail_send(character: u32, recipient: &str, subject: &str, body: &str, item: (u32, u32), credits: i32, express: bool) -> Frame {
    let mut data = vec![0u8, 0, 6];
    for text in [recipient, subject, body] {
        data.extend_from_slice(&(text.len() as u16).to_be_bytes());
        data.extend_from_slice(text.as_bytes());
    }
    data.extend_from_slice(&item.0.to_be_bytes());
    data.extend_from_slice(&item.1.to_be_bytes());
    data.extend_from_slice(&credits.to_be_bytes());
    data.push(express as u8);
    Message { kind: 0x333b2867, identity: (CHARACTER, character), data }.frame(character)
}

/// `QuestAlternative` (`5c436609`): asks a mission terminal for missions. The sliders are the
/// terminal window's seven as the message has them (`ACGQuestIIR_t`, Gamecode FUN_100ca0f1 / FUN_100c9f49): the
/// difficulty, 1 to 11, and six signed bytes from -100 to 100 (good/bad, order/chaos, open/hidden, physical/mystical,
/// head-on/stealth, credits/xp). The server takes no request with a value outside those. `scope` is the terminal's
/// kind of mission (1 to 8), `terminal` its identity (type 0xdac1). The server answers with the same message holding
/// the offered missions.
///
/// The original's, in the capture of 2026-11-08 at ICC's neutral terminal: `00 04`, `06 00 00 00 00 00 00`, four zero
/// bytes, `01`, `0000dac1 c000028f`, `00`. This was written from the AOSharp definitions before that capture, with a
/// first byte of 1, and the server answered none of them (the user at the same terminal, 2026-11-15: the uses echoed,
/// no offers).
pub fn quest_alternative(character: u32, sliders: [u8; 7], scope: u8, terminal: (u32, u32)) -> Frame {
    let mut data = vec![0u8, 4];
    data.extend_from_slice(&sliders);
    data.extend_from_slice(&0u32.to_be_bytes());
    data.push(scope);
    data.extend_from_slice(&terminal.0.to_be_bytes());
    data.extend_from_slice(&terminal.1.to_be_bytes());
    data.push(0);
    Message { kind: 0x5c436609, identity: (CHARACTER, character), data }.frame(character)
}

/// `FanaticIIR_t` (`5c525a7b`, `n3InfoItemRemote_t::MapToKey("FanaticIIR_t")`): a command for the server, as Fanatic.dll's
/// `ClientInterface_c::Command` sends it (its IIR's flag byte 0, then FUN_10001112's writes): the chat window it was typed in
/// (GUI.dll's chat module +0x1ec, its "Window%d" number), the selected target (none: zeros) and the text without its slash
/// (`/stuck` is "stuck"; GUI.dll FUN_100b36da).
pub fn server_command(character: u32, window: u32, target: (u32, u32), text: &str) -> Frame {
    let mut data = vec![0u8];
    for word in [window, target.0, target.1, text.len() as u32] {
        data.extend_from_slice(&word.to_be_bytes());
    }
    data.extend_from_slice(text.as_bytes());
    Message { kind: 0x5c525a7b, identity: (CHARACTER, character), data }.frame(character)
}

/// `Quest` (`212c487a`) action 1, Delete: drops one of the character's missions (laid out as the server's own Delete:
/// the header byte, the action, a zero, the mission, two zeros).
pub fn quest_delete(character: u32, mission: (u32, u32)) -> Frame {
    let mut data = vec![0u8];
    for word in [1, 0, mission.0, mission.1, 0, 0] {
        data.extend_from_slice(&word.to_be_bytes());
    }
    Message { kind: 0x212c487a, identity: (CHARACTER, character), data }.frame(character)
}

/// `GiveQuestToMembersIIR_t` (`n3InfoItemRemote_t::MapToKey` of the name): "Update Team Members" of a team mission
/// (`N3Msg_UpdateNearbyTeamMembers`, Gamecode 0x10017e63: from the own character, FUN_100ace80, with the mission's
/// instance, FUN_100acdf4, the one word FUN_100acef9 writes). Built from the disassembly: no capture has one.
pub fn give_quest_to_members(character: u32, mission: u32) -> Frame {
    let mut data = vec![0u8];
    data.extend_from_slice(&mission.to_be_bytes());
    Message { kind: crate::grid::map_to_key("GiveQuestToMembersIIR_t"), identity: (CHARACTER, character), data }.frame(character)
}

/// `CreateQuest` (`291f361b`): takes one of the offered missions (its identity from the offer).
pub fn create_quest(character: u32, mission: (u32, u32)) -> Frame {
    let mut data = vec![1u8];
    data.extend_from_slice(&mission.0.to_be_bytes());
    data.extend_from_slice(&mission.1.to_be_bytes());
    Message { kind: 0x291f361b, identity: (CHARACTER, character), data }.frame(character)
}

/// Select a target (an `0x69` action naming it): the server answers with its
/// name and level (`4d38242e`).
pub fn select_target(character: u32, target: u32) -> Frame {
    let mut data = vec![0u8; 27];
    data[4] = 0x69;
    data[9..13].copy_from_slice(&CHARACTER.to_be_bytes());
    data[13..17].copy_from_slice(&target.to_be_bytes());
    Message { kind: 0x5e477770, identity: (CHARACTER, character), data }.frame(character)
}

/// `2252445f`: make `target` the current target (0 clears it).
/// Vicinity speech's data (GUI.dll FUN_10089669): the text's length (`u16`), the text, the kind (0 say, 1 whisper, 2 shout)
/// and the voice record (`voices::pack`, or nothing); none for a text over 1024 bytes.
pub fn vicinity_data(text: &str, kind: u8, record: &[u8]) -> Option<Vec<u8>> {
    if text.len() > 0x400 {
        return None;
    }
    let mut data = (text.len() as u16).to_be_bytes().to_vec();
    data.extend_from_slice(text.as_bytes());
    data.push(kind);
    data.extend_from_slice(record);
    Some(data)
}

/// Vicinity speech sent (Interfaces.dll `Client_t::SendVicinityMessage`, `SendShoutMessage`, `SendWhisperMessage`): a
/// `TextMessage_t` (frame kind 5) of object 3 (say), 4 (shout) or 2 (whisper) from the character to 2, its body the current
/// target's identity (`InputConfig_t` +0xc0; none 0), the data's length and the data ([`vicinity_data`]).
pub fn text_message(character: u32, object: u32, target: (u32, u32), data: &[u8]) -> Frame {
    let mut body = object.to_be_bytes().to_vec();
    body.extend_from_slice(&target.0.to_be_bytes());
    body.extend_from_slice(&target.1.to_be_bytes());
    body.extend_from_slice(&(data.len() as u32).to_be_bytes());
    body.extend_from_slice(data);
    Frame { kind: crate::frame::TEXT, source: character, destination: 2, body }
}

/// N3's `n3Command_t::s_nCommandRefCntr`: each command made takes the next number (from 1).
static COMMANDS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);

/// A social action (Gamecode's `SocialActionCmd_t`, `N3Msg_DoSocialAction`): an `n3Command_t` (`IIR::Write`: its key, the
/// character, the command's byte 1; `n3Command_t::WriteSubClass`: a word 0 and the command's number) and the action
/// (`AbstractAnimID`, FUN_1007af4c).
pub fn social_action(character: u32, action: u32) -> Frame {
    let mut data = vec![1u8];
    data.extend_from_slice(&0u32.to_be_bytes());
    data.extend_from_slice(&COMMANDS.fetch_add(1, std::sync::atomic::Ordering::Relaxed).to_be_bytes());
    data.extend_from_slice(&action.to_be_bytes());
    Message { kind: 0x3b290771, identity: (CHARACTER, character), data }.frame(character)
}

/// `SetStat` (`6e5f566e`, Gamecode's `SetStatIIR_t` from `N3Msg_SetStat` 0x10026dc5: the value, then the stat): the client
/// asks for one of its own settings stats, as the control center's AGG/DEF slider does for stat 51 (-100 to 100; the
/// server's copy refuses others). The captured ones carry a leading 1.
pub fn set_stat(character: u32, stat: u32, value: i32) -> Frame {
    let mut data = vec![1u8];
    data.extend_from_slice(&value.to_be_bytes());
    data.extend_from_slice(&stat.to_be_bytes());
    Message { kind: 0x6e5f566e, identity: (CHARACTER, character), data }.frame(character)
}

/// `3115534d`, the research request: the research window's `N3Msg_UpdateGlobalResearch` (Gamecode FUN_1002bf3b sends an
/// info item to the server) asks for the global research lines, which come back as `ResearchUpdate` (`253d0240`). One
/// byte, 0, as the 2026-10-30 and 2026-10-31 captures send it when the window opens.
pub fn research_request(character: u32) -> Frame {
    Message { kind: 0x3115534d, identity: (CHARACTER, character), data: vec![0] }.frame(character)
}

pub fn set_target(character: u32, target: u32) -> Frame {
    let mut data = vec![0u8; 13];
    if target != 0 {
        data[1..5].copy_from_slice(&CHARACTER.to_be_bytes());
        data[5..9].copy_from_slice(&target.to_be_bytes());
        data[12] = 1;
    }
    Message { kind: 0x2252445f, identity: (CHARACTER, character), data }.frame(character)
}

/// `28494070`: attack the target (the server's auto-attack then runs).
pub fn attack(character: u32, target: u32) -> Frame {
    attack_flagged(character, target, 0)
}

/// [`attack`] with `AttackIIR_t`'s last byte (its writer FUN_1007cb09: the target, then that byte): 2 for an attack that
/// takes the fight from another target (`N3Msg_DefaultAttack` 0x10028147). Every attack in the captures has 0.
pub fn attack_flagged(character: u32, target: u32, flag: u8) -> Frame {
    let mut data = vec![0u8; 10];
    data[1..5].copy_from_slice(&CHARACTER.to_be_bytes());
    data[5..9].copy_from_slice(&target.to_be_bytes());
    data[9] = flag;
    Message { kind: 0x28494070, identity: (CHARACTER, character), data }.frame(character)
}

/// `StopFight` (`4a41203e`): the character stops fighting (`N3Msg_StopAttack` → `StopFightIIR_t` FUN_1007a321 with 1, the
/// value the server's own `StopFight`s carry).
pub fn stop_fight(character: u32) -> Frame {
    let mut data = vec![0u8];
    data.extend_from_slice(&1u32.to_be_bytes());
    Message { kind: 0x4a41203e, identity: (CHARACTER, character), data }.frame(character)
}

/// The client's position update: `movement` type, the heading (radians
/// about Y; 0 faces +z), the position, and the milliseconds since the last
/// update.
pub fn position_update(character: u32, movement: u8, heading: f32, position: [f32; 3], elapsed_ms: u32) -> Frame {
    position_update_pitched(character, movement, heading, 0.0, position, elapsed_ms)
}

/// The rotation of a heading about Y then an elevation (nose up positive) about the character's own X: `(x, y, z, w)`.
pub fn pitched_rotation(heading: f32, elevation: f32) -> [f32; 4] {
    let (s, c) = (heading * 0.5).sin_cos();
    let (ps, pc) = (-elevation * 0.5).sin_cos();
    [c * ps, s * pc, -s * ps, c * pc]
}

/// [`position_update`] for a flying character: the rotation the heading about Y then `elevation` (radians, nose up
/// positive) about the character's own X, which turns its +z up for a negative angle (the original climbing at 27 degrees
/// sends `x = -0.232`).
pub fn position_update_pitched(character: u32, movement: u8, heading: f32, elevation: f32, position: [f32; 3], elapsed_ms: u32) -> Frame {
    let [x, y, z, w] = pitched_rotation(heading, elevation);
    let mut d = vec![1, movement];
    for v in [x, y, z, w, position[0], position[1], position[2]] {
        d.extend_from_slice(&f32::to_be_bytes(v));
    }
    d.extend_from_slice(&elapsed_ms.to_be_bytes());
    d.extend_from_slice(&[0; 8]);
    Message { kind: POSITION_UPDATE, identity: (CHARACTER, character), data: d }.frame(character)
}

/// `MarketSend` (`470b2e14`, Gamecode's `MarketSendIIR_c` from `N3Msg_SendMarketItem`): the market deposit window's Send,
/// the character, the credits and up to eight inventory items `(0x68, slot)`, counted the protocol's way (`(n + 1) * 0x3f1`).
pub fn market_send(character: u32, credits: i32, items: &[(u32, u32)]) -> Frame {
    let mut data = vec![0u8];
    data.extend_from_slice(&CHARACTER.to_be_bytes());
    data.extend_from_slice(&character.to_be_bytes());
    data.extend_from_slice(&credits.to_be_bytes());
    let items = &items[..items.len().min(8)];
    data.extend_from_slice(&((items.len() as u32 + 1) * 0x3f1).to_be_bytes());
    for (kind, id) in items {
        data.extend_from_slice(&kind.to_be_bytes());
        data.extend_from_slice(&id.to_be_bytes());
    }
    Message { kind: 0x470b2e14, identity: (CHARACTER, character), data }.frame(character)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_claims_are_as_the_original_sends_them() {
        // (the original client's capture of 2026-10-30, #252 and #778: the character itself is the target)
        let hex = |h: &str| (0..h.len() / 2).map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let (asked, check) = (claims(0x7b1a0021, false), claims(0x7b1a0021, true));
        assert!(asked.body.ends_with(&hex("0000000107000000000000c3507b1a002100000000000000000000")));
        assert!(check.body.ends_with(&hex("0000000108000000000000c3507b1a002100000000000000000000")));
    }

    #[test]
    fn teleports_read_as_the_captures_have_them() {
        let m = |h: &str| Message { kind: 0x43197d22, identity: (CHARACTER, 0x7b1a0021), data: (0..h.len() / 2).map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).unwrap()).collect() };
        // (the 16:55 capture: a move in a generated mission, then a zoning to playfield 0x1bbd)
        let t = teleport(&m("0042f2dd0843146a3d42af80c40000000000000000000000003f800000610000c7a000000000000000000000000000000000000000000000000000000000000186a7000000000000001042f2dd084314752042af80c400000000")).unwrap();
        assert_eq!((t.playfield, t.proxy, t.unknown[1], t.tail.len()), ((0xc7a0, 0), (0, 0), (0x186a7, 0), 16));
        assert!(t.within_playfield());
        assert!((t.position[0] - 121.43).abs() < 0.01 && (t.position[1] - 148.41).abs() < 0.01 && (t.position[2] - 87.75).abs() < 0.01);
        assert_eq!(t.rotation, [0.0, 0.0, 0.0, 1.0]);
        let t = teleport(&m("004560b583424efae1444484de00000000bf0d22f0800000003f559487610000c79c00001bbd000000000000000000009c5000001bbd0000000000000000000186a100011bbd000000083f00000000000000")).unwrap();
        assert_eq!((t.playfield, t.proxy, t.unknown[1], t.tail.clone()), ((0xc79c, 0x1bbd), (0x9c50, 0x1bbd), (0x186a1, 0x11bbd), vec![0x3f, 0, 0, 0, 0, 0, 0, 0]));
        assert!(!t.within_playfield());
        assert!(teleport(&Message { kind: 0x5e477770, ..m("00") }).is_none());
    }

    #[test]
    fn a_pet_command_is_the_captured_shape() {
        let m = Message::parse(&pet_command(0x4bc82, 7)).unwrap();
        assert_eq!(m.kind, 0x6b333303);
        assert_eq!(m.data.iter().map(|b| format!("{b:02x}")).collect::<String>(), "00000000010000000700000000000003f10000000000000000");
    }

    #[test]
    fn pets_added_and_removed() {
        let m = Message { kind: 0x194e4f76, identity: (CHARACTER, 0x4bc82), data: vec![1, 0, 0, 0xc3, 0x50, 0x7b, 0x1e, 0x6d, 0x64] };
        assert_eq!(pet_change(&m), Some((true, (CHARACTER, 0x7b1e6d64))));
        let m = Message { kind: 0x58742a0f, ..m };
        assert_eq!(pet_change(&m), Some((false, (CHARACTER, 0x7b1e6d64))));
        let data = Message::parse(&pet_command_to(0x4bc82, 4, (CHARACTER, 0x7b1e6d64))).unwrap().data;
        assert_eq!(data.iter().map(|b| format!("{b:02x}")).collect::<String>(), "00000000000000000400000000000007e20000c3507b1e6d640000000000000000");
    }

    #[test]
    fn tradeskill_actions_are_the_captured_shape() {
        let hex = |f: Frame| Message::parse(&f).unwrap().data.iter().map(|b| format!("{b:02x}")).collect::<String>();
        assert_eq!(hex(tradeskill(0x7b1a0021, 0xdc, (0, 0), (0x68, 0x5a))), "00000000dc000000000000000000000000000000680000005a0000");
        assert_eq!(hex(tradeskill(0x7b1a0021, 0xde, (0, 1), (0, 0))), "00000000de00000000000000000000000100000000000000000000");
        let reply = |h: &str| Message { kind: 0x5e477770, identity: (CHARACTER, 0x7b1a0021), data: (0..h.len() / 2).map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).unwrap()).collect() };
        assert_eq!(tradeskill_reply(&reply("00000000df00000000000000000000000000000000000001540000")), Some((0xdf, (0, 0), (0, 0x154))));
        assert_eq!(tradeskill_reply(&reply("00000000e3000000000000000000000000000000a50000003c0000")), Some((0xe3, (0, 0), (0xa5, 60))));
        assert_eq!(tradeskill_reply(&reply("00000000e4000000000000000100026ad00000000100026ad00000")), Some((0xe4, (1, 0x26ad0), (1, 0x26ad0))));
        assert_eq!(tradeskill_reply(&reply("00000000dc000000000000000000000000000000680000005a0000")), None);
    }

    #[test]
    fn a_combine_is_the_captured_shape() {
        let data = Message::parse(&use_item_on_item(0x4bc82, (0x68, 0x56), (0x68, 0x43))).unwrap().data;
        assert_eq!(data.iter().map(|b| format!("{b:02x}")).collect::<String>(), "000000005100000000000000680000005600000068000000430000");
    }

    /// The raid's commands as `RaidCmdIIR_c` packs them: the number and one identity, three for the loot access;
    /// and the server's answer read: the raid made, and a lock list of two.
    #[test]
    fn the_raid_commands_are_packed_as_gamecode_packs_them() {
        assert_eq!((crate::grid::map_to_key("RaidCmdIIR_c"), crate::grid::map_to_key("RaidIIR_c")), (RAID_COMMAND, RAID_ANSWER));
        let hex = |f: Frame| {
            let m = Message::parse(&f).unwrap();
            assert_eq!((m.kind, m.identity), (RAID_COMMAND, (CHARACTER, 0x1234)));
            m.data.iter().map(|b| format!("{b:02x}")).collect::<String>()
        };
        assert_eq!(hex(raid_command(0x1234, 2, [(0, 0); 3])), "00000000020000000000000000");
        assert_eq!(hex(raid_command(0x1234, 1, [(0, 0); 3])), "00000000010000000000000000");
        assert_eq!(hex(raid_command(0x1234, 6, [(0, 0), (1, 2), (3, 4)])), "00000000060000000000000000");
        assert_eq!(hex(raid_command(0x1234, 4, [(0x12345678, 2), (0, 0), (0, 0)])), "00000000041234567800000002");
        assert_eq!(hex(raid_command(0x1234, 5, [(0xc76a, 77), (3, 0), (50000, 0x1234)])), "00000000050000c76a0000004d00000003000000000000c35000001234");
        assert_eq!(raid_answer(&[0, 0, 0]), Some(RaidAnswer::Created));
        assert_eq!(raid_answer(&[0, 0, 2]), None);
        assert_eq!(raid_answer(&[0, 0]), None);
        let mut locks = vec![0u8, 0, 1];
        for word in [1u32, 2, 0xc79d, 4365, 0, 12, 5000, 0xc79d, 9, 0, 1, 6000] {
            locks.extend_from_slice(&word.to_be_bytes());
        }
        assert_eq!(raid_answer(&locks), Some(RaidAnswer::Locks(vec![((0xc79d, 4365), (0, 12), 5000), ((0xc79d, 9), (0, 1), 6000)])));
        // (cut short: the locks that are whole; another version: none)
        assert_eq!(raid_answer(&locks[..locks.len() - 3]), Some(RaidAnswer::Locks(vec![((0xc79d, 4365), (0, 12), 5000)])));
        locks[6] = 2;
        assert_eq!(raid_answer(&locks), Some(RaidAnswer::Locks(Vec::new())));
    }

    /// A pet command as `PetCommandIIR_c` packs it: the capture's `/pet attack` (no pets, no text), the pet
    /// window's button for one pet, and a rename with its name; and a name change read.
    #[test]
    fn a_pet_command_carries_its_pets_and_its_text() {
        let hex = |f: Frame| Message::parse(&f).unwrap().data.iter().map(|b| format!("{b:02x}")).collect::<String>();
        assert_eq!(hex(pet_command(7, 7)), "000000000100000007000000000000" .to_string() + "03f10000000000000000");
        assert_eq!(hex(pet_command_to(7, 4, (0xc350, 0x1234))), "000000000000000004000000000000" .to_string() + "07e20000c350000012340000000000000000");
        assert_eq!(hex(pet_command_text(7, 0, 15, &[(0xc350, 0x1234)], "Rex")), "00000000000000000f000000000000" .to_string() + "07e20000c350000012340000000000000003526578");
        assert_eq!(crate::grid::map_to_key("SetNameIIR_t"), 0x734e5a7b);
        // (WIN-119: "Update Team Members", the mission's instance after the header byte)
        let give = Message::parse(&give_quest_to_members(0x12345678, 0x2a)).unwrap();
        assert_eq!((give.kind, give.identity, give.data), (crate::grid::map_to_key("GiveQuestToMembersIIR_t"), (CHARACTER, 0x12345678), vec![0, 0, 0, 0, 0x2a]));
        let mut data = vec![0u8, 0, 0, 0, 3, 1, 0, 0, 0, 3];
        data.extend_from_slice(b"Rex");
        data.extend_from_slice(&[0; 12]);
        assert_eq!(set_name(&Message { kind: 0x734e5a7b, identity: (CHARACTER, 9), data: data.clone() }), Some((3, "Rex".to_string())));
        data[9] = 0;
        assert_eq!(set_name(&Message { kind: 0x734e5a7b, identity: (CHARACTER, 9), data }), None);
    }

    /// The Arete capture's delete of an item inside a backpack (handle 0x82, place 9, item 0x35488), and an
    /// inventory one's.
    #[test]
    fn an_item_is_deleted_by_its_own_identity() {
        let hex = |f: Frame| Message::parse(&f).unwrap().data.iter().map(|b| format!("{b:02x}")).collect::<String>();
        assert_eq!(hex(delete_item_at(0x4bc82, (0x6b, 0x82 << 16 | 9), 0x35488, 0x35488)), "0000000070000000000000006b0082000900035488000354880000");
        assert_eq!(hex(delete_item(0x4bc82, 0x41, 0x284bf, 0x284c0)), "000000007000000000000000680000004100" .to_string() + "0284bf000284c00000");
    }

    #[test]
    fn stacks_join_and_split_as_gamecode_builds_them() {
        // (the held stack at place 0x45 let go on the one at 0x41: the target stays, the parameters' goes into it)
        let data = Message::parse(&join_items(0x4bc82, (0x68, 0x41), (0x68, 0x45))).unwrap().data;
        assert_eq!(data.iter().map(|b| format!("{b:02x}")).collect::<String>(), "000000003500000000000000680000004100000068000000450000");
        // (seven taken off the stack at place 0x41: the parameters are zero and the count)
        let data = Message::parse(&split_item(0x4bc82, (0x68, 0x41), 7)).unwrap().data;
        assert_eq!(data.iter().map(|b| format!("{b:02x}")).collect::<String>(), "000000003400000000000000680000004100000000000000070000");
        // (the Arete Landing capture's own: a join onto place 0x41 of the one at 0x49, and three split off 0x41)
        let data = Message::parse(&join_items(0x4bc82, (0x68, 0x41), (0x68, 0x49))).unwrap().data;
        assert_eq!(data.iter().map(|b| format!("{b:02x}")).collect::<String>(), "000000003500000000000000680000004100000068000000490000");
        let data = Message::parse(&split_item(0x4bc82, (0x68, 0x41), 3)).unwrap().data;
        assert_eq!(data.iter().map(|b| format!("{b:02x}")).collect::<String>(), "000000003400000000000000680000004100000000000000030000");
        // (inside a bag of handle 0x71: the bag's items by the handle and their places)
        let data = Message::parse(&join_items(0x4bc82, (0x6b, 0x71 << 16 | 2), (0x6b, 0x71 << 16 | 5))).unwrap().data;
        assert_eq!(data.iter().map(|b| format!("{b:02x}")).collect::<String>(), "0000000035000000000000006b007100020000006b007100050000");
    }

    #[test]
    fn perk_training_is_the_captured_shape() {
        let hex = |f: Frame| Message::parse(&f).unwrap().data.iter().map(|b| format!("{b:02x}")).collect::<String>();
        assert_eq!(hex(train_perk(0x4bc82, 0x7d, true)), "00000000bb000000000000000000000000000000000000007d0000");
        assert_eq!(hex(train_perk(0x4bc82, 0x7d, false)), "00000000bc000000000000000000000000000000000000007d0000");
    }

    /// The original's capture of 2026-10-30 (its dump's message 9015): the backpack's place 0x48 used on another
    /// character, the use message's action 0x20 (the characters' numbers are not the capture's).
    #[test]
    fn use_item_on_a_character_is_the_captured_shape() {
        let m = Message::parse(&use_item_on_character(0x4bc80, 0x15, (0x68, 0x48), (CHARACTER, 0x4bc99))).unwrap();
        let hex: String = m.data.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, "01000000000000001500000020000000000000c3500004bc8000000068000000480000c3500004bc99");
        assert_eq!(m.kind, 0x52526858);
    }

    /// The drop's message by the decompile: its number is its class name's key, its fields the writer's.
    #[test]
    fn a_drop_names_the_item_and_the_place() {
        let key = "DropTemplateIIR_t".bytes().enumerate().fold(0u32, |key, (i, b)| key ^ ((b as i8 as i32 as u32) << (8 * (i & 3))));
        assert_eq!(key, DROP_TEMPLATE);
        let m = Message::parse(&drop_template(0x4bc80, (0x68, 0x41), [1.0, 2.0, -3.5])).unwrap();
        let hex: String = m.data.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!((m.kind, hex.as_str()), (DROP_TEMPLATE, "0000000068000000413f80000040000000c0600000"));
    }

    /// The pick-up's message by the decompile: its number is its class name's key, its one field the target.
    #[test]
    fn a_pick_up_names_its_target() {
        let key = "ClientGetItemIIR_t".bytes().enumerate().fold(0u32, |key, (i, b)| key ^ ((b as i8 as i32 as u32) << (8 * (i & 3))));
        assert_eq!(key, CLIENT_GET_ITEM);
        let m = Message::parse(&client_get_item(0x4bc80, (0xc79c, 0x41))).unwrap();
        let hex: String = m.data.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!((m.kind, m.identity, hex.as_str()), (CLIENT_GET_ITEM, (CHARACTER, 0x4bc80), "000000c79c00000041"));
    }

    #[test]
    fn use_item_on_is_the_captured_shape() {
        let m = Message::parse(&use_item_on(0x4bc80, 6, (0x6b, 0x0070_0006), (0xc73d, 0x58f3_7539))).unwrap();
        let hex: String = m.data.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, "01000000000000000600000005000000000000c3500004bc800000006b007000060000c73d58f37539");
    }

    #[test]
    fn a_climb_is_sent_as_the_original_sends_it() {
        // (the original client climbing on a Phasefront Banshee, 2026-10-31: heading 0.1815, about 27 degrees up)
        let m = Message::parse(&position_update_pitched(0x4bc80, movement::FULL, 0.1815, 0.4705, [0.0; 3], 0)).unwrap();
        let (_, q, _) = m.movement().unwrap();
        for (got, want) in q.iter().zip([-0.2321f32, 0.0881, 0.0211, 0.9685]) {
            assert!((got - want).abs() < 0.001, "{q:?}");
        }
    }

    #[test]
    fn stop_fight_is_the_servers_shape() {
        let m = Message::parse(&stop_fight(0x4bc80)).unwrap();
        assert_eq!(m.identity, (CHARACTER, 0x4bc80));
        let p = crate::schema::Schema::global().parse_n3(m.kind, &m.data).unwrap();
        assert_eq!(crate::schema::Schema::global().n3_name(m.kind), Some("StopFight"));
        assert_eq!(p.value.get("Unk").and_then(crate::schema::Value::as_int), Some(1));
    }

    #[test]
    fn market_send_reads_back_as_the_schemas() {
        let m = Message::parse(&market_send(0x4bc80, 1500, &[(0x68, 0x40), (0x68, 0x41)])).unwrap();
        let p = crate::schema::Schema::global().parse_n3(m.kind, &m.data).unwrap();
        assert_eq!(p.value.get("Credits").and_then(crate::schema::Value::as_int), Some(1500));
        assert_eq!(p.value.get("Sender").and_then(|s| s.get("Instance")).and_then(crate::schema::Value::as_int), Some(0x4bc80));
        match p.value.get("Items") {
            Some(crate::schema::Value::List(items)) => assert_eq!(items.len(), 2),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn game_text_is_read_from_the_captured_messages() {
        let hex = |s: &str| -> Vec<u8> { (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect() };
        assert_eq!(chat_text(&hex("00003254617261737175652077696c6c2072656d61696e20696d6d6f7274616c20666f72203135206d6f7265206d696e757465732e100000000000")).as_deref(), Some("Tarasque will remain immortal for 15 more minutes."));
        assert_eq!(chat_text(&hex("00001f5461726173717565206973206e6f206c6f6e67657220696d6d6f7274616c2e100000000000")).as_deref(), Some("Tarasque is no longer immortal."));
        assert_eq!(chat_text(&[1, 2, 3]), None);
        assert_eq!(
            feedback_text(&hex("0100000000003b7e26212121223a212121293c732e596f75207375636365737366756c6c7920706572666f726d206120517569636b20426173682061747461636b2e00000000")).as_deref(),
            Some("You successfully perform a Quick Bash attack.")
        );
        assert_eq!(feedback_text(&hex("010000000000267e26212121223a234852624b7318426f78207769746820612050756d706b696e20486561647e00000000")).as_deref(), None);
    }

    #[test]
    fn set_stat_matches_the_capture() {
        // capture-225436: C>S 6e5f566e of (c350, 4bc80): 01 00000064 00000107
        let m = Message::parse(&set_stat(0x4bc80, 0x107, 100)).unwrap();
        assert_eq!((m.kind, m.data.clone()), (0x6e5f566e, vec![1, 0, 0, 0, 0x64, 0, 0, 1, 7]));
    }

    #[test]
    fn the_research_request_matches_the_capture() {
        // (arete-20261031-1505 #1771: C>S 3115534d of (c350, own), 1 byte: 00)
        let m = Message::parse(&research_request(0x4bc82)).unwrap();
        assert_eq!((m.kind, m.identity, m.data.clone()), (0x3115534d, (CHARACTER, 0x4bc82), vec![0]));
    }

    #[test]
    fn the_empty_inbox_reply_has_no_messages() {
        assert_eq!(mail_count(&[0, 0, 0, 0, 0, 3, 0xf1]), Some((0, 0)));
        assert_eq!(mail_count(&[0, 0, 0]), None);
    }

    #[test]
    fn trade_and_container_messages_match_the_capture() {
        let hex = |m: Frame| -> String { Message::parse(&m).unwrap().data.iter().map(|b| format!("{b:02x}")).collect() };
        // The captured close of a shop: unknown 2, decline, parameters 0, 1, 0, 0.
        assert_eq!(hex(trade_decline(0x4c2e2)), "00000000020200000000000000010000000000000000");
        // The captured move of the inventory item in slot 0x5a into the bag (0xc749, 0xbccf0).
        assert_eq!(hex(container_add_item(0x4c2de, (0xc749, 0xbccf0), (0x68, 0x5a))), "000000c749000bccf0000000680000005a");
        // The fifth capture: buying stock item 2 (add, then accept), and selling the item in slot 0x50.
        assert_eq!(hex(trade(0x1323e, 5, [0xc75b, 0xc006021c, 0x6f, 2])), "0000000002050000c75bc006021c0000006f00000002");
        assert_eq!(hex(cast_nano(0x4c2de, Some(0x7af69bd7), 0xaad6)), "0000000013000000000000c3507af69bd70000cf1b0000aad60000");
        assert_eq!(hex(cast_nano(0x4bc80, None, 0x43576)), "00000000130000000000000000000000000000cf1b000435760000");
        assert_eq!(hex(info_request(0x4c2de, 0x4c2de)), "0000000069000000000000c3500004c2de00000000000000000000");
        let hexb = |s: &str| -> Vec<u8> { (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect() };
        // a captured monster (health 92 of 92) and a captured level-200 character (health 54304)
        assert_eq!(info_packet(&hexb("015001000101000 14b0000005c0000005c00000060".replace(' ', "").as_str())), Some(Info { monster: true, profession: 0, level: 1, health: 92, max_health: 92 }));
        assert_eq!(info_packet(&hexb("01430109c8070906a00000d4200000d420000000000000120600054265616c7300")).map(|i| (i.monster, i.profession, i.level, i.health, i.max_health)), Some((false, 9, 200, 54304, 54304)));
        assert_eq!(info_packet(&[1, 0x50]), None);
        assert_eq!(hex(cancel_nano(0x4bc7f, 0x42aba)), "00000000410000000000000000000000000000cf1b00042aba0000");
        assert_eq!(hex(delete_item(0x4bc7f, 0x5b, 0x40d13, 0x40d13)), "000000007000000000000000680000005b00040d1300040d130000");
        let inspect: Vec<u8> = (0..("000000c3500020eb3f0000d4d6000000010081000100000000000000000004ab520004ab5200000064000000000000000200810001000000000000000000049f4b00049f4b00000064").len() / 2).map(|i| u8::from_str_radix(&("000000c3500020eb3f0000d4d6000000010081000100000000000000000004ab520004ab5200000064000000000000000200810001000000000000000000049f4b00049f4b00000064")[2 * i..2 * i + 2], 16).unwrap()).collect();
        assert_eq!(inspect_items(&inspect), vec![Inspected { slot: 1, low_id: 0x4ab52, high_id: 0x4ab52, ql: 100 }]);
        assert_eq!(hex(use_perk(0x4bc7f, 0x2991, *b"QISH")), "00000000b3000000000000c3500004bc7f00002991514953480000");
        assert_eq!(hex(use_perk(0x4bc7f, 0x2a0a, *b"WRTK")), "00000000b3000000000000c3500004bc7f00002a0a5752544b0000");
        assert_eq!(hex(use_perk(0x4bc80, 0x27bc, *b"BICC")), "00000000b3000000000000c3500004bc80000027bc424943430000");
        assert_eq!(hex(special_attack(0x4bc80, (CHARACTER, 0x7b017c2a), 142)), "000000c3507b017c2a0000008e");
        assert_eq!(hex(special_attack(0x4bc80, (CHARACTER, 0x7b017c2a), 150)), "000000c3507b017c2a00000096");
        // (an attackable item is named by its own type)
        assert_eq!(hex(special_attack(0x4bc80, (0xc73d, 0x1234), 150)), "000000c73d0000123400000096");
        assert_eq!(hex(take_from_container(0x4bc80, 0x70, 1)), "000000006b007000010000006f");
        assert_eq!(hex(take_from_container(0x4bc80, 0x70, 0)), "000000006b007000000000006f");
        assert_eq!(hex(take_from_container(0x4bc7f, 0x7a, 1)), "000000006b007a00010000006f");
        assert_eq!(hex(move_item(0x4bc80, 0x53, 1)), "00000000680000005300000001");
        assert_eq!(hex(move_item(0x4c2de, 0x59, 0x14)), "00000000680000005900000014");
        assert_eq!(hex(trade(0x1323e, 1, [0; 4])), "00000000020100000000000000000000000000000000");
        assert_eq!(hex(trade(0x1323e, 5, [0xc350, 0x1323e, 0x68, 0x50])), "0000000002050000c3500001323e0000006800000050");
    }

    #[test]
    fn mail_matches_the_capture() {
        let hex = |m: Frame| -> String { Message::parse(&m).unwrap().data.iter().map(|b| format!("{b:02x}")).collect() };
        assert_eq!(hex(mail_request(0x4c2e2)), "0000010000000000000000");
        // The captured send: to "Muggles", subject "hi", no body, the item in inventory slot 0x44, express.
        assert_eq!(hex(mail_send(0x4c2e2, "Muggles", "hi", "", (0x68, 0x44), 0, true)), "00000600074d7567676c657300026869000000000068000000440000000001");
        // (cash on delivery: the amount negated)
        assert_eq!(hex(mail_send(0x4c2e2, "Muggles", "hi", "", (0x68, 0x44), -500, false)), "00000600074d7567676c65730002686900000000006800000044fffffe0c00");
    }

    /// The end of a player's full update in the original's capture of 2026-10-30: five clothes, none worn, then one
    /// mesh, the hair 40250 on the head in layer 4.
    #[test]
    fn a_helmet_is_drawn_in_the_heads_place() {
        // (from the captures: a helmet with flags 2 beside the character's own head with 4; glasses with 0 beside
        // the head; a weapon in a hand, shoulder pads, a back piece)
        let helmet = [(2, 0, 214482, 0), (4, 0, 223946, 0), (2, 1, 0x8ad6, 0), (0, 3, 0x2d27, 0x4a0b1), (0, 4, 0x2d27, 0x4a0b1)];
        assert_eq!(shown_meshes(&helmet), vec![(HEAD_REPLACED, 214482, 0), (FACE_DONOR, 223946, 0), (1, 0x8ad6, 0), (3, 0x2d27, 0x4a0b1), (4, 0x2d27, 0x4a0b1)]);
        let glasses = [(0, 0, 234533, 0), (4, 0, 40250, 0), (0, 5, 0x2cff, 0)];
        assert_eq!(shown_meshes(&glasses), vec![(0, 234533, 0), (0, 40250, 0), (5, 0x2cff, 0)]);
        // (the head listed first changes nothing; of two helmets the later; a mesh listed twice is there once)
        assert_eq!(shown_meshes(&[(4, 0, 40250, 0), (2, 0, 20063, 0), (2, 0, 205110, 0), (4, 0, 40250, 0)]), vec![(HEAD_REPLACED, 205110, 0), (FACE_DONOR, 40250, 0)]);
        // (a helmet with no head listed beside it has no face to borrow)
        assert_eq!(shown_meshes(&[(2, 0, 205110, 0)]), vec![(HEAD_REPLACED, 205110, 0)]);
        assert_eq!(shown_meshes(&[(0, 5, 7, 0), (0, 5, 7, 0)]), vec![(5, 7, 0)]);
    }

    /// A creature's announced level (`MAO_CAPTURES`): the field before the health, whose place the health's agreement with the
    /// info packets (23203 of 23203) already shows; every captured creature's is a level a creature has (1 to 300): a docker
    /// 3, minibulls 8 to 13, Anansi's guards about 200. (Neither the schema, which does not read these updates
    /// whole, nor the info packets, whose monster kind has no level, can check its value.)
    #[test]
    fn a_creatures_level_is_announced() {
        let Some(dir) = std::env::var_os("MAO_CAPTURES") else { return };
        let mut by_name: std::collections::BTreeMap<String, std::collections::BTreeSet<u16>> = Default::default();
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let Ok(text) = std::fs::read_to_string(entry.path().join("dump.txt")) else { continue };
            for line in text.lines().filter(|l| l.contains(" kind 271b3a6b ") && l.contains("bytes: ")) {
                let h = line.rsplit("bytes: ").next().unwrap().trim();
                let data: Vec<u8> = (0..h.len() / 2).map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).unwrap()).collect();
                let Some(info) = (Message { kind: ENTITY_INFO, identity: (CHARACTER, 1), data }).entity_info() else { continue };
                if let Some(level) = info.level {
                    assert!((1..=300).contains(&level), "{} at level {level}", info.name);
                    by_name.entry(info.name.clone()).or_default().insert(level);
                }
            }
        }
        eprintln!("creature levels: {:?}", by_name.iter().take(40).collect::<Vec<_>>());
        assert!(by_name.len() > 20);
    }

    /// The announced movement status (`MAO_CAPTURES`): the walk state, its direction, the sidestep's state and direction
    /// are each one of the values FUN_1006cb58 sets (0 where nothing was set), and a player announced walking forward
    /// (state 2, direction 1) is, by the next movement message it sends, still going forward or stopping (1, 2 or a report),
    /// never starting forward again or going back from a stand.
    #[test]
    fn the_announced_movement_status_is_the_vehicles() {
        let Some(dir) = std::env::var_os("MAO_CAPTURES") else { return };
        let (mut players, mut moving, mut agreed, mut speeds) = (0, 0, 0, Vec::new());
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let Ok(text) = std::fs::read_to_string(entry.path().join("dump.txt")) else { continue };
            let lines: Vec<&str> = text.lines().filter(|l| l.contains("bytes: ")).collect();
            for (n, line) in lines.iter().enumerate().filter(|(_, l)| l.contains(" kind 271b3a6b ")) {
                let bytes = |l: &str| -> Vec<u8> {
                    let h = l.rsplit("bytes: ").next().unwrap().trim();
                    (0..h.len() / 2).map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).unwrap()).collect()
                };
                let Some(info) = (Message { kind: ENTITY_INFO, identity: (CHARACTER, 1), data: bytes(line) }).entity_info() else { continue };
                let Some(status) = info.move_status.filter(|_| info.is_player()) else { continue };
                players += 1;
                if let Some(speed) = info.run_speed {
                    speeds.push(speed);
                }
                assert!(status[0] <= 2 && status[1] <= 2 && status[2] <= 2 && (status[3] <= 1 || (3..=4).contains(&status[3])), "{} {status:?}", info.name);
                if status[..2] != [2, 1] {
                    continue;
                }
                moving += 1;
                // (the same character's next movement message: the identity is in the line as "(c350,<hex>)")
                let Some(who) = line.split_whitespace().find(|w| w.starts_with("(c350,")) else { continue };
                let next = lines[n + 1..].iter().find(|l| l.contains(" kind 54111123 ") && l.split_whitespace().any(|w| w == who));
                if let Some(next) = next {
                    let kind = bytes(next).get(1).copied().unwrap_or(0);
                    assert!(matches!(kind, 1 | 2 | 0x15 | 5..=15 | 0x16 | 0x18 | 0x19), "{} announced moving, then {kind}", info.name);
                    agreed += 1;
                }
            }
        }
        speeds.sort();
        eprintln!("announced players {players}, {moving} of them walking forward, {agreed} followed by a movement; {} with a RunSpeed, from {:?} to {:?}, the middle {:?}", speeds.len(), speeds.first(), speeds.last(), speeds.get(speeds.len() / 2));
    }

    /// CMB-016: the captured creatures' full updates with the flags' bit 0x100 (`MAO_CAPTURES`) each list natural weapons, every code
    /// of four letters, the two code words alike; the Engineer Automaton of the 16:55 capture has "ENW2" and "ENW1".
    #[test]
    fn natural_weapons_follow_the_meshes() {
        let Some(dir) = std::env::var_os("MAO_CAPTURES") else { return };
        let (mut with, mut read) = (0, 0);
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let Ok(text) = std::fs::read_to_string(entry.path().join("dump.txt")) else { continue };
            for line in text.lines().filter(|l| l.contains(" kind 271b3a6b ") && l.contains("bytes: ")) {
                let h = line.rsplit("bytes: ").next().unwrap().trim();
                let data: Vec<u8> = (0..h.len() / 2).map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).unwrap()).collect();
                let Some(info) = (Message { kind: ENTITY_INFO, identity: (CHARACTER, 1), data }).entity_info() else { continue };
                // (players carry the flag too, with an empty list)
                if info.flags & 0x100 == 0 || info.flags & 1 == 0 {
                    assert!(info.flags & 0x100 != 0 || info.natural_weapons.is_empty());
                    continue;
                }
                with += 1;
                if !info.natural_weapons.is_empty() {
                    read += 1;
                }
                for &(low, high, code) in &info.natural_weapons {
                    assert!(low > 0 && high >= low && code.to_be_bytes().iter().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit()), "{line}");
                }
                if info.name == "Engineer Automaton I" {
                    assert_eq!(info.natural_weapons, [(0x1d74f, 0x1d74f, u32::from_be_bytes(*b"ENW2")), (0x1d74c, 0x1d74c, u32::from_be_bytes(*b"ENW1"))]);
                }
            }
        }
        eprintln!("natural weapons read in {read} of {with} updates with them");
        assert_eq!(read, with);
    }

    #[test]
    fn a_full_updates_meshes_follow_its_clothes() {
        let hex = "000017a6000000000000000000000000000000010000000000000000000000020000000000000000000000030000000000000000000000040000000000000000000007e20000009d3a00000000040000000000";
        let tail: Vec<u8> = (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect();
        // (no clothes: the list is found by its meshes all the same only when a cloth is worn, as `cloth_and_listed_meshes` wants one)
        assert_eq!(cloth_and_meshes(&tail), (Vec::new(), Vec::new()));
        let mut worn = tail.clone();
        worn[8..12].copy_from_slice(&0x1234u32.to_be_bytes());
        let (clothes, meshes) = cloth_and_meshes(&worn);
        assert_eq!(clothes.len(), 1);
        assert_eq!(meshes, vec![(0, 40250, 0)]);
    }

    /// The playfield message into ICC (1186, instance 0x20d9be), live: its runs of instance ids.
    #[test]
    fn instance_runs_match_icc() {
        let hex = "00000000044326800040a051ec43038000610000c79e000004a200000001c021028f00009c500020d9be0000c77d000000010000000100000001000000090000c75b00000001000000000000000f1324f4e20000c748000000010000000f0000000310c1c1780000c75b0000000100000012000000141324f4f10000c74800000001000000260000000110c1c17b0000c75b00000001000000270000000f1324f5050000c73d00000001000000360000000258c197d50000c74800000001000000380000000310c1c17c0000c73d000000010000003b0000000158c197d70000c75b000000010000003c0000000d1324f514ffffffffffffffff";
        let data: Vec<u8> = (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect();
        let m = Message { kind: PLAYFIELD, identity: (0x9c50, 0x20d9be), data };
        let runs = m.instance_runs();
        assert_eq!(runs.len(), 9);
        assert_eq!(runs[0], (0xc75b, 0, 15, 0x1324f4e2));
        assert_eq!(runs[5], (0xc73d, 0x36, 2, 0x58c197d5));
        assert_eq!(runs[7], (0xc73d, 0x3b, 1, 0x58c197d7));
        assert_eq!(m.arrival().map(|a| a.0), Some(0x4a2));
    }

    /// The Arete Landing capture's alien ship (instance 0x20da1b): its playfield message's generator data.
    #[test]
    fn a_generated_building_reads() {
        let hex = "00000000043fe6874041ab7ae1434d0290610000c79f00e0c856000000000000000000009c500020da1b0000c79f00e0c8560000000200030018001800800000017ec8c8c800000008000200000203000000030101000800060500000700070100000700040000000700040602000700090301000401090700ffffffffffffffff";
        let data: Vec<u8> = (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect();
        let m = Message { kind: PLAYFIELD, identity: (0x9c50, 0x20da1b), data };
        let g = m.generated().unwrap();
        assert_eq!((g.width, g.height, g.floor_step, g.template, g.ambient), (24, 24, 128, 382, [0xc8; 3]));
        assert_eq!(g.rooms.len(), 8);
        assert_eq!(g.rooms[0], GeneratedRoom { room: 2, floor: 0, x: 0, y: 2, turn: 3 });
        assert_eq!(g.rooms[7], GeneratedRoom { room: 4, floor: 1, x: 9, y: 7, turn: 0 });
        assert_eq!(m.arrival().map(|a| a.0), Some(382));
    }

    #[test]
    fn a_team_invitation_names_the_one_asked() {
        // (the answer's shape with its own action and no parameter)
        let (ask, answer) = (team_invite(7, 9), team_reply(7, 9, false));
        assert_eq!(ask.body.len(), answer.body.len());
        let differ: Vec<usize> = (0..ask.body.len()).filter(|&k| ask.body[k] != answer.body[k]).collect();
        assert_eq!(differ.len(), 1);
        assert_eq!((ask.body[differ[0]], answer.body[differ[0]]), (0x1a, 0x1c));
        // (putting a member out and handing the leadership on: the same with their own actions)
        assert_eq!((team_kick(7, 9).body[differ[0]], team_leader(7, 9).body[differ[0]]), (0x16, 0x19));
        assert_eq!((team_kick(7, 9).body.len(), team_kick(7, 9).body[differ[0] + 1..] == ask.body[differ[0] + 1..]), (ask.body.len(), true));
    }

    #[test]
    fn team_reply_matches_the_capture() {
        let hex = |f: Frame| -> String { Message::parse(&f).unwrap().data.iter().map(|b| format!("{b:02x}")).collect() };
        assert_eq!(hex(team_reply(0x7b1a0021, 0x7b1a0022, true)), "000000001c000000000000c3507b1a002200000000000000010000");
        assert_eq!(hex(team_reply(0x7b1a0021, 0x7b1a0022, false)), "000000001c000000000000c3507b1a002200000000000000000000");
        assert_eq!(hex(action(0x7b1a0021, LEAVE_TEAM)), "000000001800000000000000000000000000000000000000000000");
    }

    #[test]
    fn skill_raise_matches_the_capture() {
        let frame = raise_skills(0x7b1a0021, &[(16, 18), (17, 9), (18, 13), (19, 6), (20, 6), (21, 6)]);
        let hex: String = Message::parse(&frame).unwrap().data.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, "000000000600000010000000120000001100000009000000120000000d000000130000000600000014000000060000001500000006");
    }

    #[test]
    fn use_matches_the_capture() {
        // The client's first use in the capture: character 0x4c2de, target (0xc76a, 0x0101e30a).
        let frame = use_object(0x4c2de, 1, (0xc76a, 0x0101e30a));
        let hex: String = Message::parse(&frame).unwrap().data.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, "01000000000000000100000003000000010000c3500004c2de0000c76a0101e30a");
    }

    use super::*;

    /// The client's first update in the capture.
    #[test]
    fn combat_messages_match_the_capture() {
        let hex = |s: &str| -> Vec<u8> { (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect() };
        // Captured: select, target and attack a creature (7af69bd8) as character 0x4c2de.
        assert_eq!(select_target(0x4c2de, 0x7af69bd8).body, hex("5e4777700000c350 0004c2de 0000000069000000000000c3507af69bd800000000000000000000".replace(' ', "").as_str()));
        assert_eq!(set_target(0x4c2de, 0x7af69bd8).body, hex("2252445f0000c3500004c2de000000c3507af69bd800000001"));
        assert_eq!(set_target(0x4c2de, 0).body, hex("2252445f0000c3500004c2de00000000000000000000000000"));
        assert_eq!(attack(0x4c2de, 0x7af69bd8).body, hex("284940700000c3500004c2de000000c3507af69bd800"));
    }

    #[test]
    fn vicinity_speech_is_a_text_message() {
        // (say "hi" at nobody, with a voice record: object 3, no target, the data's length, then u16 2, "hi", kind 0, the record)
        let data = vicinity_data("hi", 0, &[1, 4, 2]).unwrap();
        assert_eq!(data, [0, 2, b'h', b'i', 0, 1, 4, 2]);
        let f = text_message(0x4c2de, 3, (0, 0), &data);
        assert_eq!((f.kind, f.source, f.destination), (crate::frame::TEXT, 0x4c2de, 2));
        assert_eq!(f.body, [&[0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 8][..], &data].concat());
        assert!(vicinity_data(&"x".repeat(0x401), 0, &[]).is_none());
    }

    #[test]
    fn update_matches_the_capture() {
        let hex = "541111230000c3500009210c010c000000003f741240000000003e9a782c43f6c8ec410028f643dfae6e00001ded0000000000000000";
        let bytes: Vec<u8> = (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect();
        let m = Message { kind: POSITION_UPDATE, identity: (CHARACTER, 0x9210c), data: bytes[12..].to_vec() };
        let (kind, q, p) = m.movement().unwrap();
        assert_eq!(kind, 12);
        let heading = 2.0 * q[1].atan2(q[3]);
        let ours = position_update(0x9210c, 12, heading, p, 7661);
        assert_eq!(ours.body.len(), bytes.len());
        let mine = Message::parse(&ours).unwrap();
        let (_, q2, p2) = mine.movement().unwrap();
        assert!((q2[1] - q[1]).abs() < 1e-5 && (q2[3] - q[3]).abs() < 1e-5);
        assert_eq!(p2, p);
        assert_eq!(mine.data[30..34], 7661u32.to_be_bytes());
    }
}

/// What an [`ENTITY_INFO`] says about a character or creature, as far as
/// it is decoded. Derived from the reader of `SimpleCharFullUpdateIIR_t`
/// in `Gamecode.dll` (big-endian `BinaryStream`) and checked against a
/// capture.
///
/// After the identity: a byte 0 (header), a version byte (0x39 or 0x3a), a
/// flags `i32`, then, by the flags:
/// * bit 6: the playfield (`i32`);
/// * bit 5: the identity the character is fighting (`FightingTarget`, type and instance);
/// * always the position (three floats);
/// * bit 9: the rotation (four floats, x y z w);
/// * always a packed `i32`: the side (three bits), the build (two bits at 3), breed (3 bits at 5), sex (2
///   bits at 8), two bits, five bits from bit 12;
/// * the name: a length byte (counting the NUL) and the bytes;
/// * `i32` flags 2, an `i32` of two 16-bit values, and (without flag bit 0)
///   an `i32` (not a model id), an `i32`, then seven `i16`s; the rest (stats,
///   textures, clothing and more) is not decoded.
#[derive(Clone, Debug, PartialEq)]
pub struct EntityInfo {
    pub version: u8,
    pub flags: u32,
    pub playfield: Option<u32>,
    /// Whom the character is fighting (flag bit 5): the target's identity.
    pub fighting: Option<(u32, u32)>,
    pub position: [f32; 3],
    pub rotation: Option<[f32; 4]>,
    pub breed: u8,
    pub sex: u8,
    /// The side (the packed word's low three bits, Gamecode FUN_1007916d's +0x8b: 0 neutral, 1 clan, 2 omni, more for
    /// monsters), what the Tab keys tell friend from foe by (`N3Msg_GetCloseTarget`, stat 33).
    pub side: u8,
    /// The body's build, the packed word's two bits at 3 (FUN_1007916d's +0x8a), which the exec FUN_1007835c sets as
    /// the `Fatness` stat (47): 0 thin, 1 medium, 2 fat (the body FUN_100585bf asks for, `appearance::body_names`).
    pub fatness: u8,
    pub name: String,
    pub flags2: u32,
    /// A number after the flags that varies widely per character (365 to
    /// 20838 in the capture; probably health). NOT a model id. Absent for
    /// creatures whose flags have bit 0 set.
    pub unknown_a0: Option<u32>,
    /// The texture overrides (flag bit 4): material name and the texture's
    /// instance (type 0xf6954). Found by scanning for the vector's marker,
    /// not by decoding the fields before it.
    pub textures: Vec<(String, u32)>,
    /// The worn clothes: body part name and the texture's instance (types
    /// 0xf6954, 0xf6960, 0xf6961 share instances). Found like `textures`.
    pub clothes: Vec<(String, u32)>,
    /// The worn meshes that are drawn ([`shown_meshes`]: the head or what takes its place, what is in the hands, shoulder
    /// pads, what is on the back): the attachment position ([`HEAD_REPLACED`] for a mesh that stands for the whole
    /// head), the mesh's instance (type 0xf6951) and a texture to put on it, 0 for its own.
    pub meshes: Vec<(u8, u32, u32)>,
    /// The NPC template (an object of type 0xfde97) of a creature or NPC:
    /// its record names the CAT mesh (entry 12) and the animations.
    pub template: Option<u32>,
    /// The body's scale in percent (the two bytes after the template or, for a player, after its `MonsterData`): 100
    /// is the body's own size. The original sets it as the `Scale` stat (360) of every character, player or not
    /// (`SimpleCharFullUpdateIIR_t`'s exec FUN_1007835c at 0x1007857b), and draws the body at a hundredth of it.
    pub scale: Option<u16>,
    /// A player's `MonsterData` (stat 359, set by the creation callback FUN_1007803b for players too): the template
    /// of the body it is drawn as when not its own (a polymorph, a Yalmaha), else 0. Nothing for a creature, whose
    /// is its [`template`](Self::template).
    pub monster: Option<u32>,
    /// A player's scale before a list set it for a while (the byte the full update has with the flags' bit 23, which
    /// the exec FUN_1007835c hands to FUN_10064ea9 for stat 360: the value the `Scale` goes back to when the temporary
    /// set ends, a Yalmaha's 20 for one). 110, 100 and 90 for the captures' riders.
    pub kept_scale: Option<u8>,
    /// The `Scale` stat's part of the modifier map: the signed byte the full update has with the flags' bit 24, after the
    /// byte of [`kept_scale`](Self::kept_scale) (FUN_1007916d, `+0x121`). The exec FUN_1007835c hands it to FUN_10064e5c
    /// for stat 360 on any character but the client's own (0x10078a31): what the programs running on the character have
    /// added to its scale, which the body is sized by with the stat (FUN_10044eb0 reads the stat in mode 3). 100 for the
    /// camp boss of 2026-12-22, whose program 160067 adds 100. Read where the flags 0x10 and 0x400 are both clear.
    pub scale_modifier: Option<i8>,
    /// The robe flag: the byte after the scale and the short after it (FUN_1007916d's +0x32e), which the exec
    /// FUN_1007835c hands to FUN_10057800 (1 is a robed body, `appearance::body_names`). Where the message goes that far.
    pub robe: Option<u8>,
    /// A creature's health and its maximum (flag bit 0): Gamecode's reader (FUN_1007916d) takes, after the second flags word
    /// and an `i32`, the family, line-of-sight height and one more value (each a byte with flag bits 17, 19 and 25, else an
    /// `i16`), an `i16` and a byte when that is above zero, the level (a byte, an `i16` with bit 12), the maximum (`+0x98`: an
    /// `i16` with bit 11, else an `i32`) and the health (`+0x9c`: with bit 14 a byte of damage taken from the maximum, else as
    /// wide as the maximum). The 2026-10-31 capture's pets agree with their info packets (23203 of 23203, 69609 of 69609).
    pub health: Option<(u32, u32)>,
    /// A creature's family (its first field after the second flags word and the `i32`, `+0xb2`), what the pet window asks as
    /// stat 455 `NPCFamily` (FUN_1007d29c: 0x60 is a healing pet; the capture's attack pets are 0x5f).
    pub family: Option<u16>,
    /// A creature's `PetType` (stat 512): the third of the three fields `family` is the first of (the reader
    /// FUN_1007916d's `+0xb6`, which the exec FUN_1007835c sets as stat 0x200). 10, 11, 12 and 15 are the kinds of
    /// pets the pet window gives a place of their own (`PetTypeToLocation`); the capture's two attack pets are 12
    /// and 10.
    pub pet_type: Option<u16>,
    /// What kind of tower a creature is, 0 for none (the short after the pet's type, FUN_1007916d's `+0x10e`, which
    /// the exec FUN_1007835c sets as stat 0x184, `TowerType`; `N3Msg_IsTower` 0x10016cef is that stat above 0).
    /// Until 2026-12-13 it was read past.
    pub tower_type: Option<u16>,
    /// A tower built just now (the byte after a tower's type, FUN_1007916d's `+0x122`): FUN_1007835c makes the build
    /// effect on it ([`tower_build_effect`]).
    pub tower_built: bool,
    /// The movement mode a creature is announced in: after its template, scale and two more fields the update has a
    /// counted block (28 bytes, which Gamecode's reader FUN_1007916d copies out whole with FUN_10067b62), whose
    /// byte 12 it is. In the captures: 1 for the NPCs that never move (shopkeepers, terminals, turrets), 2 and 3 for
    /// the walking and running ones, and 8, sitting on the ground, for the wounded dockworkers and protesters of
    /// Arete Landing and a few seated NPCs.
    pub move_mode: Option<u8>,
    /// The movement status after the mode in the same block (bytes 13 to 16, Gamecode FUN_10070981's +8 to +0x14): the
    /// walk state (1 standing, 2 moving), its direction (1 forward, 2 back), the sidestep's state (1, 2) and its
    /// direction (3 left, 4 right); the same block for a player as for a creature. What a character already moving as it
    /// comes into sight moves by until its next movement message.
    pub move_status: Option<[u8; 4]>,
    /// A creature's `RunSpeed` as it is announced: after the block comes the head's mesh (4 bytes, when flag 0x80 is
    /// set) and then this, a byte, or two when flag 0x2000 is set. Measured over the captures' 5,600 creature
    /// announcements (the bytes up to the nano list's count are these and, with flag 0x400, the one fought); and a
    /// creature's fastest runs along the server's paths are `RunSpeed / 275 + 5` within 13, the characters' own rule.
    pub run_speed: Option<u16>,
    /// A creature's level as it is announced (FUN_1007916d's level field, the `Level` stat FUN_1007835c sets): what the
    /// tags' and target bars' colour is judged by (`N3Msg_Consider`).
    pub level: Option<u16>,
    /// A creature's natural weapons `(low, high, code)`, with the flags' bit 0x100 ([`natural_weapons`]).
    pub natural_weapons: Vec<(u32, u32, u32)>,
    /// The update's last byte (the reader FUN_1007916d's +0x32f, the schema's `ScfuTowerUnk`), which the exec FUN_1007835c
    /// copies to a new character's byte +0x21d: set, the character's own special attacks are refused (Gamecode's control
    /// state, fear). 0 in all of the captures' 7165 updates.
    pub refuses: bool,
    /// A player's organization, with the flags' bit 26: its number and its name ([`player_organization`]).
    pub organization: Option<(u32, String)>,
}

/// The dead character a corpse's announcement (`4f474e05` of an object 0xc76a) names: its stats 415 and 416 are that
/// character's type and number, read at their place in the corpse's stats ([`corpse_stats`]). All of the captures' 371
/// corpses have them, and each one that follows a death seen names the one that died (245 of 245).
pub fn corpse_of(data: &[u8]) -> Option<u32> {
    corpse_stats(data)?.into_iter().find(|s| s.0 == 416).map(|s| s.1)
}

/// A corpse's stats, read where `CorpseFullUpdateIIR_t`'s reader has them (Gamecode FUN_1009fa4c → FUN_1009f88a →
/// FUN_100a0c87 → FUN_100a1661): after the byte before the stream, the corpse's version word and the dynel's, its identity,
/// the place and turn (seven floats) when the identity's type word is 0, a word, an identity and two bytes, the stat list
/// (FUN_1002e7d9: a count word, `(n + 1) × 0x3f1`, and n pairs of words). None when the message is shorter. (Until
/// 2026-11-20 the dead one was found by searching the bytes for stat 415 = 50000 and stat 416; the two agree on all of the
/// captures' 371 corpses.)
pub fn corpse_stats(data: &[u8]) -> Option<Vec<(u32, u32)>> {
    let word = |at: usize| data.get(at..at + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]));
    let mut at = 9;
    if word(at)? == 0 {
        at += 28;
    }
    at += 8 + 4 + 8 + 2;
    let pairs = (word(at)? as usize / 0x3f1).checked_sub(1)?;
    (0..pairs).map(|i| Some((word(at + 4 + 8 * i)?, word(at + 8 + 8 * i)?))).collect()
}

/// How a corpse looks by its own announcement (`CorpseFullUpdateIIR_t`, Gamecode's reader FUN_1009fa4c): the corpse is
/// an item with a CAT mesh of its own, the dead one's (its stat 0x2a, `CATMesh`), at the body's scale (stat 0x168,
/// a percentage), turned as the message says, with the dead one's clothes and texture overrides (the two lists after
/// the dead one's identity, which the corpse keeps and puts on its mesh: FUN_1009f967, FUN_1007ed2c). The original
/// shows that mesh whenever the dead character itself is not there to be seen (FUN_1007eaf0): a corpse found lying
/// when one arrives.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct CorpseLook {
    /// The CAT mesh's instance (type 0xf6952).
    pub mesh: u32,
    /// The body's scale in percent (100 when the corpse has none).
    pub scale: u32,
    /// The corpse's turn, a quaternion (x, y, z, w).
    pub rotation: [f32; 4],
    /// Body part and texture, as a character's clothes.
    pub clothes: Vec<(String, u32)>,
    /// Material name and texture, as a character's texture overrides.
    pub textures: Vec<(String, u32)>,
}

pub fn corpse_look(data: &[u8]) -> Option<CorpseLook> {
    const KEY: [u8; 12] = [0, 0, 0x01, 0x9f, 0, 0, 0xc3, 0x50, 0, 0, 0x01, 0xa0];
    let key = data.windows(KEY.len()).position(|w| w == KEY)?;
    let word = |at: usize| data.get(at..at + 4).map(|b| u32::from_be_bytes(b.try_into().unwrap()));
    let float = |at: usize| data.get(at..at + 4).map(|b| f32::from_be_bytes(b.try_into().unwrap()));
    // (the stats are pairs of words, the dead one's two among them: those before and after, the nearer first)
    let mut stats = std::collections::BTreeMap::new();
    let mut at = key;
    for _ in 0..24 {
        if at < 8 {
            break;
        }
        at -= 8;
        let (Some(stat), Some(value)) = (word(at), word(at + 4)) else { break };
        if stat == 0 || stat > 0x1000 {
            break;
        }
        stats.entry(stat).or_insert(value);
    }
    let mut at = key + 16;
    for _ in 0..24 {
        let (Some(stat), Some(value)) = (word(at), word(at + 4)) else { break };
        if stat == 0 || stat > 0x1000 {
            break;
        }
        stats.entry(stat).or_insert(value);
        at += 8;
    }
    let mesh = stats.get(&0x2a).copied().filter(|m| *m != 0)?;
    let mut look = CorpseLook { mesh, scale: stats.get(&0x168).copied().filter(|s| *s != 0).unwrap_or(100), rotation: [float(29)?, float(33)?, float(37)?, float(41)?], ..CorpseLook::default() };
    // (after the name and the spell list the dead one's identity comes again, then its clothes, twelve bytes each and
    // eight more for one whose part word has a high half, and, when the word after them is not 0, its textures: a
    // name of 32 bytes and three words)
    let dead = data.get(key + 8..key + 16)?;
    let Some(mut at) = data.get(key + 16..)?.windows(8).position(|w| w[..4] == [0, 0, 0xc3, 0x50] && w[4..] == dead[4..]).map(|p| key + 16 + p + 8) else { return Some(look) };
    let counted = |at: usize| word(at).filter(|m| *m != 0 && m % 0x3f1 == 0 && m / 0x3f1 <= 17).map(|m| (m / 0x3f1 - 1) as usize);
    let Some(count) = counted(at) else { return Some(look) };
    at += 4;
    for slot in 0..count {
        let (Some(packed), Some(texture)) = (word(at), word(at + 4)) else { return Some(look) };
        at += if packed >> 16 > 0 { 20 } else { 12 };
        if let (Some(part), true) = (CLOTH_PARTS.get(slot), texture != 0) {
            look.clothes.push((part.to_string(), texture));
        }
    }
    if word(at).is_some_and(|w| w != 0)
        && let Some(count) = counted(at + 4)
    {
        at += 8;
        for _ in 0..count {
            let Some(entry) = data.get(at..at + 44) else { break };
            let end = entry[..32].iter().position(|&c| c == 0).unwrap_or(32);
            let texture = u32::from_be_bytes(entry[32..36].try_into().unwrap());
            if end > 0 && entry[..end].iter().all(|c| (0x20..0x7f).contains(c)) && texture != 0 {
                look.textures.push((String::from_utf8_lossy(&entry[..end]).into_owned(), texture));
            }
            at += 44;
        }
    }
    Some(look)
}

/// The way a creature is sent along a path or after a target (`FollowTarget`, `260f3671`): the byte after the kind
/// is 0x18 for walking and 0x19 for running (the captures: walked paths are gone along at 1.5 a second, run ones at
/// up to the creature's run speed).
pub const PATH_WALK: u8 = 0x18;
pub const PATH_RUN: u8 = 0x19;

/// A `FollowTarget` (`260f3671`) as the original reads it (Gamecode's `FollowTargetIIR_c`, its reader FUN_10073679): after
/// a lead byte the type and the mode (the movement action the creature goes by: [`PATH_WALK`], [`PATH_RUN`] or the full
/// stop, 0x15). Type 1 has a count and that many places, the first of them where the creature is, and is read as
/// following itself. Type 2 has whom it follows (an identity, zero for nobody), a float the client does not use, where
/// the creature is, and then a count and places as type 1 has. (The protocol's description, taken from elsewhere, ends
/// type 2 after the creature's place with four unknown words: the count and the places were never read, and a pet sent
/// round a corner stood still.) The vehicle keeps 30 places; more are not taken.
#[derive(Clone, Debug, PartialEq)]
pub struct FollowTarget {
    pub mode: u8,
    /// Whom the creature follows: itself for type 1; `(0, 0)` is nobody.
    pub target: (u32, u32),
    /// Where the creature is.
    pub start: [f32; 3],
    /// The places to go by, the first of them where the creature starts from.
    pub waypoints: Vec<[f32; 3]>,
}

/// Reads a [`FollowTarget`] (`None` for another kind, another type, or one cut short).
pub fn follow_target(m: &Message) -> Option<FollowTarget> {
    if m.kind != 0x260f3671 {
        return None;
    }
    let d = &m.data;
    let word = |at: usize| d.get(at..at + 4).map(|b| u32::from_be_bytes(b.try_into().unwrap()));
    let place = |at: usize| Some([f32::from_bits(word(at)?), f32::from_bits(word(at + 4)?), f32::from_bits(word(at + 8)?)]);
    let places = |at: usize| -> Option<Vec<[f32; 3]>> {
        let count = *d.get(at)? as usize;
        (0..count.min(30)).map(|k| place(at + 1 + 12 * k)).collect()
    };
    let mode = *d.get(2)?;
    match *d.get(1)? {
        1 => {
            let waypoints = places(3)?;
            Some(FollowTarget { mode, target: m.identity, start: waypoints.first().copied().unwrap_or([0.0; 3]), waypoints })
        }
        2 => Some(FollowTarget { mode, target: (word(3)?, word(7)?), start: place(15)?, waypoints: places(27)? }),
        _ => None,
    }
}

/// The organization a player's full update names, with the flags' bit 26: its number (a word, in versions after 0x39)
/// and its name (a short's length and the bytes), read in the reader's order (Gamecode FUN_1007916d) from after the
/// word at `+0xa0`, where [`player_monster_and_scale`] reads past them. The exec FUN_1007835c sets the number as the
/// character's stat 5 and the name by FUN_1003f765, as the `OrgInfoPacket`'s handler FUN_10076469 does. Of the 736
/// player updates in the captures of 2026-10-31, 593 have the bit; the server sends an `OrgInfoPacket` after an update
/// for the few that have it not and are in an organization.
fn player_organization(d: &[u8], mut at: usize, version: u8, flags: u32, flags2: u32) -> Option<(u32, String)> {
    (flags & 0x400_0000 != 0).then_some(())?;
    let take = |at: &mut usize, n: usize| -> Option<&[u8]> {
        let b = d.get(*at..*at + n)?;
        *at += n;
        Some(b)
    };
    let string = |at: &mut usize| -> Option<&[u8]> {
        let length = u16::from_be_bytes(take(at, 2)?.try_into().ok()?) as usize;
        (length < 0x8000).then_some(())?;
        take(at, length)
    };
    take(&mut at, 4 + 14)?;
    if flags2 & 0x40_0000 != 0 {
        string(&mut at)?;
        string(&mut at)?;
    }
    let number = if version > 0x39 { u32::from_be_bytes(take(&mut at, 4)?.try_into().ok()?) } else { 0 };
    let name = String::from_utf8_lossy(string(&mut at)?).trim_end_matches('\0').to_string();
    Some((number, name))
}

/// A player's `MonsterData` and body scale, read on from after the word at `+0xa0` as the full update's reader does
/// (Gamecode FUN_1007916d, the branch of a character that is no NPC): a word and seven shorts; two strings when
/// `flags2` has `0x400000`; with the flags' bit 26 a word (versions after 0x39) and a string, the organization's
/// name; the level, a byte or with bit 12 a short; the most health, a short with bit 11, else a word; the health, a
/// byte with bit 14, else as wide as the most; then `MonsterData`, a word, and the scale, a short. A string is a
/// short's length and its bytes. Every one of the captures' 1404 player updates reads so (scales 90, 100 and 110,
/// which look like character creation's three heights, and 20 and 80 with a monster body); the two-string path and
/// version 0x39 are in none of them.
///
/// After the scale, where the message goes on that far: a short and a byte, then a counted block that the
/// character's vehicle reads (`CharVehicle_t`'s FUN_1006f587: the velocity, three floats, and the movement status,
/// FUN_10070981, whose first byte is the **movement mode**: 3 run, 8 sitting, 7 flying; 42 bytes for every player in
/// the captures, 28 for a creature, the same structure). Then the head's mesh (a word, flag 0x80), the run speed (a
/// byte, a short with flag 0x2000), and with flag 0x800000 the byte of [`EntityInfo::kept_scale`] (read only where
/// the flags 0x10 and 0x400, whose fields were not laid out here, are both clear, as on every rider in the captures).
/// The three after the scale: the movement mode, the kept scale and the robe flag (the byte after the scale's short).
#[allow(clippy::type_complexity)]
fn player_monster_and_scale(d: &[u8], mut at: usize, version: u8, flags: u32, flags2: u32) -> Option<(u32, u16, Option<u8>, Option<u8>, Option<u8>, Option<[u8; 4]>, Option<u16>, Option<i8>)> {
    let take = |at: &mut usize, n: usize| -> Option<&[u8]> {
        let b = d.get(*at..*at + n)?;
        *at += n;
        Some(b)
    };
    let string = |at: &mut usize| -> Option<()> {
        let length = u16::from_be_bytes(take(at, 2)?.try_into().ok()?) as usize;
        (length < 0x8000).then_some(())?;
        take(at, length).map(|_| ())
    };
    take(&mut at, 4 + 14)?;
    if flags2 & 0x40_0000 != 0 {
        string(&mut at)?;
        string(&mut at)?;
    }
    if flags & 0x400_0000 != 0 {
        if version > 0x39 {
            take(&mut at, 4)?;
        }
        string(&mut at)?;
    }
    take(&mut at, if flags & 0x1000 != 0 { 2 } else { 1 })?;
    let wide = if flags & 0x800 != 0 { 2 } else { 4 };
    take(&mut at, wide)?;
    take(&mut at, if flags & 0x4000 != 0 { 1 } else { wide })?;
    let monster = u32::from_be_bytes(take(&mut at, 4)?.try_into().ok()?);
    let scale = u16::from_be_bytes(take(&mut at, 2)?.try_into().ok()?);
    let robe = d.get(at + 2).copied();
    let mut status = None;
    let mut run_speed = None;
    let mut modifier = None;
    let mut rest = || -> Option<(u8, Option<u8>)> {
        take(&mut at, 3)?;
        let length = u32::from_be_bytes(take(&mut at, 4)?.try_into().ok()?) as usize;
        let block = take(&mut at, length)?;
        let mode = *block.get(12)?;
        status = block.get(13..17).and_then(|b| b.try_into().ok());
        let kept = (|| {
            (flags & 0x180_0000 != 0 && flags & 0x410 == 0).then_some(())?;
            // (the head's mesh with flag 0x80, then the `RunSpeed` as a creature's is: a byte, two with flag 0x2000; it
            // is kept, as before the modifier was read, only where the kept scale's byte follows it)
            take(&mut at, if flags & 0x80 != 0 { 4 } else { 0 })?;
            let speed = take(&mut at, if flags & 0x2000 != 0 { 2 } else { 1 })?.iter().fold(0u16, |v, &b| v << 8 | b as u16);
            let kept = if flags & 0x80_0000 != 0 {
                run_speed = Some(speed);
                Some(take(&mut at, 1)?[0])
            } else {
                None
            };
            // (and the scale's modifier with bit 24, [`EntityInfo::scale_modifier`])
            if flags & 0x100_0000 != 0 {
                modifier = take(&mut at, 1).map(|b| b[0] as i8);
            }
            kept
        })();
        Some((mode, kept))
    };
    let (mode, kept) = rest().map_or((None, None), |(mode, kept)| (Some(mode), kept));
    Some((monster, scale, mode, kept, robe, status, run_speed, modifier))
}

/// What a creature's entity message says of it after the second flags word and the `i32` after it, read in the order of
/// Gamecode's reader (FUN_1007916d, the branch of a character with the flags' bit 0): three fields, each a byte with its
/// flag bit (17, 19, 25) else a short (`+0xb2` the family, `+0xb4`, `+0xb6` the pet's type); a short (`+0x10e`) and a
/// byte when it is above zero; the level (a short with bit 12, else a byte); the maximum health (`+0x98`: a short with
/// bit 11, else an `i32`) and the health (`+0x9c`: with bit 14 a byte of damage taken from the maximum, else as wide as
/// the maximum); the template, `MonsterData` (`+0xa4`, an `i32`); two shorts, the first the body's scale in percent; a
/// byte (`+0x32e`); a counted block (FUN_10067b62: an `i32` and that many bytes, copied out whole); the head's mesh
/// with flag 0x80 (`+0xac`, an `i32`); the run speed (`+0x10c`: a short with bit 13, else a byte).
#[derive(Clone, Debug, Default, PartialEq)]
struct Creature {
    family: u16,
    /// The level (a byte, a short with the flags' bit 0x1000), which the exec FUN_1007835c sets as the `Level` stat (54).
    level: u16,
    pet_type: u16,
    tower_type: u16,
    tower_built: bool,
    health: (u32, u32),
    template: Option<u32>,
    scale: Option<u16>,
    /// The counted block's byte 12 (see [`EntityInfo::move_mode`]): the block is the vehicle's state as FUN_1006f587 reads it,
    /// a velocity of three floats (FUN_1000404e) and then the status bytes (FUN_10070981), whose first goes to +4, the
    /// movement mode FUN_10070a2f returns.
    move_mode: Option<u8>,
    move_status: Option<[u8; 4]>,
    run_speed: Option<u16>,
    /// The byte after the scale's short (`+0x32e`), the robe flag ([`EntityInfo::robe`]).
    robe: Option<u8>,
    /// The byte with the flags' bit 24 ([`EntityInfo::scale_modifier`]).
    scale_modifier: Option<i8>,
}

fn creature_fields(d: &[u8], mut at: usize, flags: u32) -> Option<Creature> {
    let mut take = |n: usize| -> Option<u32> {
        let b = d.get(at..at + n)?;
        at += n;
        Some(b.iter().fold(0u32, |v, &x| v << 8 | x as u32))
    };
    // (three fields, each a byte with its flag bit, else a short: the family, stat 466, the pet's type)
    let mut three = [0u16; 3];
    for (k, bit) in [17, 19, 25].into_iter().enumerate() {
        three[k] = take(if flags >> bit & 1 != 0 { 1 } else { 2 })? as u16;
    }
    // (the tower's type, and for a tower a byte: whether it was built just now, +0x122)
    let tower = take(2)? as i16;
    let tower_built = tower > 0 && take(1)? != 0;
    let level = take(if flags & 0x1000 != 0 { 2 } else { 1 })? as u16;
    let max = take(if flags & 0x800 != 0 { 2 } else { 4 })?;
    let health = if flags & 0x4000 != 0 { max.saturating_sub(take(1)?) } else { take(if flags & 0x800 != 0 { 2 } else { 4 })? };
    let mut creature = Creature { family: three[0], level, pet_type: three[2], tower_type: tower.max(0) as u16, tower_built, health: (health, max), ..Creature::default() };
    // (the rest, as far as the message goes)
    let mut rest = || -> Option<()> {
        creature.template = Some(take(4)?);
        creature.scale = Some(take(2)? as u16);
        take(2)?;
        creature.robe = Some(take(1)? as u8);
        let length = take(4)? as usize;
        // (the block, `length` bytes read one by one: its byte 12 kept)
        for k in 0..length {
            let byte = take(1)? as u8;
            if k == 12 {
                creature.move_mode = Some(byte);
            }
            if (13..17).contains(&k) {
                creature.move_status.get_or_insert([0; 4])[k - 13] = byte;
            }
        }
        if flags & 0x80 != 0 {
            take(4)?;
        }
        creature.run_speed = Some(take(if flags & 0x2000 != 0 { 2 } else { 1 })? as u16);
        // (the flags 0x400 and 0x10 have fields here that were not laid out; then the kept scale's byte with bit 23 and
        // the scale's modifier with bit 24, FUN_1007916d)
        (flags & 0x410 == 0).then_some(())?;
        if flags & 0x80_0000 != 0 {
            take(1)?;
        }
        if flags & 0x100_0000 != 0 {
            creature.scale_modifier = Some(take(1)? as u8 as i8);
        }
        Some(())
    };
    rest();
    Some(creature)
}

/// Where a monster's entity message keeps what the server changes (see [`set_monster`]): the playfield, the position, the name
/// (its length byte and its text), and the maximum and the health with their widths (`damage` when the health is the amount
/// lost from the maximum, one byte).
#[derive(Clone, Debug, PartialEq)]
struct MonsterPlaces {
    playfield: usize,
    position: usize,
    name_length: usize,
    name: std::ops::Range<usize>,
    max: (usize, usize),
    health: (usize, usize, bool),
}

/// The places of a monster's entity message, read the way [`Message::entity_info`] and `creature_fields` read them. None for a
/// character's message, or one without a playfield flag (the server does not add that flag).
fn monster_places(d: &[u8]) -> Option<MonsterPlaces> {
    let mut at = 1usize;
    let version = *d.get(at)?;
    at += 1;
    if !matches!(version, 0x39 | 0x3a) {
        return None;
    }
    let flags = u32::from_be_bytes(d.get(at..at + 4)?.try_into().ok()?);
    at += 4;
    // (flag bit 0 is a monster's: no model word follows, the creature's fields do)
    if flags & 1 == 0 || flags & 0x40 == 0 {
        return None;
    }
    let playfield = at;
    at += 4;
    if flags & 0x20 != 0 {
        at += 8;
    }
    let position = at;
    at += 12;
    if flags & 0x200 != 0 {
        at += 16;
    }
    at += 4;
    let name_length = at;
    let length = *d.get(at)? as usize;
    at += 1;
    let name = at..at + length;
    at += length + 8;
    // creature_fields, from here: `cur` walks the fields, each read as its width says
    let mut cur = at;
    let read = |cur: &mut usize, n: usize| -> Option<u32> {
        let b = d.get(*cur..*cur + n)?;
        *cur += n;
        Some(b.iter().fold(0u32, |v, &x| v << 8 | x as u32))
    };
    for bit in [17, 19, 25] {
        read(&mut cur, if flags >> bit & 1 != 0 { 1 } else { 2 })?;
    }
    if read(&mut cur, 2)? as i16 > 0 {
        read(&mut cur, 1)?;
    }
    read(&mut cur, if flags & 0x1000 != 0 { 2 } else { 1 })?;
    let max_width = if flags & 0x800 != 0 { 2 } else { 4 };
    let max_at = cur;
    read(&mut cur, max_width)?;
    let (health_at, health_width, damage) = if flags & 0x4000 != 0 { (cur, 1, true) } else { (cur, if flags & 0x800 != 0 { 2 } else { 4 }, false) };
    Some(MonsterPlaces { playfield, position, name_length, name, max: (max_at, max_width), health: (health_at, health_width, damage) })
}

/// A monster's entity message (`271b3a6b`) with the server's own playfield, position, name, maximum and health, the rest kept
/// as captured: the decoder reads these fields, and the appearance (its template) is kept with the rest. Returns None where the
/// message is not a monster's, or the name is longer than a length byte allows.
pub fn set_monster(data: &[u8], name: &str, playfield: u32, position: [f32; 3], health: u32, max: u32) -> Option<Vec<u8>> {
    let p = monster_places(data)?;
    let name = name.as_bytes();
    // (the length byte counts the name's NUL terminator)
    if name.len() > 254 {
        return None;
    }
    let mut out = Vec::with_capacity(data.len() + name.len());
    out.extend_from_slice(&data[..p.playfield]);
    out.extend_from_slice(&playfield.to_be_bytes());
    out.extend_from_slice(&data[p.playfield + 4..p.position]);
    for v in position {
        out.extend_from_slice(&v.to_be_bytes());
    }
    out.extend_from_slice(&data[p.position + 12..p.name_length]);
    out.push(name.len() as u8 + 1);
    out.extend_from_slice(name);
    out.push(0);
    out.extend_from_slice(&data[p.name.end..p.max.0]);
    let (max_at, max_width) = p.max;
    out.extend_from_slice(&max.to_be_bytes()[4 - max_width..]);
    let (health_at, health_width, damage) = p.health;
    out.extend_from_slice(&data[max_at + max_width..health_at]);
    let value = if damage { max.saturating_sub(health).min(255) } else { health };
    out.extend_from_slice(&value.to_be_bytes()[4 - health_width..]);
    out.extend_from_slice(&data[health_at + health_width..]);
    Some(out)
}

/// The effect made on a tower that was built just now, by its type (Gamecode FUN_1007835c: `CreateEffect2` on the
/// dynel): 1 the controller's, 2, 4, and 3, 5 and 6 together their own; none for another type or a tower that stood.
/// Each is a sequence (kind 3004) of the same cone, column, two highlights and two spirals, with its own sound.
pub fn tower_build_effect(tower_type: u16, built: bool) -> Option<i32> {
    match (built, tower_type) {
        (true, 1) => Some(61092),
        (true, 2) => Some(61093),
        (true, 3 | 5 | 6) => Some(61091),
        (true, 4) => Some(61090),
        _ => None,
    }
}

impl EntityInfo {
    /// Whether it is dressed from the breed and sex tables: the characters
    /// (flag bit 0 clear) of a breed 1 to 4. Sex is the game's `Sex` stat:
    /// 1 neuter, 2 male, 3 female.
    pub fn is_player(&self) -> bool {
        self.unknown_a0.is_some() && (1..=4).contains(&self.breed)
    }

    /// Whether the breed and sex tables dress it (players and the human
    /// characters among the NPCs alike).
    pub fn is_humanoid(&self) -> bool {
        matches!((self.breed, self.sex), (1..=3, 2 | 3) | (4, 1))
    }
}

/// The texture list in the rest of an entity message: an `i32` of
/// `(count + 1) * 0x3f1`, then per texture a 32-byte NUL-padded name and
/// three `i32`s (the instance, a second number, a flag). Searched for byte by
/// byte: a marker for 1 to 12 entries followed by a plausible name.
fn texture_overrides(rest: &[u8]) -> Vec<(String, u32)> {
    for start in 0..rest.len().saturating_sub(48) {
        let marker = u32::from_be_bytes(rest[start..start + 4].try_into().unwrap());
        if marker % 0x3f1 != 0 || !(2..=13).contains(&(marker / 0x3f1)) {
            continue;
        }
        let count = (marker / 0x3f1 - 1) as usize;
        let mut at = start + 4;
        let mut out = Vec::new();
        for _ in 0..count {
            let Some(entry) = rest.get(at..at + 44) else { break };
            let name = &entry[..32];
            let end = name.iter().position(|&c| c == 0).unwrap_or(32);
            let plausible = end > 0 && name[..end].iter().all(|c| c.is_ascii_alphanumeric() || *c == b'_') && name[end..].iter().all(|&c| c == 0);
            if !plausible {
                out.clear();
                break;
            }
            out.push((String::from_utf8_lossy(&name[..end]).into_owned(), u32::from_be_bytes(entry[32..36].try_into().unwrap())));
            at += 44;
        }
        if out.len() == count && count > 0 {
            return out;
        }
    }
    Vec::new()
}

/// The body parts a cloth record's slot indexes (`ClothData_t::GetName`).
const CLOTH_PARTS: [&str; 6] = ["hands", "body", "feet", "arms", "legs", "head"];

/// The position given to a mesh that takes the head's place (a helmet: position 0 with the flag's bit 1): the body's
/// own head is not drawn with it. See [`shown_meshes`].
pub const HEAD_REPLACED: u8 = 0x80;

/// The position given to the head a helmet stands in for: it is not drawn, but its `head` part's texture is what the
/// helmet's `face` part is drawn with (DisplaySystem FUN_100739a2: a mesh come to the head's place that has a part
/// named `head` gives its first material's texture as the character's face texture, FUN_1007388b, and every mesh at
/// the head's place with a part named `face` gets that texture put on it, FUN_1006d3e2). A mining helmet's own
/// `face` part has a material with no texture and a plain blue colour: without this the wearer's face was a blue
/// patch.
pub const FACE_DONOR: u8 = 0x81;

/// Which of a character's listed meshes are drawn, from (flags, position, mesh, texture) in the list's order. What
/// the lists call a layer is a set of flags, and DisplaySystem shows by them (`CharacterMesh::AddAttractorMesh` keeps
/// each place's meshes with bit 1 before the others, FUN_10071e5d, and drops a mesh already at its place, FUN_100734b0;
/// FUN_10073517 attaches them): at a place with a bit-1 mesh, that one alone, the first of them in the list as kept,
/// which is the last one added; at a place without, every mesh. In the captures a helmet is on the head with flags 2
/// beside the character's own head with 4 (bit 2: attached in the bit-1 mesh's stead while that one is not loaded
/// yet), glasses with 0 beside the head, a weapon in a hand with 2, shoulder pads and back pieces with 0. Drawn
/// together, as they were here, the head's hair stood out through the helmet. A bit-1 mesh on the head is given
/// [`HEAD_REPLACED`] as its position. (The original's hiding modes, +0x74, are not here.)
pub fn shown_meshes(list: &[(u8, u8, u32, u32)]) -> Vec<(u8, u32, u32)> {
    let mut places: std::collections::BTreeMap<u8, (Option<(u32, u32)>, Vec<(u32, u32)>)> = Default::default();
    let mut seen: Vec<(u8, u32)> = Vec::new();
    // (the character's own head: the mesh at the head's place with bit 2 of its flags)
    let mut head = None;
    for &(flags, position, mesh, texture) in list {
        if seen.contains(&(position, mesh)) {
            continue;
        }
        seen.push((position, mesh));
        let place = places.entry(position).or_default();
        if flags & 2 != 0 {
            place.0 = Some((mesh, texture));
        } else {
            if position == 0 && flags & 4 != 0 && head.is_none() {
                head = Some(mesh);
            }
            place.1.push((mesh, texture));
        }
    }
    let mut out = Vec::new();
    for (position, (main, others)) in places {
        match main {
            Some((mesh, texture)) => {
                out.push((if position == 0 { HEAD_REPLACED } else { position }, mesh, texture));
                // (the head it stands in for, for the helmet's face: [`FACE_DONOR`])
                if let (0, Some(head)) = (position, head) {
                    out.push((FACE_DONOR, head, 0));
                }
            }
            None => out.extend(others.into_iter().map(|(mesh, texture)| (position, mesh, texture))),
        }
    }
    out
}

/// The clothes and, after them, the worn meshes of a character's full update: a counted list (a `0x3f1` count) of
/// meshes, each ten bytes: the attachment position (0 the head, 1 and 2 the hands, 3 and 4 the shoulders, 5 the back),
/// the mesh's instance, a texture to put on it (0: its own) and its flags; given as the meshes that are drawn
/// ([`shown_meshes`]). From the original's capture of 2026-10-30: a player's update ends its five clothes with
/// `000007e2` and `00 00009d3a 00000000 04`, the head 40250 (`head_opifexmale02`) with flags 4.
#[cfg(test)]
fn cloth_and_meshes(rest: &[u8]) -> (Vec<(String, u32)>, Vec<(u8, u32, u32)>) {
    let (clothes, meshes, _) = cloth_and_listed_meshes(rest);
    (clothes, shown_meshes(&meshes))
}

/// A creature's natural weapons (the full update's list after its meshes, read with the flags' bit 0x100 by Gamecode
/// FUN_100798aa: an `x3f1`-counted list of four words each, FUN_10065bcd: the low and high template, a code read into the
/// entry's +0x14 and one into +0x10): `(low, high, code)`. FUN_1006b14c makes an item of each pair at the creature's level and
/// keeps it by the code (FUN_1006a166); an `AttackInfo` names the code that swung (its last word). In the captures the codes
/// are four letters or digits ("ENW1", "LEW2", "QKSI"), the two words alike. The list is found by that shape after the
/// meshes, as the clothes' list before it may be empty and so not found ([`cloth_and_meshes`]).
fn natural_weapons(rest: &[u8]) -> Vec<(u32, u32, u32)> {
    let word = |k: usize| rest.get(k..k + 4).map(|b| u32::from_be_bytes(b.try_into().unwrap()));
    let code = |w: u32| w.to_be_bytes().iter().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit());
    for at in 0..rest.len().saturating_sub(20) {
        let Some(marker) = word(at).filter(|m| *m > 0 && m % 0x3f1 == 0 && (2..=33).contains(&(m / 0x3f1))) else { continue };
        let entries: Option<Vec<(u32, u32, u32)>> = (0..(marker / 0x3f1 - 1) as usize)
            .map(|i| {
                let e = at + 4 + 16 * i;
                let (low, high, c, c2) = (word(e)?, word(e + 4)?, word(e + 8)?, word(e + 12)?);
                (low > 0 && high >= low && code(c) && c2 == c).then_some((low, high, c))
            })
            .collect();
        if let Some(entries) = entries {
            return entries;
        }
    }
    Vec::new()
}

/// The clothes and the listed meshes `(flags, position, mesh, texture)` of a character's full update, as [`cloth_and_meshes`]
/// finds them.
fn cloth_and_listed_meshes(rest: &[u8]) -> (Vec<(String, u32)>, Vec<(u8, u8, u32, u32)>, Option<usize>) {
    let int = |at: usize| rest.get(at..at + 4).map(|b| i32::from_be_bytes(b.try_into().unwrap()));
    for start in 0..rest.len().saturating_sub(16) {
        let Some(marker) = int(start) else { break };
        if marker <= 0 || marker % 0x3f1 != 0 || !(2..=7).contains(&(marker / 0x3f1)) {
            continue;
        }
        let count = (marker / 0x3f1 - 1) as usize;
        let mut at = start + 4;
        let mut out = Vec::new();
        let mut valid = true;
        for slot in 0..count {
            let (Some(packed), Some(instance), Some(_)) = (int(at), int(at + 4), int(at + 8)) else {
                valid = false;
                break;
            };
            if packed & 0xffff != slot as i32 {
                valid = false;
                break;
            }
            at += 12;
            if (packed >> 16) > 0 {
                at += 8;
            }
            if instance > 0 {
                if let Some(part) = CLOTH_PARTS.get(slot) {
                    out.push((part.to_string(), instance as u32));
                }
            }
        }
        if valid && !out.is_empty() {
            let mut meshes: Vec<(u8, u8, u32, u32)> = Vec::new();
            let mut end = None;
            if let Some(marker) = int(at).filter(|m| *m > 0 && m % 0x3f1 == 0 && m / 0x3f1 <= 17) {
                let mut m = at + 4;
                for _ in 0..marker / 0x3f1 - 1 {
                    let Some(e) = rest.get(m..m + 10) else { break };
                    let word = |k: usize| u32::from_be_bytes(e[k..k + 4].try_into().unwrap());
                    if word(1) != 0 {
                        meshes.push((e[9], e[0], word(1), word(5)));
                    }
                    m += 10;
                }
                end = Some(m);
            }
            return (out, meshes, end);
        }
    }
    (Vec::new(), Vec::new(), None)
}

impl Message {
    /// The playfield announced by a [`PLAYFIELD`] message and where the
    /// character arrives in it: after the identity, a zero word, a flags
    /// byte, the position (three floats) and a playfield proxy (`'a'` and six
    /// words). The playfield to draw is the proxy's second word: for an
    /// ordinary playfield the same as the identity's instance, for an
    /// instanced one (a shop interior) the template the instance is of.
    pub fn arrival(&self) -> Option<(u32, [f32; 3])> {
        if self.kind != PLAYFIELD || self.data.len() < 17 {
            return None;
        }
        let f = |at: usize| f32::from_be_bytes(self.data[at..at + 4].try_into().unwrap());
        // (a generated building's playfield is drawn from its template playfield, which the generator data names; so is an
        // owned building's inside)
        let template = match (self.generated(), self.owned_building()) {
            (Some(g), _) => Some(g.template),
            (None, Some(b)) => Some(b.template),
            (None, None) => (self.data.len() >= 26 && self.data[17] == b'a').then(|| u32::from_be_bytes(self.data[22..26].try_into().unwrap())).filter(|&t| t != 0),
        };
        Some((template.unwrap_or(self.identity.1), [f(5), f(9), f(13)]))
    }

    /// The inside of a building someone owns (an organisation city's house: the proxy type `0xc79d`), from the
    /// [`PLAYFIELD`] message's object after the proxy: `OwnedBuildingGeneratorData_t` as Gamecode's
    /// `AnarchyBuildingPlayfieldFactoryClient_t` reads it before it makes the playfield (FUN_1011f23e; the object's own
    /// reader is FUN_101217c0): the object's identity and a word, the version, the playfield whose rooms the inside is
    /// (`ReadPlayfield` is given `(0xf4241, it)`), and with version 4 the playfield the building stands in (an identity),
    /// a word and a place (three floats); a list of fixtures and more follow, which nothing here reads. The proxy's own
    /// second word is the instance's number (0x37800a for a silo in the user's log of 2026-11-15), not a playfield of
    /// the game's data.
    pub fn owned_building(&self) -> Option<OwnedBuilding> {
        let d = &self.data;
        if self.kind != PLAYFIELD || d.len() < 62 || d[17] != b'a' {
            return None;
        }
        let w = |at: usize| u32::from_be_bytes(d[at..at + 4].try_into().unwrap());
        let version = w(54);
        if w(18) != 0xc79d || !(1..=4).contains(&version) || w(58) == 0 {
            return None;
        }
        let outside = (version == 4 && d.len() >= 86).then(|| ((w(62), w(66)), [f32::from_bits(w(74)), f32::from_bits(w(78)), f32::from_bits(w(82))]));
        Some(OwnedBuilding { instance: w(22), template: w(58), outside })
    }

    /// A generated building's layout (a mission dungeon: the proxy type `0xc79f` or `0xc7a1`), from the [`PLAYFIELD`] message's
    /// object after the proxy: `ACGBuildingGeneratorData_t` as Gamecode's FUN_100c773e reads it (the object's identity and a
    /// word, version 3, the width, the height and the floor step as shorts, the template playfield, the ambient colour's three
    /// bytes, then a count of `BuildingRoomInfo_t`: room, floor, x, y, turn; FUN_100cad28). The Arete Landing capture's ship:
    /// 24 x 24 blocks, step 128, template 382, ambient `c8c8c8`, 8 rooms.
    pub fn generated(&self) -> Option<Generated> {
        let d = &self.data;
        if self.kind != PLAYFIELD || d.len() < 73 || d[17] != b'a' {
            return None;
        }
        let w = |at: usize| u32::from_be_bytes(d[at..at + 4].try_into().unwrap());
        let s = |at: usize| u16::from_be_bytes(d[at..at + 2].try_into().unwrap());
        let proxy = w(18);
        if !matches!(proxy, 0xc79f | 0xc7a1) || w(42) != proxy || s(54) != 3 {
            return None;
        }
        let count = w(69) as usize;
        let rooms = (0..count.min(2500))
            .map_while(|k| {
                let at = 73 + k * 6;
                let r = d.get(at..at + 6)?;
                Some(GeneratedRoom { room: u16::from_be_bytes([r[0], r[1]]), floor: r[2] as i8, x: r[3], y: r[4], turn: r[5] })
            })
            .collect::<Vec<_>>();
        (rooms.len() == count).then(|| Generated { width: s(56), height: s(58), floor_step: s(60), template: w(62), ambient: [d[66], d[67], d[68]], rooms })
    }

    /// An instanced playfield's ids for its built-in objects (a [`PLAYFIELD`] message into ICC's shops): after the proxy, a
    /// `0xc77d` word and three more, the number of runs, then each run as five words: the kind (`0xc73d` terminal, `0xc748`
    /// door, `0xc75b` vending machine), 1, the first record's index in the playfield's dynel table, how many records, and the
    /// first record's id (the others counting on from it). Empty for a playfield whose objects keep their table ids.
    /// From live bytes (ICC 1186: terminal runs `(0xc73d, 54, 2, 0x58c197d5)` and `(0xc73d, 59, 1, 0x58c197d7)`, the bank
    /// being record 55).
    ///
    /// An owned building's inside ([`Message::owned_building`]) has the same runs after its own data: the outside's
    /// place (byte 74), five words, then the number of runs at byte 106 (the user's log of 2026-11-15: a notum silo's
    /// 138 bytes with one run, its door; the org headquarters' 258 with seven, which follow its dynel table's twelve
    /// records kind for kind). Read as an ordinary playfield's, the headquarters' terminals kept their table ids.
    pub fn instance_runs(&self) -> Vec<(u32, u32, u32, u32)> {
        if self.kind != PLAYFIELD {
            return Vec::new();
        }
        let w = |at: usize| self.data.get(at..at + 4).map(|b| u32::from_be_bytes(b.try_into().unwrap()));
        let start = match self.owned_building() {
            Some(_) => 90,
            None => match (17..self.data.len().saturating_sub(3)).find(|&at| w(at) == Some(0xc77d)) {
                Some(at) => at,
                None => return Vec::new(),
            },
        };
        let Some(count) = w(start + 16) else { return Vec::new() };
        (0..count.min(256) as usize)
            .map_while(|k| {
                let at = start + 20 + k * 20;
                Some((w(at)?, w(at + 4)?, w(at + 8)?, w(at + 12)?, w(at + 16)?))
            })
            .filter(|r| r.1 == 1)
            .map(|(kind, _, first, n, id)| (kind, first, n, id))
            .collect()
    }

    /// A [`GAME_TIME`] message (17 bytes: a header byte, then the words Gamecode's handler 0x10039800 reads at +0x18 of the
    /// message): the seconds into the day (a float), the day period, the day count and the server's time (unix seconds).
    pub fn game_time(&self) -> Option<(f32, i32, i32, i32)> {
        if self.kind != GAME_TIME || self.data.len() < 17 {
            return None;
        }
        let w = |at: usize| u32::from_be_bytes(self.data[at..at + 4].try_into().unwrap());
        Some((f32::from_bits(w(1)), w(5) as i32, w(9) as i32, w(13) as i32))
    }

    /// The nano programs active on a character (`SimpleCharFullUpdate`'s `ActiveNanos`: a count word `(n + 1) * 0x3f1`, then
    /// per nano the identity (type 0xcf1b, the nano's id), a word, and two times). The list is not at a fixed place in the
    /// message, so it is found by its shape: a count word followed by `n` entries that each begin with the type 0xcf1b.
    pub fn active_nanos(&self) -> Vec<u32> {
        self.active_nano_times().into_iter().map(|(id, _)| id).collect()
    }

    /// The same with the time each nano has left, in milliseconds (the entry's first time; the second is the same at
    /// login). The message has the time in hundredths of a second, as every program time on the wire and in the
    /// database is: in the captures a program's time left goes down by 100 a second from one update to the next (a
    /// four-hour program, 1440000, cast 54.9 s before: 1434525). Until 2026-11-18 the number was passed on as it came
    /// and taken for milliseconds, a tenth of the time.
    pub fn active_nano_times(&self) -> Vec<(u32, u32)> {
        const NANO_TYPE: u32 = 0xcf1b;
        if self.kind != ENTITY_INFO {
            return Vec::new();
        }
        let d = &self.data;
        let word = |at: usize| d.get(at..at + 4).map(|b| u32::from_be_bytes(b.try_into().unwrap()));
        for at in 0..d.len().saturating_sub(24) {
            let Some(count) = word(at).filter(|&c| c % 0x3f1 == 0 && c / 0x3f1 >= 2 && c / 0x3f1 <= 65) else { continue };
            let n = (count / 0x3f1 - 1) as usize;
            if (0..n).all(|i| word(at + 4 + 20 * i) == Some(NANO_TYPE)) {
                return (0..n).filter_map(|i| Some((word(at + 8 + 20 * i)?, word(at + 16 + 20 * i)?.saturating_mul(10)))).collect();
            }
        }
        Vec::new()
    }

    pub fn entity_info(&self) -> Option<EntityInfo> {
        if self.kind != ENTITY_INFO {
            return None;
        }
        let d = &self.data;
        let mut at = 1usize; // the header byte
        let take = |at: &mut usize, n: usize| -> Option<&[u8]> {
            let b = d.get(*at..*at + n)?;
            *at += n;
            Some(b)
        };
        let version = take(&mut at, 1)?[0];
        if !matches!(version, 0x39 | 0x3a) {
            return None;
        }
        let u32_at = |at: &mut usize| take(at, 4).map(|b| u32::from_be_bytes(b.try_into().unwrap()));
        let f32_at = |at: &mut usize| take(at, 4).map(|b| f32::from_be_bytes(b.try_into().unwrap()));
        let flags = u32_at(&mut at)?;
        let playfield = if flags & 0x40 != 0 { Some(u32_at(&mut at)?) } else { None };
        let fighting = if flags & 0x20 != 0 { Some((u32_at(&mut at)?, u32_at(&mut at)?)) } else { None };
        let position = [f32_at(&mut at)?, f32_at(&mut at)?, f32_at(&mut at)?];
        let rotation = if flags & 0x200 != 0 { Some([f32_at(&mut at)?, f32_at(&mut at)?, f32_at(&mut at)?, f32_at(&mut at)?]) } else { None };
        let packed = u32_at(&mut at)?;
        // The breed is the three bits at 5 (a Nanomage female packs 0x768, a Solitus female 0x729); the sex the two at 8.
        let (breed, sex) = (((packed >> 5) & 7) as u8, ((packed >> 8) & 3) as u8);
        let side = (packed & 7) as u8;
        let fatness = ((packed >> 3) & 3) as u8;
        let length = take(&mut at, 1)?[0] as usize;
        let text = take(&mut at, length)?;
        let name = String::from_utf8_lossy(text).trim_end_matches('\0').to_string();
        let flags2 = u32_at(&mut at)?;
        u32_at(&mut at)?;
        let model = if flags & 1 == 0 { u32_at(&mut at) } else { None };
        let tail = &d[at.min(d.len())..];
        let textures = if flags & 0x10 != 0 { texture_overrides(tail) } else { Vec::new() };
        let (clothes, listed, _) = cloth_and_listed_meshes(tail);
        let meshes = shown_meshes(&listed);
        let natural_weapons = if flags & 0x100 != 0 { natural_weapons(tail) } else { Vec::new() };
        // (a creature's fields in the reader's order, FUN_1007916d)
        let creature = creature_fields(d, at, flags).filter(|_| flags & 1 != 0);
        let (template, scale) = creature.as_ref().map_or((None, None), |c| (c.template.filter(|&t| t != 0), c.scale));
        let creature_robe = creature.as_ref().and_then(|c| c.robe);
        // (a player's: no template, which would have it drawn as a creature, but its scale and its monster body)
        let (monster, scale, player_mode, kept_scale, robe, player_status, player_run_speed, player_modifier) = match player_monster_and_scale(d, at, version, flags, flags2).filter(|_| flags & 1 == 0) {
            Some((monster, scale, mode, kept, robe, status, run_speed, modifier)) => (Some(monster), Some(scale), mode, kept, robe, status, run_speed, modifier),
            None => (None, scale, None, None, creature_robe, None, None, None),
        };
        let organization = if flags & 1 == 0 { player_organization(d, at, version, flags, flags2) } else { None };
        let scale_modifier = creature.as_ref().and_then(|c| c.scale_modifier).or(player_modifier);
        let move_mode = creature.as_ref().and_then(|c| c.move_mode).or(player_mode);
        let move_status = creature.as_ref().and_then(|c| c.move_status).or(player_status);
        let run_speed = creature.as_ref().and_then(|c| c.run_speed).or(player_run_speed);
        let refuses = d.last().is_some_and(|&b| b != 0);
        let (family, pet_type, health) = creature.as_ref().map_or((None, None, None), |c| (Some(c.family), Some(c.pet_type), Some(c.health)));
        let tower_type = creature.as_ref().map(|c| c.tower_type);
        let tower_built = creature.as_ref().is_some_and(|c| c.tower_built);
        let level = creature.as_ref().map(|c| c.level);
        Some(EntityInfo { version, flags, playfield, fighting, position, rotation, breed, sex, side, fatness, name, flags2, unknown_a0: model, textures, clothes, meshes, template, scale, monster, kept_scale, scale_modifier, robe, health, family, pet_type, tower_type, tower_built, move_mode, move_status, run_speed, level, natural_weapons, refuses, organization })
    }
}

#[cfg(test)]
mod entity_tests {
    use super::*;

    /// The battlestation queue's actions name the character as their target and carry the side as the second
    /// parameter; the server's word is one number.
    #[test]
    fn the_queues_actions_and_its_word() {
        // (the tradeskill combine, Shift + right click with an item in hand: the original's own message, captured
        // 2026-10-31, the held item first (N3Msg_TradeskillCombine 0x10028707 → FUN_10072a88), the one clicked second)
        let combine = use_item_on_item(0x1234_5678, (0x68, 0x5a), (0x68, 0x48));
        let text = "000000005100000000000000680000005a00000068000000480000";
        let captured: Vec<u8> = (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap()).collect();
        assert_eq!(captured.len(), 27);
        assert!(combine.body.ends_with(&captured), "{:02x?}", combine.body);
        let frame = queue_action(0x1234_5678, QUEUE_JOIN, 1);
        let body = &frame.body[frame.body.len() - 27..];
        assert_eq!(body[..9], [0, 0, 0, 0, 0xfd, 0, 0, 0, 0]);
        assert_eq!(body[9..17], [0, 0, 0xc3, 0x50, 0x12, 0x34, 0x56, 0x78]);
        assert_eq!(body[17..], [0, 0, 0, 0, 0, 0, 0, 1, 0, 0]);
        let word = |data: &[u8]| Message { kind: QUEUE_UPDATE, identity: (CHARACTER, 7), data: data.to_vec() };
        assert_eq!(queue_place(&word(&[0, 0, 0, 0, 5])), Some(5));
        assert_eq!(queue_place(&word(&[0, 0xff, 0xff, 0xff, 0xff])), Some(-1));
        assert_eq!(queue_place(&word(&[0, 0])), None);
        assert_eq!(queue_place(&Message { kind: 0x5e477770, identity: (CHARACTER, 7), data: vec![0; 5] }), None);
        // (a vehicle ordered: the header's byte and the goal's number)
        let frame = spawn_mech(7, 0xc80);
        assert_eq!(frame.body[frame.body.len() - 5..], [0, 0, 0, 0x0c, 0x80]);
    }
    /// A corpse's own look, from a captured announcement (a creature's remains): its CAT mesh, the body's scale, its
    /// turn, and the texture overrides after the dead one's second identity; its five clothes are all empty.
    #[test]
    fn a_corpse_says_how_it_looks() {
        let hex = "00000000080000000b0000000000000000454239a3419d72484459df08000000003f03c9c6000000003f5b78c90000028f0000000000000000006f000046f200000000001818050000001700000000000002bd00000000000002be00000000000002bf000000000000019c000000010000016800000088000000df000000000000003b00000000000000040000000600000059000000010000019f0000c350000001a07b1d0e000000002a000259fa0000003d00000161000000080002bf20000000220000003c0000001e52656d61696e73206f6620556e636c652050756d706b696e2d48656164000000000200000032000003f100000003000007e20000cf273a4e92a90000000400000000000000010000000000000000000000000000000000000000000001f5000000010000000400025a18000000000000c3507b1d0e00000017a60000000000000000000000000000000100000000000000000000000200000000000000000000000300000000000000000000000400000000000000000000000100000fc439202d2044656661756c74000000000000000000000000000000000000000000000454cf000000000000000031202d2044656661756c74320000000000000000000000000000000000000000000454cf000259fd0000000039202d2044656661756c74666666000000000000000000000000000000000000000259fe0000000000000000";
        let data: Vec<u8> = (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect();
        assert_eq!(corpse_of(&data), Some(0x7b1d0e00));
        let look = corpse_look(&data).unwrap();
        assert_eq!((look.mesh, look.scale), (0x259fa, 136));
        assert!((look.rotation[1] - 0.5148).abs() < 1e-3 && (look.rotation[3] - 0.8573).abs() < 1e-3 && look.rotation[0] == 0.0);
        assert!(look.clothes.is_empty());
        assert_eq!(look.textures, [("9 - Default".to_string(), 0x454cf), ("1 - Default2".to_string(), 0x454cf), ("9 - Defaultfff".to_string(), 0x259fe)]);
        // (a message with no corpse stats has no look; one cut off after the stats still has its mesh)
        assert_eq!(corpse_look(&data[..100]), None);
        let cut = corpse_look(&data[..300]).unwrap();
        assert_eq!((cut.mesh, cut.textures.len()), (0x259fa, 0));
    }


    #[test]
    fn a_duel_is_a_character_action_of_its_own_number() {
        // (the action is a whole word, 0x106; a challenge names its target, the answers do not)
        let (challenge, accept) = (duel(7, Some(9), 0, 0), duel(7, None, 1, 0));
        assert_eq!(challenge.body.len(), accept.body.len());
        let at = challenge.body.windows(4).position(|w| w == [0, 0, 1, 6]).unwrap();
        assert_eq!(&challenge.body[at + 8..at + 24], &[0, 0, 0xc3, 0x50, 0, 0, 0, 9, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(&accept.body[at + 8..at + 24], &[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0]);
        // (the refusal sent by itself says so in the second parameter)
        assert_eq!(&duel(7, None, 2, 1).body[at + 16..at + 24], &[0, 0, 0, 2, 0, 0, 0, 1]);
        // (the pet duel: its own actions, the same shape; accepting and refusing differ in the first parameter)
        let pet = |what| pet_duel(7, Some(9), what).body[at..at + 24].to_vec();
        assert_eq!(pet(0), [0, 0, 0, 0xef, 0, 0, 0, 0, 0, 0, 0xc3, 0x50, 0, 0, 0, 9, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(pet(1), [0, 0, 0, 0xf0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0]);
        assert_eq!(pet(2), [0, 0, 0, 0xf0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(pet(3)[..4], [0, 0, 0, 0xf1]);
    }

    #[test]
    fn a_skill_reset_is_a_character_action() {
        // (laid out as the info request is: the action, four zero bytes, no target, nothing, the skill's stat, two zero bytes)
        let (reset, info) = (reset_skill(7, 152).body, info_request(7, 9).body);
        assert_eq!(reset.len(), info.len());
        assert!(reset.ends_with(&[0x9a, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 152, 0, 0]));
        assert!(info.ends_with(&[0x69, 0, 0, 0, 0, 0, 0, 0xc3, 0x50, 0, 0, 0, 9, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
    }

    #[test]
    fn a_characters_info_packet_is_read() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        // (a character of no organization: the head, the four words, the four texts, the records)
        let mut data = vec![0, 64, 1, 4, 27, 3, 4, 0x04, 0xe2];
        data.extend([0, 0, 2, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        for name in ["Zachary", "", "Old hand", ""] {
            data.extend((name.len() as u16).to_be_bytes());
            data.extend(name.bytes());
        }
        for v in [7u32, 1, 12, 5, 2, 0, 9, 4, 0, 0, 0] {
            data.extend(v.to_be_bytes());
        }
        let info = character_info(&data).unwrap();
        assert_eq!((info.profession, info.level, info.title_level, info.side_xp), (4, 27, 3, 1250));
        assert_eq!((info.first.as_str(), info.last.as_str(), info.legacy.as_str(), info.rank.clone()), ("Zachary", "", "Old hand", None));
        assert_eq!((info.invaders_killed, info.killed_by_invaders, info.ai_level, info.duel_wins, info.duel_losses, info.solo_kills, info.team_kills), (7, 1, 12, 5, 2, 9, 4));
        assert_eq!(info_packet(&data).map(|i| (i.health, i.max_health)), Some((512, 768)));
        assert!(InfoBody::read(&data).unwrap().whole);
        // (a monster's is not a character's; a short one keeps what was read)
        data[1] = 80;
        assert_eq!(character_info(&data), None);
        assert_eq!(info_packet(&data).map(|i| (i.monster, i.health)), Some((true, 512)));
        data[1] = 64;
        data.truncate(50);
        assert_eq!(character_info(&data).map(|i| (i.first, i.invaders_killed)), Some(("Zachary".to_string(), 0)));
        // (captured, 2026-11-08: a member whose organization holds two tower fields, flags 0x43; the lists are a
        // count of (n + 1) * 0x3f1)
        let member = hex("0143010374070301a30000147500001475000000000000120600000000000000000005476f6f6e730000");
        assert_eq!(character_info(&member).map(|i| i.rank), Some(Some("Goons".to_string())), "cut after the rank, before the fields' count");
        let mut whole = member[..member.len() - 2].to_vec();
        whole.extend((3u32 * 0x3f1).to_be_bytes());
        for (number, id, name, values) in [(610u32, 4812834u32, "Avid Crater", [132u32, 4]), (570, 4988957, "South of Sabulum", [178, 5])] {
            whole.extend(number.to_be_bytes());
            whole.extend(0xc354u32.to_be_bytes());
            whole.extend(id.to_be_bytes());
            whole.extend((name.len() as u16).to_be_bytes());
            whole.extend(name.bytes());
            whole.extend(values[0].to_be_bytes());
            whole.extend(values[1].to_be_bytes());
        }
        whole.extend(6010u32.to_be_bytes());
        // (and its towers as items, flag 4: a high template of 0 is the low one, a quality past 0x1ff is masked)
        whole[1] |= 4;
        whole.extend((3u32 * 0x3f1).to_be_bytes());
        for item in [[201345u32, 0, 0x2c8, 9], [201334, 201335, 120, 9]] {
            for w in item {
                whole.extend(w.to_be_bytes());
            }
        }
        for v in [34451u32, 35, 30, 1, 0, 0, 2, 81, 0, 0, 0] {
            whole.extend(v.to_be_bytes());
        }
        let info = character_info(&whole).unwrap();
        assert_eq!(info.masters_of, ["Avid Crater", "South of Sabulum"]);
        assert_eq!(info.towers, [(201345, 201345, 0xc8), (201334, 201335, 120)]);
        assert_eq!((info.invaders_killed, info.ai_level, info.duel_wins, info.solo_kills, info.team_kills), (34451, 30, 1, 2, 81));
        assert!(InfoBody::read(&whole).unwrap().whole);
    }

    /// A `GameTime` message from a capture of the original (2026-11-08 18:11): 2:54 into the game's day, period 3,
    /// day 276880, the server's clock five seconds behind the capture's.
    #[test]
    fn the_game_time_follows_its_header_byte() {
        let data: Vec<u8> = (0..17).map(|i| u8::from_str_radix(&"014624000000000003000439906af10fb3"[2 * i..2 * i + 2], 16).unwrap()).collect();
        let m = Message { kind: GAME_TIME, identity: (0xc350, 0x39c16ee4), data };
        let (seconds, period, day, server) = m.game_time().unwrap();
        assert_eq!((seconds, period, day, server), (10496.0, 3, 0x43990, 1794183091));
        assert_eq!(((seconds as i32) / 3600, (seconds as i32) / 60 % 60), (2, 54));
    }

    fn bytes(hex: &str) -> Vec<u8> {
        let hex: String = hex.split_whitespace().collect();
        (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect()
    }

    /// A monster's entity message rewritten keeps everything but what the server sets, and the decoder reads the new values back.
    #[test]
    fn a_monster_is_set_and_read_back() {
        let data = bytes("003a0a0a4acb0020da15455d4df240c2b852443b140f00000000bf351336000000003f34f6af000006280a536861647920477579001088120100000000890000000014022f00000065da0063001f000000001c8000000000000000800000000301000100010001000100000002000000009ef345000003f1000017a6000000000000000000000000000000010003c89600000000000000020003c8b800000000000000030003c86800000000000000040003c8df0000000000000fc40000009ef3000000000401000076200000000002050004192500000000000000000000");
        let original = Message { kind: ENTITY_INFO, identity: (CHARACTER, 0x7b08289e), data: data.clone() };
        let info = original.entity_info().unwrap();
        // (the same values give back the same bytes)
        let same = set_monster(&data, &info.name, info.playfield.unwrap(), info.position, info.health.unwrap().0, info.health.unwrap().1).unwrap();
        assert_eq!(same, data);
        // (a new name, place and health)
        let changed = set_monster(&data, "Test Monster", 0x21d, [10.0, 2.0, -3.5], 40, 90).unwrap();
        let back = Message { kind: ENTITY_INFO, identity: (CHARACTER, 0x7b08289e), data: changed }.entity_info().unwrap();
        assert_eq!(back.name, "Test Monster");
        assert_eq!(back.playfield, Some(0x21d));
        assert_eq!(back.position, [10.0, 2.0, -3.5]);
        assert_eq!(back.health, Some((40, 90)));
        assert_eq!(back.template, info.template, "the appearance is kept");
        // (NPC-018: read in FUN_1007916d's order: the family a byte (flag 0x20000), two more bytes, a short of 0, the level
        // 20 a byte, the maximum 559 a short (0x800), no damage (0x4000), then the template, the scale 99 and the block)
        assert_eq!((info.family, info.health, info.template, info.scale, info.pet_type), (Some(0x89), Some((559, 559)), Some(0x65da), Some(99), Some(0)));
        assert_eq!((info.tower_type, info.tower_built), (Some(0), false));
        assert_eq!([tower_build_effect(1, true), tower_build_effect(2, true), tower_build_effect(3, true), tower_build_effect(4, true), tower_build_effect(6, true)], [Some(61092), Some(61093), Some(61091), Some(61090), Some(61091)]);
        assert_eq!([tower_build_effect(1, false), tower_build_effect(0, true), tower_build_effect(7, true)], [None; 3]);
    }

    /// The start of a monster's entity message from a capture.
    #[test]
    fn monster_from_capture() {
        let data = bytes(
            "00 3a 04 20 6a ca 00 00 02 1c 43 f5 f0 c7 41 00 28 f6 43 dc 31 c6 00 00 00 00 3f 38 be c4 00 00 00 00 3f 31 37 16 \
             00 00 07 41 09 4d 6f 70 68 69 6e 67 34 00 00 18 12 41 00 01 00 01 00 00 0f 7e 00 00 00 00",
        );
        let info = Message { kind: ENTITY_INFO, identity: (CHARACTER, 1933326420), data }.entity_info().unwrap();
        assert_eq!(info.name, "Mophing4");
        assert_eq!(info.playfield, Some(0x21c));
        assert!((info.position[0] - 491.9).abs() < 0.1 && (info.position[1] - 8.0).abs() < 0.1);
        // (Packed 0x741: bits 5-7 give 2, an Opifex; a Nanomage female packs 3 there, which the user's character confirmed.)
        assert_eq!((info.breed, info.sex), (2, 3));
        assert!(info.is_player());
        assert_eq!(info.unknown_a0, Some(0xf7e));
    }

    /// A camp's boss as the server announced it on 2026-12-22 ("Avenger Ordo of the Outcast", Wailing Wastes): its `Scale`
    /// 136, the flags' bit 24 with its byte 100 after the run speed, and two running programs, 160067 (a 0xcf35 that adds
    /// 100 to stat 360) and 160074 (a 0xcf26 effect), each with 100 seconds left.
    pub const CAMP_BOSS: &str = "003a032a4a4300000227448e821841c7719544d449b800000000bd5755bb800000003f7fa55f000005cb1c4176656e676572204f72646f206f6620746865204f75746361737400100812010000000012000000003259a100000095f30088001f000000001c80000000000000000000000003010001000100010001000000020000ab6400000bd30000cf1b000271430000000000002710000027100000cf1b0002714a000000000000271000002710000017a6000000000000000000000000000000010000000000000000000000020000000000000000000000030000000000000000000000040000000000000000000003f10000000000";

    /// The byte with the flags' bit 24 is the `Scale` stat's part of the modifier map ([`EntityInfo::scale_modifier`]),
    /// read after a creature's run speed; a creature without the bit has none.
    #[test]
    fn a_creatures_update_has_its_scale_modifier() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let boss = Message { kind: ENTITY_INFO, identity: (CHARACTER, 0x7bbe40f0), data: hex(CAMP_BOSS) };
        let info = boss.entity_info().unwrap();
        assert_eq!((info.name.as_str(), info.template, info.scale, info.run_speed), ("Avenger Ordo of the Outcast", Some(0x95f3), Some(136), Some(0xab)));
        assert_eq!(info.scale_modifier, Some(100));
        assert_eq!(boss.active_nano_times(), vec![(160067, 100_000), (160074, 100_000)]);
        // (the same creature without the bit and its byte: none)
        let mut plain = hex(CAMP_BOSS);
        plain[2] &= !1;
        plain.remove(130);
        let info = Message { kind: ENTITY_INFO, identity: (CHARACTER, 0x7bbe40f0), data: plain }.entity_info().unwrap();
        assert_eq!((info.scale, info.run_speed, info.scale_modifier), (Some(136), Some(0xab), None));
    }

    /// Three of the captures' player updates, whole to their movement block and a little past it (names
    /// overwritten): `arete-20261031-0842` #2883 and #3567, one player before and after he put a Yalmaha XL on, and
    /// `arete-20261031-1505` #857.
    pub const ON_FOOT: &str = "003a00004ac80000028f4546e9cb420fa8f5445c0f25000000003f4af648000000003f1c05420000064909414141414141414100001812410001000100000eb400000000002d017901aa017401a7017b01897b095400000000000064007f010000002a00000000000000008000000003010001000100010001000000030000000000000000000000000000000000009d3a9f0000";
    pub const ON_A_CRAFT: &str = "003a00806aca0000028f454894914268d19f44689747beacef5bbd42df88bc8c105a3f709b780000064909414141414141414100201812410001000100000eb400000000002d017901aa017401a7017b01897b0954000001848e0014007f010000002abf620ead40e6f300410b328807020101000100010001000000033f80000000000000000000000000000000009d3a01d9640000";
    pub const FLYING: &str = "003a04006aca0000021c43faac204128f670440c117200000000bf7df8dd000000003e00a22c0000066908414141414141410020181241100001ff000046bc02a68eec0126040103ed045004c9045204d300001280000e4f4f4f4f4f4f4f4f4f4f4f4f4f4fdc105e0000000000006e0075000000002a80000000000000008000000007010001000100010001000000030000000000000000000000000000000000009cff06be0000";

    /// A player's body scale and monster body, from the captures' full updates (cut after the scale, the names
    /// overwritten): 110 and 90 of two players at Arete Landing; 110 behind an organization's name (the flags' bit
    /// 26); 90 before visual flags that are not 0x1f (which the creatures' search by shape would not find); and a
    /// player in a Yalmaha, template 99470 at 20. A player has no template; a creature no monster word.
    #[test]
    fn a_player_is_announced_with_its_scale() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let read = |s: &str| {
            let info = Message { kind: ENTITY_INFO, identity: (CHARACTER, 0x1234), data: hex(s) }.entity_info().unwrap();
            assert!(info.is_player() && info.template.is_none());
            (info.monster, info.scale)
        };
        assert_eq!(read("003a00204ac80020da154561917f42510f5b4444583a00000000bf70e0f5000000003ead5c330000058809414141414141414100001812410001000100000014000000000005000f0006000a00030003000301003c0000000000006e001f000000002a80"), (Some(0), Some(110)));
        assert_eq!(read("003a00004aca0020da15456190fb42510f5b4444b0b4000000003cdfb3c2000000003f7fe790000005880941414141414141410000181241000100010000002e00000000000500120009000d0006000600060100530000000000005a001f000000002a00"), (Some(0), Some(90)));
        // (the update's last byte becomes the character's +0x21d, FUN_1007835c: 0 here, as in every capture)
        let mut data = hex("003a00004aca0020da15456190fb42510f5b4444b0b4000000003cdfb3c2000000003f7fe790000005880941414141414141410000181241000100010000002e00000000000500120009000d0006000600060100530000000000005a001f000000002a00");
        assert!(!Message { kind: ENTITY_INFO, identity: (CHARACTER, 0x1234), data: data.clone() }.entity_info().unwrap().refuses);
        *data.last_mut().unwrap() = 1;
        assert!(Message { kind: ENTITY_INFO, identity: (CHARACTER, 0x1234), data }.entity_info().unwrap().refuses);
        assert_eq!(
            read("003a04004ace0020d9764368322242157fff43629101000000003f7fea4e000000003cd2c4940000074908414141414141410000181241000000ab000002cb02a5f892000500be00ca00b800ba00d500ba001de01300144f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f3b03960000000000006e001f000000002a00"),
            (Some(0), Some(110))
        );
        assert_eq!(read("003a04006aca0000028f45455000424dc7ad4458800000000000bf3504f3800000003f3504f4000006600a4141414141414141410000181249000100010000141b000000000005017d017d017d01e8018001ac0019f81800054f4f4f4f4f7e06420000000000005a007f000000002a80"), (Some(0), Some(90)));
        assert_eq!(read("003a00a06ac80000028f4549f000421000004464c00000000000bf536d47000000003f10579d0000064a0b414141414141414141410020181241000100010000074e0000000000050190018000fd0156016800ff700856000001848e0014003b010000002a80"), (Some(99470), Some(20)));
        // (those five are cut before the block; whole, the update also says the movement mode and, for one on a
        // craft, the scale it had before. Three of the captures' players: one on foot who runs; the same one a few
        // seconds later, away on a Yalmaha XL and flying, 100 before it; and one flying on his own body)
        let read = |s: &str| {
            let info = Message { kind: ENTITY_INFO, identity: (CHARACTER, 0x1234), data: hex(s) }.entity_info().unwrap();
            (info.monster, info.scale, info.move_mode, info.kept_scale)
        };
        assert_eq!(read(ON_FOOT), (Some(0), Some(100), Some(3), None));
        assert_eq!(read(ON_A_CRAFT), (Some(99470), Some(20), Some(7), Some(100)));
        assert_eq!(read(FLYING), (Some(0), Some(110), Some(7), None));
        assert_eq!(Message { kind: ENTITY_INFO, identity: (CHARACTER, 0x1234), data: hex(ON_A_CRAFT) }.entity_info().unwrap().scale_modifier, None);
        // (cut short before the scale: none, and the rest still read)
        let short = Message { kind: ENTITY_INFO, identity: (CHARACTER, 0x1234), data: hex("003a00204ac80020da154561917f42510f5b4444583a00000000bf70e0f5000000003ead5c330000058809414141414141414100001812410001000100000014000000000005000f0006000a00030003000301003c00000000") }.entity_info().unwrap();
        assert_eq!((short.monster, short.scale, short.unknown_a0), (None, None, Some(0x14)));
        assert_eq!(short.robe, None);
        // (the build, the packed word's two bits at 3, and the robe flag, the byte after the scale's short: the first
        // player is medium, the fourth (a Nanomage male, packed 0x660) thin, neither robed; the fourth with the byte set)
        let look = |s: &str| {
            let info = Message { kind: ENTITY_INFO, identity: (CHARACTER, 0x1234), data: hex(s) }.entity_info().unwrap();
            (info.breed, info.sex, info.fatness, info.robe)
        };
        assert_eq!(look("003a00204ac80020da154561917f42510f5b4444583a00000000bf70e0f5000000003ead5c330000058809414141414141414100001812410001000100000014000000000005000f0006000a00030003000301003c0000000000006e001f000000002a80"), (4, 1, 1, Some(0)));
        let thin = "003a04006aca0000028f45455000424dc7ad4458800000000000bf3504f3800000003f3504f4000006600a4141414141414141410000181249000100010000141b000000000005017d017d017d01e8018001ac0019f81800054f4f4f4f4f7e06420000000000005a007f000000002a80";
        assert_eq!(look(thin), (3, 2, 0, Some(0)));
        assert_eq!(look(&thin.replace("5a007f00", "5a007f01")), (3, 2, 0, Some(1)));
    }

    /// The original's capture of 2026-10-30, Arete Landing: a Wounded Dockworker is announced sitting on the ground
    /// (movement mode 8), Rex Larsson rooted (1); the dockworker's helmet and the head it stands in for are both kept.
    #[test]
    fn a_wounded_dockworker_is_announced_on_the_ground() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let wounded = Message { kind: ENTITY_INFO, identity: (CHARACTER, 0x7b082893), data: hex("003a0a224acb0020da15455ffedf4223dc28444ff918000000003f35f9ab000000003f340eef0000058813576f756e64656420446f636b776f726b657200108c120100000000890bb80000000100201400048448005a001f000000001c0000000000000000800000000801000100010001000100000002000000009cc21e000003f1000017a600000000000482830000000000000001000482810000000000000002000482820000000000000003000482800000000000000004000482840000000000000bd3000003213600000000020000009cc200000000040000000000") }.entity_info().unwrap();
        assert_eq!((wounded.name.as_str(), wounded.template, wounded.scale, wounded.move_mode), ("Wounded Dockworker", Some(0x48448), Some(90), Some(8)));
        assert_eq!(wounded.meshes, vec![(HEAD_REPLACED, 0x32136, 0), (FACE_DONOR, 0x9cc2, 0)]);
        let rex = Message { kind: ENTITY_INFO, identity: (CHARACTER, 0x7b082888), data: hex("003a0a224acb0020da1545628236424efae14444e52c00000000bf35a481000000003f3464d8000006280c526578204c617273736f6e00108c120100000000890bb80000000f01ff00000065da0061001f000000001c8000000000000000800000000101000100010001000100000002000000009ef334000003f1000017a600000000000482830000000000000001000482810000000000000002000482820000000000000003000482800000000000000004000482840000000000000bd3000003214000000000020000009ef300000000040000000000") }.entity_info().unwrap();
        assert_eq!((rex.name.as_str(), rex.move_mode), ("Rex Larsson", Some(1)));
        // (the run speed is the byte after the head's mesh: 30 and 52)
        assert_eq!((wounded.run_speed, rex.run_speed), (Some(30), Some(52)));
        // (a corpse names the one that died in its stats 415 and 416, read at their place: an unplaced corpse's header,
        // 31 bytes, then the count of four stats, (4 + 1) x 0x3f1)
        let corpse = hex("00000000080000000000000001000000000000000000000000000000000000000013b50000019c000000010000019f0000c350000001a07b1a64330000002a0000170c");
        assert_eq!((corpse_of(&corpse), corpse_of(&corpse[..44])), (Some(0x7b1a6433), None));
    }

    /// The 2026-10-31 15:05 capture's pets (#290 and the drone): their health and maximum, as their info packets give them.
    #[test]
    fn pet_health_from_capture() {
        let data = bytes(
            "00 3a 0a 2a 6a 53 00 00 02 1c 43 d3 52 8a 41 70 28 f6 43 cc 56 e3 80 00 00 00 00 00 00 00 80 00 00 00 3f 80 00 00 00 00 05 e8 \
             0e 52 61 76 65 6e 69 6e 67 20 4d 2d 36 30 00 10 08 52 01 00 00 00 00 5f 00 0c 00 00 dc 5a a3 00 00 03 56 47 00 82 00 1f",
        );
        let info = Message { kind: ENTITY_INFO, identity: (CHARACTER, 0x7b1e6d64), data }.entity_info().unwrap();
        assert_eq!((info.name.as_str(), info.health, info.family), ("Ravening M-60", Some((0x5aa3, 0x5aa3)), Some(0x5f)));
        let data = bytes(
            "00 3a 0a 2a 62 43 00 00 02 1c 43 d3 52 8a 41 70 28 f6 43 cc 56 e3 00 00 00 00 00 00 00 00 00 00 00 00 3f 80 00 00 00 00 05 e8 \
             18 57 69 64 6f 77 6d 61 6b 65 72 20 42 61 74 74 6c 65 20 44 72 6f 6e 65 00 10 08 12 01 00 00 00 00 5f 00 0a 00 00 dc 00 01 0f e9 \
             00 00 03 57 30 00 82 00 1f",
        );
        let info = Message { kind: ENTITY_INFO, identity: (CHARACTER, 0x7b1e6d65), data }.entity_info().unwrap();
        assert_eq!(info.health, Some((0x10fe9, 0x10fe9)));
    }

    /// The character from the capture (a player: sex 2).
    #[test]
    fn player_from_capture() {
        let data = bytes(
            "00 3a 00 00 4a c8 00 00 02 1c 43 f6 c8 ec 41 00 28 f6 43 df ae 6e 00 00 00 00 3f 74 12 40 00 00 00 00 3e 9a 78 2f \
             00 00 06 29 0d 42 72 61 73 73 63 61 73 69 6e 67 73 00 00 18 12 41 00 01 00 01 00 00 01 6d 00 00 00 00",
        );
        let info = Message { kind: ENTITY_INFO, identity: (CHARACTER, 598284), data }.entity_info().unwrap();
        assert_eq!(info.name, "Brasscasings");
        assert_eq!((info.breed, info.sex), (1, 2));
        assert!(info.is_player());
        assert_eq!(info.unknown_a0, Some(365));
        assert!(info.textures.is_empty() || info.textures.iter().all(|t| !t.0.is_empty()));
    }
}

#[cfg(test)]
mod follow_target_tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect()
    }

    /// The captures' four forms of `FollowTarget`: a walk from one place to another (type 1); a pet sent running round a
    /// building (type 2, following itself, six places); a stop (type 2, nobody followed, no places); and a stop at a
    /// place (type 2, the full stop's mode, the one place where it is).
    #[test]
    fn the_follow_target_message_is_read_as_the_original_reads_it() {
        let say = |id: u32, data: &str| follow_target(&Message { kind: 0x260f3671, identity: (0xc350, id), data: hex(data) }).unwrap();
        let walk = say(7, "000118024561010b424fb3324444cc104560f378425200004444b2ba");
        assert_eq!((walk.mode, walk.target, walk.waypoints.len()), (PATH_WALK, (0xc350, 7), 2));
        assert!((walk.start[0] - 3600.07).abs() < 0.01 && walk.start == walk.waypoints[0] && (walk.waypoints[1][2] - 786.79).abs() < 0.01, "{walk:?}");
        let pet = say(0x7b1e6d64, "0002190000c3507b1e6d6400000000445cd3a041fe7ae2446527eb06445cd3a041fee148446527eb4455840042033334445bfc0044554400420333344465fc0044566c004203333444689c0044569400420d9629446c5c00445994714210df9844661ecc");
        assert_eq!((pet.mode, pet.target, pet.waypoints.len()), (PATH_RUN, (0xc350, 0x7b1e6d64), 6));
        assert!((pet.start[0] - 883.3).abs() < 0.1 && (pet.start[2] - 916.6).abs() < 0.1, "{pet:?}");
        assert!((pet.waypoints[1][0] - 854.1).abs() < 0.1 && (pet.waypoints[1][2] - 879.9).abs() < 0.1 && (pet.waypoints[5][0] - 870.3).abs() < 0.1, "{pet:?}");
        let stop = say(7, "0002190000000000000000400000004560ffa0424fb3324444cc6d00");
        assert_eq!((stop.mode, stop.target, stop.waypoints.len()), (PATH_RUN, (0, 0), 0));
        assert!((stop.start[0] - 3599.98).abs() < 0.01, "{stop:?}");
        let halt = say(7, "00021500000000000000000000000045611fbf4252fae14442655c0145611fbf4252fae14442655c");
        assert_eq!((halt.mode, halt.target, halt.waypoints.clone()), (0x15, (0, 0), vec![halt.start]));
        // (another kind, another type and one cut short are not read)
        assert!(follow_target(&Message { kind: 0x260f3671, identity: (0xc350, 7), data: hex("000318024561010b") }).is_none());
        assert!(follow_target(&Message { kind: 0x260f3671, identity: (0xc350, 7), data: hex("000118024561010b424fb3324444cc10") }).is_none());
        assert!(follow_target(&Message { kind: 0x54111123, identity: (0xc350, 7), data: hex("000118024561010b424fb3324444cc104560f378425200004444b2ba") }).is_none());
    }
}

#[cfg(test)]
mod zoning_tests {
    use super::*;

    /// The announcement of West Athens from a capture.
    /// The request for missions is the original's, byte for byte (the capture of 2026-11-08: character 0x39c16ee4 at
    /// ICC's neutral terminal, difficulty 6 and the other sliders at 0).
    #[test]
    fn the_mission_request_is_the_originals() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let frame = quest_alternative(0x39c16ee4, [6, 0, 0, 0, 0, 0, 0], 1, (0xdac1, 0xc000028f));
        let m = Message::parse(&frame).unwrap();
        assert_eq!((m.kind, m.identity), (0x5c436609, (CHARACTER, 0x39c16ee4)));
        assert_eq!(m.data, hex("00040600000000000000000000010000dac1c000028f00"));
    }

    /// The ways into an org city's notum silo and its headquarters, whole, from the user's log of 2026-11-15 (the first
    /// log kept 28 bytes and the rest of this test was made up to the original's reader; the real ones agree with it):
    /// the playfield to draw is the one the building's data names (4350 and 4349), not the instance's number, and the
    /// runs give the building's built-in objects the server's ids.
    #[test]
    fn an_owned_buildings_inside_is_its_templates_playfield() {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let silo = hex(concat!(
            "000000000442cf9f2840c0a3d1427c0aa0610000c79d0037800a000000000000000000009c500020e186",
            "0000c77b0037800a0000000100000004000010fe0000c79e0000177a0c01f9bf4459000040a0000044a00000",
            "000186a0000000003f9608d0000000000000000000000001",
            "0000c74800000001000000000000000110c85800",
            "ffffffffffffffff"
        ));
        assert_eq!(silo.len(), 138);
        let m = Message { kind: PLAYFIELD, identity: (0x9c50, 0x20e186), data: silo };
        let b = m.owned_building().unwrap();
        assert_eq!((b.instance, b.template, b.outside), (0x37800a, 4350, Some(((0xc79e, 6010), [868.0, 5.0, 1280.0]))));
        assert_eq!(m.arrival().map(|a| a.0), Some(4350));
        assert_eq!(m.generated(), None);
        assert_eq!(m.instance_runs(), [(0xc748, 0, 1, 0x10c85800)]);
        // (cut before the data, it is the proxy's number as before)
        let short = Message { data: m.data[..42].to_vec(), ..m.clone() };
        assert_eq!((short.owned_building(), short.arrival().map(|a| a.0)), (None, Some(0x37800a)));
        assert_eq!(short.instance_runs(), []);

        let headquarters = hex(concat!(
            "0000000004434fcddf4106f5c342fe890b610000c79d00378006000000000000000000009c500020e0e6",
            "0000c77b003780060000000100000004000010fd0000c79e0000177a0c01f9bd446f000040a0000044b58000",
            "000186a000000000041ccfd0000000010000006400000007",
            "0000c73d0000000100000000000000045968636d",
            "0000c74800000001000000040000000110c86e88",
            "0000c73d00000001000000050000000259686371",
            "0000c74800000001000000070000000110c86e89",
            "0000c73d00000001000000080000000159686373",
            "0000c74800000001000000090000000210c86e8a",
            "0000c73d000000010000000b0000000159686374",
            "ffffffffffffffff"
        ));
        assert_eq!(headquarters.len(), 258);
        let m = Message { kind: PLAYFIELD, identity: (0x9c50, 0x20e0e6), data: headquarters };
        let b = m.owned_building().unwrap();
        assert_eq!((b.instance, b.template, b.outside), (0x378006, 4349, Some(((0xc79e, 6010), [956.0, 5.0, 1452.0]))));
        let (playfield, at) = m.arrival().unwrap();
        assert_eq!(playfield, 4349);
        assert!((at[0] - 207.80).abs() < 0.01 && (at[1] - 8.435).abs() < 0.001 && (at[2] - 127.27).abs() < 0.01);
        // (the playfield's dynel table: four machines, a door, two machines, a door, a machine, two doors, a machine)
        assert_eq!(
            m.instance_runs(),
            [(0xc73d, 0, 4, 0x5968636d), (0xc748, 4, 1, 0x10c86e88), (0xc73d, 5, 2, 0x59686371), (0xc748, 7, 1, 0x10c86e89), (0xc73d, 8, 1, 0x59686373), (0xc748, 9, 2, 0x10c86e8a), (0xc73d, 11, 1, 0x59686374)]
        );
    }

    #[test]
    fn arrival_from_capture() {
        let data: Vec<u8> = [0u8, 0, 0, 0, 4, 0x44, 0x2f, 0xdf, 0xf2, 0x41, 0x20, 0x1d, 0x07, 0x43, 0xd4, 0x61, 0x42, 0x61, 0, 0, 0xc7, 0x9c, 0, 0, 2, 0x21].to_vec();
        let m = Message { kind: PLAYFIELD, identity: (0x9c50, 0x221), data };
        let (playfield, at) = m.arrival().unwrap();
        assert_eq!(playfield, 545);
        assert!((at[0] - 703.5).abs() < 0.01 && (at[1] - 10.007).abs() < 0.01 && (at[2] - 424.76).abs() < 0.01);
    }
}

#[cfg(test)]
mod instance_tests {
    use super::*;

    /// A shop interior: an instance (0x20d8c4) of playfield 0x1260.
    #[test]
    fn instanced_playfield_uses_its_template() {
        let mut data = vec![0u8, 0, 0, 0, 4];
        for v in [192.2f32, 9.06, 153.99] {
            data.extend_from_slice(&v.to_be_bytes());
        }
        data.push(b'a');
        for w in [0xc79eu32, 0x1260, 0, 0xc02b021c, 0x9c50, 0x20d8c4] {
            data.extend_from_slice(&w.to_be_bytes());
        }
        let m = Message { kind: PLAYFIELD, identity: (0x9c50, 0x20d8c4), data };
        assert_eq!(m.arrival().unwrap().0, 0x1260);
    }
}

#[cfg(test)]
mod nano_tests {
    use super::*;

    /// Two active nanos, shaped as in a captured update of a player.
    #[test]
    fn the_active_nanos_are_found() {
        let mut data = vec![0x00, 0x3a, 0x01, 0x00, 0x4a, 0xc8];
        data.extend_from_slice(&(3u32 * 0x3f1).to_be_bytes());
        for (nano, t) in [(0x27cbdu32, 0x13ad21u32), (0x23fddu32, 0x13a99du32)] {
            for w in [0xcf1bu32, nano, 0, t, t] {
                data.extend_from_slice(&w.to_be_bytes());
            }
        }
        data.extend_from_slice(&[0, 0, 0x17, 0xa6, 0, 0]);
        let m = Message { kind: ENTITY_INFO, identity: (0xc350, 1), data };
        assert_eq!(m.active_nanos(), vec![0x27cbd, 0x23fdd]);
        // (hundredths of a second in the message: three and a half hours left of each)
        assert_eq!(m.active_nano_times(), vec![(0x27cbd, 0x13ad21 * 10), (0x23fdd, 0x13a99d * 10)]);
        assert!(Message { kind: ENTITY_INFO, identity: (0xc350, 1), data: vec![0; 40] }.active_nanos().is_empty());
    }
}

#[cfg(test)]
mod text_command_tests {
    use super::*;

    #[test]
    fn a_text_command_is_a_character_action_with_the_window_and_a_number() {
        let played = text_command(0x12345678, TEXT_PLAYED, 3, 0).body;
        let set = text_command(0x12345678, TEXT_TEAM_LOOT_SET, 0, 5).body;
        // (the same length as the other actions with no text, and the fields where they have them)
        assert_eq!(played.len(), reset_skill(0x12345678, 0).body.len());
        let body = &played[played.len() - 27..];
        assert_eq!(body, &[0, 0, 0, 0, 0x85, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0][..]);
        assert_eq!(&set[set.len() - 27..][4..9], &[0x7f, 0, 0, 0, 0]);
        assert_eq!(&set[set.len() - 6..], &[0, 0, 0, 5, 0, 0]);
        // (the server's answers as they came on 2026-11-12, the organization's number put to 1: the info with its
        // seven texts and no areas, the contract with no items)
        let text = |t: &str| [&(t.len() as u16).to_be_bytes()[..], t.as_bytes()].concat();
        let head = |kind: u8| [&[0, kind][..], &[0; 8], &0xdeaau32.to_be_bytes(), &1u32.to_be_bytes()].concat();
        let info = [head(2), text("Corrupted"), text(""), text(""), text(""), text("Anarchism"), text(""), text("Anarchist"), 0x3f1u32.to_be_bytes().to_vec()].concat();
        assert_eq!(info.len(), 63);
        let read = org_info(&info).unwrap();
        assert_eq!((read.organization, read.name.as_str(), read.governing_form.as_str(), read.leader.as_str(), read.rank.as_str(), read.areas.len()), ((0xdeaa, 1), "Corrupted", "Anarchism", "", "Anarchist", 0));
        // (an area: playfield, an identity, its name, level and type)
        let area = [&655u32.to_be_bytes()[..], &[0; 8], &text("Site 4"), &120u32.to_be_bytes(), &4u32.to_be_bytes()].concat();
        let with_area = [&info[..info.len() - 4], &(2 * 0x3f1u32).to_be_bytes(), &area].concat();
        assert_eq!(org_info(&with_area).unwrap().areas, vec![OrgArea { playfield: 655, name: "Site 4".into(), level: 120, kind: 4 }]);
        assert_eq!(org_info(&info[..40]), None);
        let contract = [head(1), 0x3f1u32.to_be_bytes().to_vec(), vec![1]].concat();
        assert_eq!(contract.len(), 23);
        assert_eq!(org_contract(&contract), Some(((0xdeaa, 1), Vec::new())));
        let item = [&0x40u32.to_be_bytes()[..], &1u16.to_be_bytes(), &1u16.to_be_bytes(), &[0; 8], &1000u32.to_be_bytes(), &1001u32.to_be_bytes(), &50u32.to_be_bytes(), &0u32.to_be_bytes()].concat();
        let with_item = [head(1), (2 * 0x3f1u32).to_be_bytes().to_vec(), item, vec![1]].concat();
        assert_eq!(org_contract(&with_item).unwrap().1, vec![crate::inventory::Entry { slot: 0x40, flags: 1, count: 1, container: (0, 0), low_id: 1000, high_id: 1001, quality: 50, extra: 0 }]);
        assert_eq!((org_contract(&info), org_info(&contract)), (None, None));
        // (the questions: an invitation with the name and the tax, the two about the tax, a promotion of the first
        // identity; the info and the contract are none of them)
        let asked = |kind: u8, member: u32, rest: Vec<u8>| [&[0, kind][..], &0xc350u32.to_be_bytes(), &member.to_be_bytes(), &0xdeaau32.to_be_bytes(), &1u32.to_be_bytes(), &rest].concat();
        assert_eq!(org_ask(&asked(5, 7, [text("Us"), 3u32.to_be_bytes().to_vec()].concat())), Some(OrgAsk::Invitation { organization: (0xdeaa, 1), name: "Us".into(), tax: 3 }));
        assert_eq!(org_ask(&asked(7, 7, 500u32.to_be_bytes().to_vec())), Some(OrgAsk::LeavePayTax { organization: (0xdeaa, 1), tax: 500 }));
        assert_eq!(org_ask(&asked(8, 7, 9u32.to_be_bytes().to_vec())), Some(OrgAsk::TaxChanged { tax: 9 }));
        assert_eq!(org_ask(&asked(9, 7, Vec::new())), Some(OrgAsk::Promotion { member: (0xc350, 7) }));
        assert_eq!((org_ask(&asked(5, 7, text("Us"))), org_ask(&asked(7, 7, vec![0, 0])), org_ask(&info), org_ask(&contract)), (None, None, None, None));
        // (a confirmed promotion is command 10 with the byte 1)
        assert!(org_command(1, 10, (0xc350, 7), 0, "", true).body.ends_with(&[0, 10, 0, 0, 0xc3, 0x50, 0, 0, 0, 7, 0, 0, 0, 0, 1]));
        // (an organization command: number, identity, window; a text only for those that have one; a byte for 10)
        assert!(org_command(1, 5, (0xc350, 7), 2, "ignored", false).body.ends_with(&[0, 5, 0, 0, 0xc3, 0x50, 0, 0, 0, 7, 0, 0, 0, 2]));
        assert!(org_command(1, 0xd, (0, 0), 0, "Abc", false).body.ends_with(&[0, 0xd, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, b'A', b'b', b'c']));
        assert!(org_command(1, 10, (0xc350, 7), 0, "", true).body.ends_with(&[0, 0, 0, 7, 0, 0, 0, 0, 1]));
    }
}
