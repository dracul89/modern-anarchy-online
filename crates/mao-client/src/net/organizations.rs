//! The research, the raid and the organization.
//!
//! `World::add` hands every message to `add_organizations`; each method here takes the one it is for and leaves the rest.

use super::*;

impl World {
    pub(super) fn add_organizations(&mut self, m: &Message) {
        self.research_lines(m);
        self.research_progress(m);
        self.research_logged(m);
        self.raid_answered(m);
        self.organization_told(m);
        self.organization_asks(m);
        self.organization_benefit(m);
    }

    /// The research window's data (`research.rs`): the global research lines (`ResearchUpdate`) and the personal research
    /// progress (`435f7023`, FUN_10063e88: what is left, and the goal as stat 265).
    fn research_lines(&mut self, m: &Message) {
        if m.kind == 0x253d0240
            && let Some(lines) = crate::research::parse_update(&m.data)
        {
            crate::research::set_global(lines);
        }
    }

    /// The personal research's progress (`435f7023`, FUN_10063e88: what is left, and the goal as stat 265).
    fn research_progress(&mut self, m: &Message) {
        if m.kind == 0x435f7023
            && m.identity.1 == self.own
            && let Some((id, goal, left)) = crate::research::parse_progress(&m.data)
        {
            if self.stats.insert(265, goal as i64) != Some(goal as i64) {
                self.stats_changed = true;
            }
            crate::research::set_personal(id, left);
        }
    }

    /// `MAO_STATS`: the research lines that are not 0.
    fn research_logged(&mut self, m: &Message) {
        if m.kind == 0x253d0240 && std::env::var_os("MAO_STATS").is_some() {
            if let Ok(p) = mao_net::schema::Schema::global().parse_n3(m.kind, &m.data) {
                if let Some(mao_net::schema::Value::List(lines)) = p.value.get("ResearchLine") {
                    let nonzero: Vec<_> = lines.iter().filter_map(|l| Some((l.get("ResearchId")?.as_int()?, l.get("Unknown1")?.as_int()?, l.get("Unknown2")?.as_int()?, l.get("Unknown3")?.as_int()?))).filter(|l| l.1 != 0 || l.2 != 0 || l.3 != 0).collect();
                    eprintln!("research update from {:x}:{:x}: {} lines, non-zero {nonzero:?}", m.identity.0, m.identity.1, lines.len());
                }
            }
        }
    }

    /// The raid's answers (`RaidIIR_c`, Gamecode FUN_100a40c0), for one's own character: the raid made of the team
    /// (the game's line; the raid window's six teams are not kept here), and the lock list `/raid locks` asked
    /// for, said in the chat (FUN_100430c2 with the server's time now).
    fn raid_answered(&mut self, m: &Message) {
        if m.kind == n3::RAID_ANSWER && m.identity.1 == self.own {
            let lines = match n3::raid_answer(&m.data) {
                Some(n3::RaidAnswer::Created) => {
                    // (FUN_100a40c0: the own team is the raid's first, place 0)
                    crate::team::with(|t| t.set_place(Some(0)));
                    vec![crate::feedback::plain("Feedback_RaidCreated")]
                }
                Some(n3::RaidAnswer::Locks(locks)) => crate::raidcommands::lock_lines(&locks, crate::gametime::server_now(), |id| PLAYFIELD_NAMES.get().and_then(|n| n.get(&id)).cloned()),
                None => Vec::new(),
            };
            for line in lines {
                self.game_lines.push(crate::chatwindow::Line::new(crate::chatwindow::Kind::System, line));
            }
        }
    }

    /// The answers to `/org info` and `/org contract` (`OrgServer` types 2 and 1, Gamecode FUN_10126f5a): the info is a
    /// page of the info view, the contract a container of the organization's identity.
    fn organization_told(&mut self, m: &Message) {
        if m.kind == 0x64582a07 && m.identity.1 == self.own {
            if let Some(info) = n3::org_info(&m.data) {
                if std::env::var_os("MAO_COMBAT_LOG").is_some() {
                    eprintln!("organization info: {:?}, {} areas, a page of {} characters", info.name, info.areas.len(), org_info_page(&info).len());
                    for area in &info.areas {
                        eprintln!("  area: playfield {} ({:?}), {:?}, level {}, type {} ({})", area.playfield, PLAYFIELD_NAMES.get().and_then(|n| n.get(&area.playfield)), area.name, area.level, area.kind, roman(area.kind));
                    }
                }
                self.info_urls.push(format!("text://{}", org_info_page(&info)));
            }
            if let Some((organization, entries)) = n3::org_contract(&m.data) {
                if std::env::var_os("MAO_COMBAT_LOG").is_some() {
                    eprintln!("organization contract: ({:#x}, {:#x}) with {} items {:?}", organization.0, organization.1, entries.len(), entries.iter().map(|e| (e.slot, e.low_id, e.high_id, e.quality)).collect::<Vec<_>>());
                }
                self.open_loot(Loot { identity: organization, handle: 0, entries });
                self.loot_changed = true;
            }
        }
    }

    /// The organization's questions (`OrgServer` types 5, 7, 8 and 9): boxes of the interface, `orgboxes`.
    fn organization_asks(&mut self, m: &Message) {
        if m.kind == 0x64582a07
            && m.identity.1 == self.own
            && let Some(asked) = n3::org_ask(&m.data)
        {
            eprintln!("organization question from the server: {asked:?}");
            if let Some(question) = crate::orgboxes::from_server(asked, |id| self.names.get(&id).map(|n| n.0.clone())) {
                crate::orgboxes::ask(question);
            }
        }
    }

    /// An organization benefit: type 6, then (after the organization's identity) a quality and a low and high item template.
    fn organization_benefit(&mut self, m: &Message) {
        if m.kind == 0x64582a07 && m.identity.1 == self.own && m.data.len() >= 31 && m.data[..2] == [0, 6] {
            let word = |at: usize| u32::from_be_bytes(m.data[at..at + 4].try_into().unwrap());
            let entry = inventory::Entry { slot: 33, flags: 1, count: 1, container: (0, 0), low_id: word(22), high_id: word(26), quality: word(18), extra: 0 };
            if !self.org_benefits.iter().any(|e| e.low_id == entry.low_id && e.high_id == entry.high_id && e.quality == entry.quality) {
                self.org_benefits.push(entry);
                self.mods_dirty = true;
            }
        }
    }
}
