//! The beginning of the play loop: what it starts with.

use super::*;

/// What `live` has loaded and connected when the connection thread starts.
pub(in crate::net) struct Start {
    pub(in crate::net) connection: Connection,
    pub(in crate::net) session_key: [u8; 8],
    pub(in crate::net) state: World,
    pub(in crate::net) game_dir: String,
    pub(in crate::net) db: Arc<ResourceDatabase>,
    pub(in crate::net) textures: crate::Textures,
    pub(in crate::net) gear_textures: crate::Textures,
    pub(in crate::net) characters: Option<Characters>,
    pub(in crate::net) land: Land,
    pub(in crate::net) interior: Option<Arc<crate::interior::Interior>>,
    pub(in crate::net) falls: Vec<[f32; 3]>,
    pub(in crate::net) statel_effects: Vec<(mao_formats::attractors::Effect, crate::effects::Stand)>,
    pub(in crate::net) lamps: Vec<mao_render::PointLight>,
    pub(in crate::net) names: HashMap<u32, String>,
    pub(in crate::net) destinations: crate::whompah::Destinations,
    pub(in crate::net) position: [f32; 3],
    pub(in crate::net) heading: f32,
    pub(in crate::net) tx: mpsc::Sender<crate::viewer::Update>,
    pub(in crate::net) from_window: FromWindow,
}

/// Numbers with commas between them, decimal or 0x hex (the `MAO_MAILBOX` and `MAO_MISSION` settings).
fn numbers(text: &str) -> Vec<u32> {
    text.split(',')
        .filter_map(|v| {
            let v = v.trim();
            v.strip_prefix("0x").map_or_else(|| v.parse().ok(), |h| u32::from_str_radix(h, 16).ok())
        })
        .collect()
}

/// The backpack as the login gave it, for the log: place, item, quality, count and the flags; a loot of 2026-11-15
/// found the client's list one entry longer than the server's.
pub(super) fn backpack_line(entries: &[inventory::Entry]) {
    eprintln!("items: at entry {} in all, the backpack: {:?}", entries.len(), entries.iter().filter(|e| e.slot >= inventory::BACKPACK_FIRST).map(|e| (e.slot, e.low_id, e.quality, e.count, e.flags)).collect::<Vec<_>>());
}

/// The playfield's map picture: the ground's tile textures from above, `automap::ground_picture`.
pub(super) fn ground_of(gear_textures: &crate::Textures, tile_blocks: &crate::automap::TileBlocks, terrain: Option<&mao_formats::terrain::Terrain>) -> Option<crate::automap::Ground> {
    let began = Instant::now();
    let ground = terrain.map(|t| crate::automap::ground_picture_with(t, |instance| gear_textures.get(0xf6966, instance).map(|t| (t.width as usize, t.height as usize, t.rgba)), tile_blocks));
    if let (Some(g), true) = (&ground, std::env::var_os("MAO_PROFILE").is_some()) {
        eprintln!("profile: the map's ground picture, {} by {}, took {:.0} ms", g.size[0], g.size[1], began.elapsed().as_secs_f32() * 1000.0);
    }
    ground
}

