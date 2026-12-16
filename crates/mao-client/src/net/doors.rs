//! The doors: their announcements and their states.
//!
//! `World::add` hands every message to `add_doors`; each method here takes the one it is for and leaves the rest.

use super::*;

impl World {
    pub(super) fn add_doors(&mut self, m: &Message) {
        self.door_state_logged(m);
        self.door_seen(m);
        self.door_state_told(m);
        self.door_announced(m);
    }

    /// `MAO_TRACE`: the doors' states as they come.
    fn door_state_logged(&mut self, m: &Message) {
        if m.kind == DOOR_STATUS && std::env::var("MAO_TRACE").is_ok_and(|v| v == "1") {
            eprintln!("door status {:x}:{:x}: {}", m.identity.0, m.identity.1, m.data.iter().map(|b| format!("{b:02x}")).collect::<String>());
        }
    }

    /// A door seen for the first time.
    fn door_seen(&mut self, m: &Message) {
        if m.kind == DOOR_STATUS && m.identity.0 == DOOR_TYPE && self.door_ids.insert(m.identity.1) {
            self.register_doors();
        }
    }

    /// A door's state (`DoorStatusUpdate`).
    fn door_state_told(&mut self, m: &Message) {
        if m.kind == DOOR_STATUS && m.identity.0 == DOOR_TYPE
            && let Some(open) = door_open(&m.data)
        {
            // (logged: a door that keeps opening and closing is this message or our own uses; see `door_used`)
            let lock = door_lock(&m.data);
            eprintln!("door {:#x} ({:?}) {} by the server{}", m.identity.1, self.door_number(m.identity.1), if open { "opened" } else { "closed" }, match lock {
                Some((true, key)) => format!(", locked, key {key:#x}"),
                _ => String::new(),
            });
            self.door_status(m.identity.1, open, door_stays(&m.data));
            // (and whether it is locked from now on, with its key: FUN_100a015a)
            if let (Some((locked, key)), Some(n)) = (lock, self.door_number(m.identity.1)) {
                if locked {
                    self.approach_doors.remove(&n);
                } else {
                    self.approach_doors.insert(n);
                }
                self.door_stats.entry(n).or_default().key = key;
            }
        }
    }

    /// `DoorFullUpdate` (`365a5071`): a door the playfield's table does not have (a generated mission's), announced with its
    /// place. Its `DoorFullUpdateIIR_t` (read by FUN_1009ff81 after the `SimpleItemFullUpdateIIR_t` part, made a dynel by
    /// FUN_1009fff9) starts as a simple item's does: a byte, the version (0x0b), the owner (none: type and instance 0), then
    /// the position and the rotation, then the playfield, the `f424f` state machine, a word, a short and the stats (`x3f1`
    /// count, then stat and value pairs). The door becomes a usable object there, named as the others are, and is drawn by
    /// its template's model (`StaticInstance`, stat 23, whose `Mesh` is stat 12) turned by its rotation, as the announced
    /// terminals are.
    fn door_announced(&mut self, m: &Message) {
        if m.kind == DOOR_FULL_UPDATE && m.identity.0 == DOOR_TYPE && m.data.len() >= 41 && m.data[1..13] == [0, 0, 0, 0x0b, 0, 0, 0, 0, 0, 0, 0, 0] {
            let f = |at: usize| f32::from_be_bytes(m.data[at..at + 4].try_into().unwrap());
            let at = [f(13), f(17), f(21)];
            self.objects.insert(m.identity.1, at);
            self.names.entry(m.identity.1).or_insert_with(|| ("Door".to_string(), false));
            self.door_ids.insert(m.identity.1);
            let word = |at: usize| m.data.get(at..at + 4).map(|b| u32::from_be_bytes(b.try_into().unwrap()));
            let count = word(55).and_then(|n| usize::try_from(n / 0x3f1).ok()?.checked_sub(1)).unwrap_or(0).min(64);
            let stat = |key: u32| (0..count).map(|i| 59 + 8 * i).find(|&p| word(p) == Some(key)).and_then(|p| word(p + 4));
            // The door takes a number like the table's doors (its place in the run of ids), so the server's status messages, a
            // use of our own and the swing animation find it. (Its stat 0's bit 0x80 is "open", and `DoorFullUpdateIIR_t`'s apply
            // FUN_1009fff9 opens the new door by it; with nobody at it, its next frame shuts it again.)
            if let Some(n) = self.door_number(m.identity.1) {
                self.door_slots.insert(n, (m.identity.1, at));
                // (what the locked door's question reads of it)
                self.door_stats.insert(n, crate::DoorStats { flags: stat(259).unwrap_or(0), exit: stat(189).unwrap_or(0), key: stat(195).unwrap_or(0), building: stat(188).unwrap_or(0) });
                // (and whether it opens at a touch: not when its flags say it is locked, `approach_doors`)
                match stat(0) {
                    Some(flags) if crate::door_locked(flags) => {
                        self.approach_doors.remove(&n);
                    }
                    Some(_) => {
                        self.approach_doors.insert(n);
                    }
                    None => {}
                }
            }
            let template = stat(23).filter(|&t| t > 0);
            if let Some(template) = template {
                self.door_templates.insert(m.identity.1, template);
                if let (Some(n), Some(db)) = (self.door_number(m.identity.1), ITEM_DB.get()) {
                    self.door_sounds.insert(n, door_sound_pair(db, template));
                }
                if let Some(mesh) = template_stat(template, 12).filter(|&mesh| mesh > 0) {
                    if let (Some(n), Some(sphere)) = (self.door_number(m.identity.1), door_sphere(mesh as u32)) {
                        self.door_spheres.insert(n, sphere);
                    }
                    let rotation = [f(25), f(29), f(33), f(37)];
                    let rotation = if rotation == [0.0; 4] { [0.0, 0.0, 0.0, 1.0] } else { rotation };
                    self.props.insert(m.identity.1, (mesh as u32, at, rotation));
                    // (the announced door has its own model: the table's prop for the same door is not drawn as well)
                    if let Some(n) = self.door_number(m.identity.1) {
                        let table: Vec<u32> = self.door_props.iter().filter(|(_, d)| **d == n).map(|(k, _)| *k).collect();
                        for key in table {
                            self.props.remove(&key);
                            self.door_props.remove(&key);
                        }
                    }
                }
            }
        }
    }
}
