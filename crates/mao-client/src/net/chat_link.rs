//! The chat server's connection: a thread of its own, started with the first character and kept from then on.

use super::*;

/// Once per run, kept across zonings: the server's lines go to the chat window (and the on-screen log), and what the
/// window sends goes out through `send_chat`.
pub(super) fn start(own: u32) {
    if std::env::var_os("MAO_NO_CHAT").is_none() && !CHAT_STARTED.swap(true, std::sync::atomic::Ordering::SeqCst) {
        if let Ok((user, password)) = credentials() {
            let (out_tx, out_rx) = std::sync::mpsc::channel::<crate::chatwindow::Out>();
            let _ = CHAT_OUT.set(std::sync::Mutex::new(out_tx));
            std::thread::spawn(move || {
                let server = std::env::var("MAO_CHAT_SERVER").unwrap_or_else(|_| mao_net::chat::SERVER.to_string());
                // (a connection that ends is made again, as the original's is (FUN_1008a2c1 counts its attempts): here
                // after some seconds, more after each that did not get as far as logging in, and no more after five such
                // in a row. The loop's body is not indented again.)
                let (mut failed, mut again) = (0u32, false);
                loop {
                let mut logged_in = false;
                let result = (|| -> Result<(), mao_net::chat::Error> {
                    use crate::chatwindow::{Kind, Line, Out};
                    use mao_net::chat::Packet;
                    let mut chat = mao_net::chat::Chat::connect(server.as_str())?;
                    chat.login(own, &user, &password)?;
                    logged_in = true;
                    crate::lft::set_connected(true);
                    if again {
                        // (what was typed while there was no connection waits and goes out now, as the original's
                        // requests wait in ChatGUIModule_c's queue until the socket is open again [FUN_1008a2c1] and
                        // the chat library holds them until it has logged in [FUN_1016c84a → FUN_1017265d])
                        CHAT_LINES.lock().unwrap_or_else(|e| e.into_inner()).push(Line::new(Kind::System, "Connected to the chat server again."));
                    }
                    // The read waits a moment, so what the window sends goes out promptly.
                    chat.set_timeout(Duration::from_millis(200))?;
                    let mut names: BTreeMap<u32, String> = BTreeMap::new();
                    let mut ids: BTreeMap<String, u32> = BTreeMap::new();
                    let mut channels: BTreeMap<u32, (u8, String)> = BTreeMap::new();
                    // the private chat groups the character is in: the owner's id and the group's name (the owner's)
                    let mut private: BTreeMap<u32, String> = BTreeMap::new();
                    // each channel's flags (0x40: no voice lines)
                    let mut channel_flags: BTreeMap<u32, u32> = BTreeMap::new();
                    // tells waiting for the id of the character they go to: (lower-case name, text)
                    let mut waiting: Vec<(String, String)> = Vec::new();
                    // names of characters to put on the friends list once their id is known
                    let mut befriending: Vec<String> = Vec::new();
                    // (the private chat group's requests waiting for a name's id: the name, and the request)
                    let mut private_asked: Vec<(String, u8)> = Vec::new();
                    let mut name_request: Option<String> = None;
                    // names of characters a tell window is to open for once the chat server has said it knows them
                    let mut tell_asked: Vec<String> = Vec::new();
                    // the senders whose voice lines were heard lately
                    let mut voices = crate::voices::Limiter::default();
                    loop {
                        let packet = match chat.receive() {
                            Ok(p) => Some(p),
                            Err(mao_net::chat::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => None,
                            Err(e) => return Err(e),
                        };
                        if std::env::var_os("MAO_TRACE_CHAT").is_some()
                            && let Some(Packet::Name { id, name }) = &packet
                        {
                            eprintln!("chat name {name:?}: id {id:#x}");
                        }
                        // (a tell as it came, its markup and all)
                        if std::env::var_os("MAO_TRACE_CHAT").is_some()
                            && let Some(Packet::Tell { sender, text, blob }) = &packet
                        {
                            eprintln!("chat tell from {sender:#x}: {text:?} blob {blob:02x?}");
                        }
                        if std::env::var_os("MAO_TRACE_CHAT").is_some()
                            && let Some(p @ (Packet::System { .. } | Packet::SystemText { .. })) = &packet
                        {
                            eprintln!("chat {p:?}");
                        }
                        let line = match packet {
                            // (no character of that name: the answer's id is all ones. FUN_1008a2c1 says so with
                            // `ChatCmdFeedback_UnknownUser` and drops what waited for the name. A tell sent on to that id
                            // made the chat server close the connection.)
                            Some(Packet::Name { id: u32::MAX, name }) => {
                                let key = name.to_lowercase();
                                let asked = waiting.iter().any(|w| w.0 == key) || tell_asked.contains(&key) || befriending.contains(&key) || private_asked.iter().any(|w| w.0 == key);
                                private_asked.retain(|w| w.0 != key);
                                waiting.retain(|w| w.0 != key);
                                tell_asked.retain(|w| *w != key);
                                befriending.retain(|w| *w != key);
                                asked.then(|| Line::new(Kind::System, crate::gui::xml::ldb_named(10001, "ChatCmdFeedback_UnknownUser", "There is no character named %s.").replace("%s", &name)))
                            }
                            Some(Packet::Name { id, name }) => {
                                ids.insert(name.to_lowercase(), id);
                                names.insert(id, name.clone());
                                // (the tell window that waited for this name: `OpenTellWindow`, which lists the character
                                // among the recent ones, FUN_100a6487)
                                if tell_asked.contains(&name.to_lowercase()) {
                                    tell_asked.retain(|w| *w != name.to_lowercase());
                                    recent_message(&mut chat, id, &name)?;
                                    crate::chatgroups::open_tell(&name);
                                }
                                // the tells that were waiting for this name
                                let mut sent = Vec::new();
                                waiting.retain(|(who, text)| {
                                    if *who == name.to_lowercase() {
                                        sent.push(text.clone());
                                        false
                                    } else {
                                        true
                                    }
                                });
                                if !sent.is_empty() {
                                    recent_message(&mut chat, id, &name)?;
                                }
                                for text in sent {
                                    chat.send(&mao_net::chat::tell_packet(id, &text))?;
                                }
                                // (the private chat group's requests that waited for this name)
                                let mut requests = Vec::new();
                                private_asked.retain(|(who, what)| {
                                    if *who == name.to_lowercase() {
                                        requests.push(*what);
                                        false
                                    } else {
                                        true
                                    }
                                });
                                for what in requests {
                                    // (0: `/cc info`; 1: `/name`, whose new name waits beside)
                                    match what {
                                        0 => chat.send(&mao_net::chat::info_request_packet(id))?,
                                        1 => {
                                            if let Some(new_name) = name_request.take() {
                                                chat.send(&mao_net::chat::name_request_packet(id, &new_name))?;
                                            }
                                        }
                                        _ => chat.send(&mao_net::chat::private_request_packet(what, id))?,
                                    }
                                }
                                if befriending.contains(&name.to_lowercase()) {
                                    befriending.retain(|w| *w != name.to_lowercase());
                                    chat.send(&mao_net::chat::buddy_add_packet(id, false))?;
                                    let mut buddies = BUDDIES.lock().unwrap_or_else(|e| e.into_inner());
                                    buddies.1.entry(id).and_modify(|b| b.2 = false).or_insert((name.clone(), false, false));
                                    buddies.0 += 1;
                                }
                                // a friend whose name came after its status
                                let mut buddies = BUDDIES.lock().unwrap_or_else(|e| e.into_inner());
                                if let Some(entry) = buddies.1.get_mut(&id) {
                                    if entry.0 != name {
                                        entry.0 = name.clone();
                                        buddies.0 += 1;
                                    }
                                }
                                None
                            }
                            Some(Packet::Channel { kind, id, name, flags }) => {
                                channel_flags.insert(id, flags);
                                crate::chatgroups::note_channel(&name, kind, flags);
                                channels.insert(id, (kind, name));
                                None
                            }
                            // (a channel left: the team's when the team is)
                            Some(Packet::ChannelGone { id, .. }) => {
                                channel_flags.remove(&id);
                                if let Some((_, name)) = channels.remove(&id) {
                                    crate::chatgroups::forget(&name);
                                }
                                None
                            }
                            Some(Packet::Notice { name, text, blob }) => {
                                // (packed texts in it are unpacked first: `RemoteFormat::ParseString`, as the original's handler does)
                                let text = unpacked(text);
                                // (`HandleVicinityMessage` → FUN_1008cdb3: its voice line, if any)
                                crate::voices::vicinity_message(&mut voices, &name, &blob);
                                Some(Line::new(Kind::System, mao_net::chat::plain(&text)).with_markup("", &text))
                            }
                            // (an ignored sender is neither shown nor heard unless the records' flag has bit 0:
                            // `HandleVicinityMessage`; the records follow the blob's leading byte)
                            Some(Packet::Vicinity { sender, blob, .. }) if !crate::voices::heard(names.get(&sender).is_some_and(|n| crate::chatwindow::ignores(n)), blob.get(1..).unwrap_or(&[])) => None,
                            Some(Packet::Vicinity { sender, text, blob }) => {
                                let text = unpacked(text);
                                // (a sender whose name the chat library has not been told yet has the empty name its
                                // map gives [FUN_10014b93], and FUN_1009bc20 then writes no name and no ": ", only the text)
                                let who = names.get(&sender).cloned().unwrap_or_default();
                                crate::voices::vicinity_message(&mut voices, &who, &blob);
                                // (an ignored sender's line let through by the flag is not taken out by the window's
                                // own ignore test)
                                let from = Some(who.clone()).filter(|w| !crate::chatwindow::ignores(w));
                                if who.is_empty() {
                                    Some(Line { kind: Kind::Channel, text: mao_net::chat::plain(&text), from: None, markup: None, group: crate::chatgroups::VICINITY.to_string(), at: None }.with_markup("", &text))
                                } else {
                                    Some(Line { kind: Kind::Channel, text: format!("{who}: {}", mao_net::chat::plain(&text)), from, markup: None, group: crate::chatgroups::VICINITY.to_string(), at: None }.with_markup(&format!("{}: ", crate::chatwindow::name_link(&who)), &text))
                                }
                            }
                            // (`HandlePrivateMessage` shows only a tell whose blob begins with the kind 0, 2 or 6: one with
                            // an empty blob or of another kind makes nothing. Kind 2's script files, `/command assist` and
                            // `/command summon`, are not written here)
                            Some(Packet::Tell { blob, .. }) if !mao_net::chat::tell_is_shown(&blob) => None,
                            Some(Packet::Tell { sender, text, blob }) => {
                                let raw = unpacked(text);
                                let text = mao_net::chat::plain(&raw);
                                match names.get(&sender) {
                                    // (the automatic answer of a character that is away, `HandlePrivateMessage`'s kind
                                    // 6: FUN_100a681d with no name, so nothing in front of it, in that character's
                                    // tells; it is not answered and makes no tip)
                                    Some(who) if blob.first() == Some(&mao_net::chat::AWAY_REPLY) => Some(Line { kind: Kind::AwayReply, text, from: Some(who.clone()), markup: None, group: String::new(), at: None }.with_markup("", &raw)),
                                    Some(who) => {
                                        recent_message(&mut chat, sender, who)?;
                                        crate::tips::trigger("OnReceiveTellMessage", "");
                                        // (FUN_100a681d: the sender's name in brackets, a link)
                                        Some(Line { kind: Kind::Tell, text: format!("[{who}]: {text}"), from: Some(who.clone()), markup: None, group: String::new(), at: None }.with_markup(&format!("[{}]: ", crate::chatwindow::name_link(who)), &raw))
                                    }
                                    // the server's own notices (the players online) come the same way
                                    None => Some(Line::new(Kind::System, text).with_markup("", &raw)),
                                }
                            }
                            // (a voice line in a channel that allows none is dropped, line and all: `HandleGroupMessage`)
                            Some(Packet::Message { channel, blob, .. }) if channel_flags.get(&channel.1).is_some_and(|f| f & 0x40 != 0) && crate::voices::parse(&blob).0.is_some_and(|v| !v.line.is_empty()) => None,
                            // (`HandleGroupMessage`: an ignored sender likewise, by the blob's records)
                            Some(Packet::Message { sender, blob, .. }) if !crate::voices::heard(names.get(&sender).is_some_and(|n| crate::chatwindow::ignores(n)), &blob) => None,
                            Some(Packet::Message { channel, sender, text, blob }) => {
                                let text = unpacked(text);
                                // (a sender of id 0, or one whose name is not known yet, has an empty name [the chat
                                // library's S2C_GROUP_MESSAGE, FUN_1016d6f4 → FUN_10014b93], and FUN_1009bc20 writes the
                                // group and the text with no name)
                                let who = names.get(&sender).cloned().unwrap_or_default();
                                let place = channels.get(&channel.1).map(|c| c.1.clone()).unwrap_or_default();
                                // (its voice line, if it carries one: `HandleGroupMessage` → FUN_1008cdb3, by the group's kind)
                                let kind = channels.get(&channel.1).map_or(channel.0, |c| c.0);
                                crate::voices::group_message(&mut voices, &who, kind, &blob);
                                // (the client's own: a tower base taken starts the confetti in the winners' cities,
                                // `victory.rs`)
                                crate::victory::heard(kind, &who, &mao_net::chat::plain(&text));
                                if who.is_empty() {
                                    Some(Line { kind: Kind::Channel, text: format!("[{place}] {}", mao_net::chat::plain(&text)), from: None, markup: None, group: place.clone(), at: None }.with_markup(&format!("[{}] ", crate::chatwindow::group_link(&place)), &text))
                                } else {
                                    let from = Some(who.clone()).filter(|w| !crate::chatwindow::ignores(w));
                                    Some(Line { kind: Kind::Channel, text: format!("[{place}] {who}: {}", mao_net::chat::plain(&text)), from, markup: None, group: place.clone(), at: None }.with_markup(&format!("[{}] {}: ", crate::chatwindow::group_link(&place), crate::chatwindow::name_link(&who)), &text))
                                }
                            }
                            Some(Packet::Buddy { id, online, kind }) => {
                                let mut buddies = BUDDIES.lock().unwrap_or_else(|e| e.into_inner());
                                let name = names.get(&id).cloned().unwrap_or_else(|| format!("#{id}"));
                                let temporary = mao_net::chat::buddy_is_temporary(&kind);
                                if std::env::var_os("MAO_TRACE_CHAT").is_some() {
                                    eprintln!("buddy {id} online {online} kind {:?}", kind.as_bytes());
                                }
                                // (a friend who comes or goes only moves between the friend list's online and offline
                                // rows: the chat library's S2C_ADD_BUDDY [FUN_1016d6f4] updates its buddy list, and
                                // FriendListController_c [FUN_100a6581 → FUN_100a72c5] and FriendListView_c [FUN_100a8a4c]
                                // re-sort it; no line is written in the chat)
                                buddies.1.insert(id, (name, online, temporary));
                                buddies.0 += 1;
                                None
                            }
                            // (the server has taken a character off the list: the list drops it. The server's own line
                            // about it comes apart, as a numbered text.)
                            Some(Packet::BuddyRemoved { id }) => {
                                let mut buddies = BUDDIES.lock().unwrap_or_else(|e| e.into_inner());
                                if buddies.1.remove(&id).is_some() {
                                    buddies.0 += 1;
                                }
                                None
                            }
                            // Private chat groups (GUI.dll's chat library, FUN_1016d6f4): a group goes by its owner's name.
                            Some(Packet::PrivateInvite { owner }) => {
                                // (the inviter becomes one of the recent messages, whose row the invitation marks:
                                // FUN_100a6b54 → FUN_100a6487)
                                if let Some(name) = names.get(&owner).cloned() {
                                    recent_message(&mut chat, owner, &name)?;
                                }
                                crate::chatgroups::invite(owner, &names.get(&owner).cloned().unwrap_or_else(|| format!("#{owner}")));
                                None
                            }
                            Some(Packet::PrivateJoined { owner, character }) => {
                                let said = |key: &str, own_words: &str| crate::gui::xml::ldb_named(10001, key, own_words);
                                let group = private.entry(owner).or_insert_with(|| names.get(&owner).cloned().unwrap_or_else(|| format!("#{owner}"))).clone();
                                crate::chatgroups::note(&group, 0x0e);
                                if character == own {
                                    Some(Line::new(Kind::System, format!("{}{group}", said("YouJoinedPrivateChat", "You joined the private group "))))
                                } else {
                                    let who = names.get(&character).cloned().unwrap_or_else(|| format!("#{character}"));
                                    Some(Line::new(Kind::Channel, format!("[{group}] {who}{}", said("JoinedGroup", " joined the group."))).in_group(&group))
                                }
                            }
                            Some(Packet::PrivateParted { owner, character }) => {
                                let group = private.get(&owner).cloned().unwrap_or_else(|| names.get(&owner).cloned().unwrap_or_else(|| format!("#{owner}")));
                                let who = names.get(&character).cloned().unwrap_or_else(|| format!("#{character}"));
                                Some(Line::new(Kind::Channel, format!("[{group}] {who}{}", crate::gui::xml::ldb_named(10001, "LeftGroup", " left the group."))).in_group(&group))
                            }
                            Some(Packet::PrivateEnded { owner }) => private.remove(&owner).map(|group| {
                                crate::chatgroups::forget(&group);
                                Line::new(Kind::System, format!("{}{group}", crate::gui::xml::ldb_named(10001, "LeftPrivateGroup", "You left the private group ")))
                            }),
                            Some(Packet::PrivateRefused { character, .. }) => {
                                let who = names.get(&character).cloned().unwrap_or_else(|| format!("#{character}"));
                                Some(Line::new(Kind::System, format!("{who}{}", crate::gui::xml::ldb_named(10001, "DeclinedInvite", " declined the invitation."))))
                            }
                            Some(Packet::PrivateMessage { owner, sender, text, .. }) => {
                                let group = private.entry(owner).or_insert_with(|| names.get(&owner).cloned().unwrap_or_else(|| format!("#{owner}"))).clone();
                                crate::chatgroups::note(&group, 0x0e);
                                let who = names.get(&sender).cloned().unwrap_or_else(|| format!("{sender:x}"));
                                Some(Line { kind: Kind::Channel, text: format!("[{group}] {who}: {}", mao_net::chat::plain(&text)), from: Some(who.clone()), markup: None, group: group.clone(), at: None }.with_markup(&format!("[{group}] {}: ", crate::chatwindow::name_link(&who)), &text))
                            }
                            // (the server's own lines, `ChatGUIModule_c::HandleSystemMessage` 0x1008633c: one about a
                            // character and for no window goes among that character's tells with no name in front
                            // (FUN_100a681d with an empty name, as the answer of one who is away); any other is a
                            // system line. The window a line is for is not followed: it goes where system lines go.)
                            Some(Packet::System { text }) => Some(Line::new(Kind::System, mao_net::chat::plain(&text)).with_markup("", &text)),
                            Some(Packet::SystemText { character, window, message, fills }) => {
                                let get = |n: i32| crate::feedback::texts().and_then(|t| t.get(mao_net::chat::SYSTEM_TEXTS, n)).map(str::to_string);
                                match chat_system_text(&get, message, &fills) {
                                    Some(raw) => {
                                        let text = mao_net::chat::plain(&raw);
                                        match names.get(&character) {
                                            Some(who) if window == 0 && character != 0 => Some(Line { kind: Kind::AwayReply, text, from: Some(who.clone()), markup: None, group: String::new(), at: None }.with_markup("", &raw)),
                                            _ => Some(Line::new(Kind::System, text).with_markup("", &raw)),
                                        }
                                    }
                                    None => {
                                        eprintln!("chat: the server's line {message} is not in the game's texts ({fills:?})");
                                        None
                                    }
                                }
                            }
                            // (a character looking for a team, or the end of a search's list: the looking-for-team
                            // window's. The chat library keeps the name with the id as it does for any it is told
                            // [FUN_1016d6f4], so the tell window opens without asking for it.)
                            Some(Packet::LftResult { result, id, name, level, playfield, side, profession, description }) => {
                                if id != 0 && !name.is_empty() {
                                    ids.insert(name.to_lowercase(), id);
                                    names.insert(id, name.clone());
                                }
                                crate::lft::found(result, crate::lft::Candidate { id, name, level, playfield, side, profession, description });
                                None
                            }
                            Some(Packet::Other { kind, data }) => {
                                eprintln!("chat packet {kind}: {}", data.iter().map(|b| format!("{b:02x}")).collect::<String>());
                                None
                            }
                            _ => None,
                        };
                        // (every line shows, control characters and all, as the original's chat view takes what its
                        // parser read; the packets this client cannot read are `Other` and make no line)
                        if let Some(line) = line {
                            CHAT_LINES.lock().unwrap_or_else(|e| e.into_inner()).push(line);
                        }
                        // (the looking-for-team window's requests, as ChatGUIModule_c's queue sends them
                        // [FUN_1008a2c1: actions 10 and 11] and the window's Search does at once [FUN_100f0245])
                        for ask in crate::lft::take_asks() {
                            eprintln!("chat: looking for team {ask:?}");
                            chat.send(&match ask {
                                crate::lft::Ask::Mark { looking: true, description } => mao_net::chat::lft_on_packet(&description),
                                crate::lft::Ask::Mark { looking: false, .. } => mao_net::chat::lft_off_packet(),
                                crate::lft::Ask::Search { side, professions, location } => mao_net::chat::lft_query_packet(side, professions, location),
                            })?;
                        }
                        while let Ok(out) = out_rx.try_recv() {
                            match out {
                                Out::Tell { name, text } => match ids.get(&name.to_lowercase()) {
                                    Some(&id) => {
                                        recent_message(&mut chat, id, &name)?;
                                        chat.send(&mao_net::chat::tell_packet(id, &text))?
                                    }
                                    None => {
                                        waiting.push((name.to_lowercase(), text));
                                        chat.send(&mao_net::chat::lookup_packet(&name))?;
                                    }
                                },
                                // (FUN_10089940: a text over 0x400 long is dropped; the character's id is known,
                                // their tell has just come)
                                Out::AwayReply { name, text } => {
                                    if let Some(&id) = ids.get(&name.to_lowercase()).filter(|_| text.len() <= 0x400) {
                                        chat.send(&mao_net::chat::away_reply_packet(id, &text))?;
                                    }
                                }
                                Out::TellWindow { name } => match ids.get(&name.to_lowercase()).and_then(|id| Some((*id, names.get(id)?.clone()))) {
                                    Some((id, known)) => {
                                        recent_message(&mut chat, id, &known)?;
                                        crate::chatgroups::open_tell(&known);
                                    }
                                    None => {
                                        tell_asked.push(name.to_lowercase());
                                        chat.send(&mao_net::chat::lookup_packet(&name))?;
                                    }
                                },
                                Out::Camp | Out::Perf | Out::Pet(_) | Out::Tower(_) | Out::Duel(_) | Out::PetDuel(_) | Out::Server(_) | Out::FxScript(_) | Out::Quit | Out::Follow | Out::Window { .. } | Out::ToggleWindow { .. } | Out::Assist { .. } | Out::Waypoint { .. } | Out::SelectSelf | Out::SetOption { .. } | Out::DValue { .. } | Out::TextCommand { .. } | Out::OrgCommand { .. } | Out::RaidCommand { .. } | Out::RolePlay | Out::ViewDist(_) | Out::CharDist(_) => {}
                                Out::Befriend { name } => match ids.get(&name.to_lowercase()) {
                                    Some(&id) => {
                                        chat.send(&mao_net::chat::buddy_add_packet(id, false))?;
                                        let mut buddies = BUDDIES.lock().unwrap_or_else(|e| e.into_inner());
                                        buddies.1.entry(id).and_modify(|b| b.2 = false).or_insert((name, false, false));
                                        buddies.0 += 1;
                                    }
                                    None => {
                                        befriending.push(name.to_lowercase());
                                        chat.send(&mao_net::chat::lookup_packet(&name))?;
                                    }
                                },
                                Out::PrivateInvite { id } => chat.send(&mao_net::chat::private_invite_packet(id))?,
                                // (`/invite`, `/kick`, `/leave` by a name: done at once for a name already known, else
                                // when the server has said whose it is)
                                Out::PrivateByName { what, name } => match ids.get(&name.to_lowercase()).copied() {
                                    Some(id) => chat.send(&mao_net::chat::private_request_packet(what, id))?,
                                    None => {
                                        private_asked.push((name.to_lowercase(), what));
                                        chat.send(&mao_net::chat::lookup_packet(&name))?;
                                    }
                                },
                                // (`/cc`: the chat server's command, the chat window's number 0 as for the game's
                                // text commands; `/cc info <name>` waits for the name like the requests above)
                                Out::Cc { words } => {
                                    eprintln!("chat server command {words:?}");
                                    chat.send(&mao_net::chat::command_packet(&words, 0))?
                                }
                                Out::CcInfo { name } => {
                                    CHAT_LINES.lock().unwrap_or_else(|e| e.into_inner()).push(Line::new(Kind::System, format!("Asking the chat server about {name}.")));
                                    match ids.get(&name.to_lowercase()).copied() {
                                        Some(id) => chat.send(&mao_net::chat::info_request_packet(id))?,
                                        None => {
                                            private_asked.push((name.to_lowercase(), 0));
                                            chat.send(&mao_net::chat::lookup_packet(&name))?;
                                        }
                                    }
                                }
                                // (`/name`: a tell to the renaming character, whose id is asked for first; the
                                // original's line when it goes)
                                Out::NameRequest { name } => {
                                    eprintln!("name change request: {name:?}");
                                    CHAT_LINES.lock().unwrap_or_else(|e| e.into_inner()).push(Line::new(Kind::System, crate::gui::xml::ldb_named(10001, "ChatCmdFeedback_Name_SendingNameChangeRequest", "Sending the name change request.")));
                                    match ids.get(mao_net::chat::NAME_REQUEST).copied() {
                                        Some(id) => chat.send(&mao_net::chat::name_request_packet(id, &name))?,
                                        None => {
                                            name_request = Some(name);
                                            private_asked.push((mao_net::chat::NAME_REQUEST.to_string(), 1));
                                            chat.send(&mao_net::chat::lookup_packet(mao_net::chat::NAME_REQUEST))?;
                                        }
                                    }
                                }
                                // (a line typed in a window whose output group is a channel)
                                Out::PrivateJoin { owner } => chat.send(&mao_net::chat::private_join_packet(owner))?,
                                Out::PrivateDecline { owner } => chat.send(&mao_net::chat::private_leave_packet(owner))?,
                                Out::PrivateLeave { name } => {
                                    if let Some((&owner, _)) = private.iter().find(|(_, n)| n.eq_ignore_ascii_case(&name)) {
                                        chat.send(&mao_net::chat::private_leave_packet(owner))?;
                                    }
                                }
                                // (FUN_100852e8: one's own group, when it is there, is disbanded with packet 54 and the
                                // chat library's own "left" action for it [FUN_1016d66a]; the group goes from the
                                // windows either way [`ChatGUIModule_c::RemoveGroup`], with no line)
                                Out::PrivateDisband => {
                                    if let Some(group) = private.remove(&own) {
                                        chat.send(&mao_net::chat::private_disband_packet())?;
                                        crate::chatgroups::forget(&group);
                                    }
                                }
                                // (a line to a private group the character is in goes there)
                                Out::Channel { name, text } if private.values().any(|n| n.eq_ignore_ascii_case(&name)) => {
                                    if let Some((&owner, _)) = private.iter().find(|(_, n)| n.eq_ignore_ascii_case(&name)) {
                                        chat.send(&mao_net::chat::private_message_packet(owner, &text))?;
                                    }
                                }
                                Out::Channel { name, text } => match channels.iter().find(|(_, (_, n))| n.eq_ignore_ascii_case(&name)) {
                                    Some((&id, (kind, _))) => chat.send(&mao_net::chat::channel_packet(*kind, id, &text))?,
                                    None => CHAT_LINES.lock().unwrap_or_else(|e| e.into_inner()).push(Line::new(Kind::System, format!("Error: Chat group {name} is currently not available."))),
                                },
                                Out::Unfriend { id } => {
                                    chat.send(&mao_net::chat::buddy_remove_packet(id))?;
                                    let mut buddies = BUDDIES.lock().unwrap_or_else(|e| e.into_inner());
                                    buddies.1.remove(&id);
                                    buddies.0 += 1;
                                }
                                // `/voice` (FUN_100b88b1): its line and record, said in the chat window's selected group
                                // (FUN_1009a9bd): the vicinity, or a channel with the record as the message's blob
                                // (FUN_10085a42, FUN_1008a2c1), unless the channel's flags have 0x40
                                Out::Voice { line, channel } => match (crate::voices::command(&line), channel) {
                                    (Err(e), _) => CHAT_LINES.lock().unwrap_or_else(|e| e.into_inner()).push(Line::new(Kind::System, e)),
                                    (Ok((text, blob)), None) => speak(0, text, blob),
                                    (Ok((text, blob)), Some(name)) => match channels.iter().find(|(_, (_, n))| n.eq_ignore_ascii_case(&name)) {
                                        Some((id, _)) if channel_flags.get(id).is_some_and(|f| f & 0x40 != 0) => {
                                            CHAT_LINES.lock().unwrap_or_else(|e| e.into_inner()).push(Line::new(Kind::System, "Voice lines may not be used in the selected chat group."))
                                        }
                                        Some((&id, (kind, _))) => chat.send(&mao_net::chat::channel_packet_with_blob(*kind, id, &text, &blob))?,
                                        None => CHAT_LINES.lock().unwrap_or_else(|e| e.into_inner()).push(Line::new(Kind::System, format!("Error: Chat group {name} is currently not available."))),
                                    },
                                },
                                Out::Vicinity { kind, text } => speak(kind, text, Vec::new()),
                                Out::Social { .. } => {}
                            }
                        }
                    }
                })();
                crate::lft::set_connected(false);
                if let Err(e) = result {
                    eprintln!("chat: {e}");
                    CHAT_LINES.lock().unwrap_or_else(|e| e.into_inner()).push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, format!("The chat connection ended: {e}")));
                }
                failed = if logged_in { 0 } else { failed + 1 };
                if failed >= 5 {
                    CHAT_LINES.lock().unwrap_or_else(|e| e.into_inner()).push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, "The chat server cannot be reached: no more tries until the client is started again."));
                    break;
                }
                std::thread::sleep(Duration::from_secs(5 + 10 * u64::from(failed)));
                again = true;
                }
            });
        }
    }
}