impl Play {
    pub(in crate::net) fn new(start: Start) -> Play {
        let Start { connection, session_key, mut state, game_dir, db, textures, gear_textures, characters, land, interior, falls, statel_effects, lamps, names, destinations, position, heading, tx, from_window } = start;
        let own = state.own;
        let clock = Instant::now();
        // (`MAO_TRACE=1`, or the settings' `[debug] log_messages`: the first run with the setting had no message in its log,
        // so the game reads the setting itself and says which it found)
        let tracing = std::env::var("MAO_TRACE").is_ok_and(|v| v == "1") || crate::settings::Settings::load().log_messages;
        eprintln!("message log: {} (settings {})", if tracing { "on" } else { "off" }, crate::settings::Settings::path().display());
        crate::settings::LOG_MESSAGES.store(tracing, std::sync::atomic::Ordering::Relaxed);
        // (the playfield message of the login names the playfield already drawn, as a rule, and is done with. Inside an
        // owned building it does not: the character list's playfield is the building's own number, which has nothing to
        // draw, and the message names the template playfield to draw, `Message::owned_building`. Such a message is kept
        // for the loop, which zones into it: logged in inside the org headquarters the user stood in an empty
        // world, "playfield 3637254: collision 0 triangles", 2026-11-15.)
        if state.arrival.is_some_and(|a| a.0 == land.playfield) {
            state.arrival = None;
        }
        let first_inventory = state.inventory.take();
        if let Some(entries) = &first_inventory {
            state.worn = entries.clone();
            backpack_line(entries);
            if std::env::var_os("MAO_COMBAT_LOG").is_some() {
                for e in entries.iter().filter(|e| e.slot >= inventory::BACKPACK_FIRST) {
                    eprintln!("combat: inventory place {:#x}: {:x} {}", e.slot, e.low_id, template_name(e.low_id).unwrap_or_default());
                }
            }
            state.mods_dirty = true;
        }
        state.refresh_mods(&db);
        let pending = Pending {
            // (the booths' labels and the playfield's name for the screen)
            interior: Some(interior.clone()),
            labels: Some(booth_labels(land.playfield, &land.booths, &land.booth_signs, &destinations, &names)),
            location: names.get(&land.playfield).cloned(),
            falls: Some(falls),
            statel_effects: Some(statel_effects),
            lamps: Some(lamps),
            destinations: state.destinations.take(),
            gear: first_inventory.as_ref().map(|e| crate::gear::from_entries(&db, &gear_textures, e, state.stats.get(&0x36).copied().unwrap_or(1))),
            ..Pending::default()
        };
        let sounds = Sounds {
            generic: crate::sounds::Generic::default(),
            materials: db.get(mao_formats::resource::Id { kind: mao_formats::tilemap::TILE_MATERIALS, instance: 1 }).ok().flatten().and_then(|o| mao_formats::tilemap::tile_materials(&o)).unwrap_or_default(),
            rand: crate::audio::Rand::default(),
            second_ticks: crate::hazards::SecondTicks::default(),
            mine_spheres: Default::default(),
        };
        let gfx = mao_formats::files::read(Path::new(&game_dir).join("Setupf").join("gfxtweak.bin")).ok().and_then(|d| mao_formats::gfx::Gfx::parse(&d).ok());
        // (the lightning's splash, gfx 0x859b)
        crate::lightning::set_splash(gfx.as_ref().and_then(|g| mao_formats::gfx::Splash::read(g.get(0x859b)?)));
        let tile_blocks = crate::automap::TileBlocks::default();
        let map = crate::automap::MapBuilder::new(land.terrain.as_deref(), position, land.playfield).with_ground(ground_of(&gear_textures, &tile_blocks, land.terrain.as_deref()));
        let motion = Motion { offset: ground_offset(&land.terrain, position), base: position[1], ..Motion::default() };
        let scripts = Scripts { index: db.get(mao_formats::resource::Id { kind: 0xf424a, instance: 1 }).ok().flatten().and_then(|o| mao_formats::instances::Instances::parse(&o).ok()), ..Scripts::default() };
        let now = Instant::now();
        Play {
            connection,
            session_key,
            own,
            position,
            heading,
            target: None,
            current: land.playfield,
            game_dir,
            db,
            textures,
            gear_textures,
            gfx,
            characters,
            names,
            destinations,
            tx,
            from_window,
            raw: Input::default(),
            pending,
            seen: Seen { friends: u64::MAX, ..Seen::default() },
            shown: Shown::default(),
            cache: Cache::default(),
            rooms: Rooms { interior, ..Rooms::default() },
            motion,
            reports: Reports { last: now, sent: now, sent_heading: 0.0, sent_pitch: 0.0, pitch: 0.0, old: std::env::var_os("MAO_OLD_REPORTS").is_some(), this_pass: false, failed: false, told: VecDeque::new() },
            travel: Travel::new(),
            mission: Missions { booth: None, asked: None, request: mission_request(), wait: None, used: false },
            trade: Trade { booth: None, begun: false, opened_at: None, sold: Vec::new(), rates: crate::shop::Rates { buy: 0, sell: 0, kind: 0 }, rows: Vec::new(), stock: Vec::new(), reuse: None, player: None, cash: crate::shop::PlayerCash::default(), their_items: Default::default() },
            bags: Bags {
                queue: VecDeque::new(),
                moves: Vec::new(),
                opening: BTreeMap::new(),
                said: BTreeSet::new(),
                facts: HashMap::new(),
                tick: now,
                told_at: now - Duration::from_secs(5),
                told: Vec::new(),
                bank_told: None,
            },
            index: Index { checked: now, signature: 0, names: HashMap::new(), scan: VecDeque::new(), scanned: now },
            sounds,
            ambience: Ambience { districts: None, tick: now, district: None, weather: [0.0; 14], lightning: None },
            scripts,
            map,
            tile_blocks,
            last_reveal: now - Duration::from_secs(1),
            clock,
            tracing,
            profile: std::env::var_os("MAO_PROFILE").is_some(),
            prof_iter: now,
            fake_done: false,
            stash: None,
            burst: 0,
            last_tick: now,
            last_overlay: now - Duration::from_secs(1),
            shown_for: None,
            last_report: now,
            last_own: (position, now),
            own_rise: 0.0,
            last_own_heading: (0.0, now),
            near_booth: None,
            teleport_try: None,
            own_death: OwnDeath::default(),
            tag_heights: HashMap::new(),
            newcomers: Default::default(),
            houses_drawn: false,
            backpack_logged: first_inventory.is_some(),
            chat_npc: None,
            flight_items: HashMap::new(),
            fly_traced: now,
            wear_by_use: VecDeque::new(),
            wear_gate: now - Duration::from_secs(5),
            wear_verdict: None,
            mailbox: std::env::var("MAO_MAILBOX").ok().and_then(|t| {
                let n = numbers(&t);
                Some((*n.first()?, *n.get(1)?))
            }),
            mailbox_stage: (0, now),
            inbox_due: None,
            autoplay: crate::test_hooks::var("MAO_AUTOPLAY").map_or_else(Vec::new, |v| v.split(',').filter_map(|s| s.split_once(':').and_then(|(t, c)| Some((t.trim().parse().ok()?, c.trim().to_string())))).collect()),
            autoplay_clock: now,
            autoplay_jump: false,
            sitting: false,
            uses: 0,
            attack_sent: None,
            headers_made: now - Duration::from_secs(60),
            saved_look: None,
            state,
            land,
        }
    }
}

/// `MAO_MISSION`: the terminal's type and instance, the scope, and up to seven sliders (the captured values by default).
fn mission_request() -> Option<(u32, u32, u8, [u8; 7])> {
    let n = numbers(&std::env::var("MAO_MISSION").ok()?);
    let mut sliders = [2u8, 20, 161, 30, 184, 28, 0];
    for (i, v) in n.iter().skip(3).take(7).enumerate() {
        sliders[i] = *v as u8;
    }
    Some((*n.first()?, *n.get(1)?, n.get(2).copied().unwrap_or(5) as u8, sliders))
}

impl Travel {
    /// `MAO_GOTO=x,z` starts a walk as the Whom-Pah window's Go button does (for testing without a click).
    fn new() -> Travel {
        let goto = std::env::var("MAO_GOTO").ok().and_then(|t| <[f32; 2]>::try_from(t.split(',').filter_map(|n| n.trim().parse::<f32>().ok()).collect::<Vec<_>>()).ok());
        Travel { following: None, goto, best: f32::MAX, progress: Instant::now(), detour: None, detours: 0 }
    }
}
