//! The play loop: what the game's connection thread does, pass after pass, from entering the world to leaving it.
//!
//! `live` sets the world up and starts the thread; `Play` is all the thread keeps between one pass and the next, and
//! `Play::pass` is one pass, its steps in their order. The steps themselves are in this module's files, by what they are
//! about.

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::ops::ControlFlow;
use std::sync::mpsc;

use mao_net::n3::movement;

use super::*;
use crate::viewer::Input;

mod ambience;
mod bags;
mod cast;
mod city;
mod commands;
mod hotbar;
mod indexes;
mod items;
mod mail;
mod missions;
mod others;
mod pickables;
mod presses;
mod received;
mod reports;
mod requests;
mod scripts;
mod shops;
mod shows;
mod sounds;
mod specials;
mod start;
mod steps;
mod targets;
mod travel;
mod update;
mod zoning;

pub(super) use start::Start;
use start::{backpack_line, ground_of};

/// (A message that came while one was handled waits in `Play::stash`: up to this many are handled in a row before the
/// frame's own work, so a busy area does not queue up behind it.)
const BURST: u32 = 200;

/// What the connection thread keeps from one pass of the play loop to the next.
pub(super) struct Play {
    connection: Connection,
    session_key: [u8; 8],
    state: World,
    /// The character played.
    own: u32,
    position: [f32; 3],
    heading: f32,
    /// What is selected.
    target: Option<u32>,
    /// The playfield the character is in.
    current: u32,
    game_dir: String,
    db: Arc<ResourceDatabase>,
    /// The playfields' textures, shared with the window.
    textures: crate::Textures,
    /// The icons and the gear's.
    gear_textures: crate::Textures,
    /// The effect templates: what a running nano program looks like.
    gfx: Option<mao_formats::gfx::Gfx>,
    characters: Option<Characters>,
    /// The names of the playfields.
    names: HashMap<u32, String>,
    /// Where the Whom-Pah booths lead.
    destinations: crate::whompah::Destinations,
    tx: mpsc::Sender<crate::viewer::Update>,
    from_window: FromWindow,
    /// The player's input as the window told it last.
    raw: Input,
    /// What waits to be told to the window with the next update.
    pending: Pending,
    seen: Seen,
    shown: Shown,
    cache: Cache,
    land: Land,
    rooms: Rooms,
    motion: Motion,
    reports: Reports,
    travel: Travel,
    mission: Missions,
    trade: Trade,
    bags: Bags,
    index: Index,
    sounds: Sounds,
    ambience: Ambience,
    scripts: Scripts,
    /// The map: fog of war revealed as the character walks (see `automap`).
    map: crate::automap::MapBuilder,
    /// (the ground tiles' blocks, kept from one playfield to the next: `automap::TileBlocks`)
    tile_blocks: crate::automap::TileBlocks,
    last_reveal: Instant,
    /// When the session began.
    clock: Instant,
    /// `MAO_TRACE=1`, or the settings' `[debug] log_messages`.
    tracing: bool,
    profile: bool,
    prof_iter: Instant,
    /// `MAO_FAKE_REDIRECT` has been done.
    fake_done: bool,
    /// A message that came while one was handled, and how many have been handled in a row: see `BURST`.
    stash: Option<frame::Frame>,
    burst: u32,
    last_tick: Instant,
    last_overlay: Instant,
    /// The view the last update's characters were made for: `sight.rs`.
    shown_for: Option<crate::sight::View>,
    last_report: Instant,
    /// Where the character stood and how it faced in the last update, and when.
    last_own: ([f32; 3], Instant),
    /// How fast the character rises, as the window was last told: `owntween::rise_pace`.
    own_rise: f32,
    last_own_heading: (f32, Instant),
    /// The booth the character stood at last, and when.
    near_booth: Option<(u32, [f32; 3], Instant)>,
    /// A teleport try under way: when it began (the original's `TeleportTrier_t`, 30 s before it gives up).
    teleport_try: Option<Instant>,
    own_death: OwnDeath,
    /// The heights the name tags stand over, kept steady: `nametag::steady_height`.
    tag_heights: HashMap<u32, f32>,
    /// Who has been drawn, and who still waits for its textures.
    newcomers: super::newcomers::Newcomers,
    /// Whether the scene the viewer has, or is about to get, holds a city's houses.
    houses_drawn: bool,
    backpack_logged: bool,
    /// The NPC talked to.
    chat_npc: Option<(u32, u32)>,
    /// Which worn items let their wearer fly, by template: looked up once each.
    flight_items: HashMap<u32, bool>,
    fly_traced: Instant,
    /// An item to wear or take off because it was "used": the move, made by the move's own code at the next turn.
    wear_by_use: VecDeque<(u32, u32)>,
    wear_gate: Instant,
    wear_verdict: Option<(u32, Instant)>,
    /// `MAO_MAILBOX=type,instance` (a mail terminal, 0xc773 and its serial) uses it 8 s into the session (or
    /// after the walk) and asks for the inbox; the answer is printed (raw when the schema can't read it).
    mailbox: Option<(u32, u32)>,
    mailbox_stage: (u8, Instant),
    /// When the inbox request is due.
    inbox_due: Option<Instant>,
    /// `MAO_AUTOPLAY=5:tab,6:follow,9:attack,...`: the keys pressed by themselves that many seconds in (for testing
    /// the fight live without a keyboard): tab, attack, use, follow (the target), stop (following), loot (all of the
    /// open container), camp, x (sit or stand), walk (the walk/run toggle).
    /// (read only in a build with the `test-hooks` feature: `test_hooks.rs`)
    autoplay: Vec<(f32, String)>,
    autoplay_clock: Instant,
    /// (`MAO_AUTOPLAY`'s jump: one press)
    autoplay_jump: bool,
    sitting: bool,
    /// How many things have been used: each use message carries its number.
    uses: u32,
    /// An attack sent and not yet answered: FUN_1006817d's +0x79.
    attack_sent: Option<Instant>,
    /// When the web pages' headers were last made.
    headers_made: Instant,
    /// The character's look as last written down for the character screen.
    saved_look: Option<crate::look::Look>,
}

/// What the window sends: each of its channels' ends here.
pub(super) struct FromWindow {
    pub(super) input: mpsc::Receiver<Input>,
    pub(super) mail: mpsc::Receiver<crate::mailbox::MailCommand>,
    pub(super) shop: mpsc::Receiver<crate::shop::ShopCommand>,
    pub(super) npc_chat: mpsc::Receiver<crate::npcchat::Command>,
    pub(super) mission_log: mpsc::Receiver<crate::missionlog::Command>,
}

/// What waits to be told to the window: taken by the next update (`update.rs`).
#[derive(Default)]
struct Pending {
    scene: Option<Model>,
    /// (a scene sent again with a city's houses in it: the camera stays where it is)
    keep_camera: bool,
    /// (the server set the character down elsewhere in its playfield: the viewer makes a new camera with the next update)
    camera: bool,
    /// The new playfield's waterfalls' feet, for the viewer's fall effects.
    falls: Option<Vec<[f32; 3]>>,
    statel_effects: Option<Vec<(mao_formats::attractors::Effect, crate::effects::Stand)>>,
    lamps: Option<Vec<mao_render::PointLight>>,
    interior: Option<Option<Arc<crate::interior::Interior>>>,
    rooms_shown: Option<Vec<bool>>,
    /// The booths' labels.
    labels: Option<Vec<([f32; 3], String)>>,
    location: Option<String>,
    map: Option<crate::automap::MapPatch>,
    /// Feedback lines for the chat window.
    messages: Vec<String>,
    gear: Option<Vec<crate::gear::GearItem>>,
    destinations: Option<mao_net::destinations::DestinationList>,
    teleport: Option<Vec<crate::teleport::Row>>,
    city: Option<Option<crate::cityterminal::Session>>,
    city_map: Option<crate::citymap::Data>,
    missions: Option<Vec<crate::mission::Offer>>,
    mission_status: Option<String>,
    mission_accepted: bool,
    /// The mission journal: the server's whole list when it sends one, and the missions it dropped.
    mission_log: Vec<crate::missionlog::Arrived>,
    missions_removed: Vec<(u32, u32)>,
    mail_count: Option<usize>,
    mail_entries: Option<Vec<mao_net::mail::Entry>>,
    mail_opened: Option<crate::mailbox::Opened>,
    mail_flags: Option<(u32, u32)>,
    /// The stock of a shop to show, and what changed in the open trade.
    shop: Option<crate::shop::ShopState>,
    shop_changes: Vec<crate::shop::Change>,
    /// The NPC chat: what the server said for the window.
    npc_chat: Vec<crate::npcchat::Event>,
}

/// The window's commands come as numbers that go up with every press (`Input`): the ones already done.
#[derive(Default)]
struct Seen {
    /// Tab and friends, attack, sit and use: `Input::commands`.
    commands: [u8; 7],
    walk_toggle: u8,
    /// The forward, back and sidestep keys, for the tip a seated character's movement key raises.
    move_keys: (bool, bool, i8),
    follow: u8,
    goto: u8,
    camp: u8,
    pick: u8,
    fire: u8,
    cast: u8,
    special: u8,
    social: u8,
    use_on: u8,
    aggdef: u8,
    market: u8,
    mission: u8,
    /// The friends' list's number.
    friends: u64,
    moved: u8,
    take: u8,
    put: u8,
    across: u8,
    delete: u8,
    drop: u8,
    combine: u8,
    join: u8,
    split: u8,
    bag_join: u8,
    bag_split: u8,
    bag_delete: u8,
    bag_use: u8,
    cancel: u8,
    grid: u8,
    signup: u8,
    city: u8,
    train_perk: u8,
    pet: u8,
    duel: u8,
    pet_duel: u8,
    select_id: u8,
    select_self: u8,
    inspect: u8,
    /// The other characters in fly mode the last pass saw: one new among them was switched to it, and makes the flash.
    others_flying: BTreeSet<u32>,
}

/// What was told last, so that only a change is told again.
#[derive(Default)]
struct Shown {
    /// The target NCU windows: whose nanos, and which.
    target_nanos: [Option<(u32, Vec<u32>)>; 2],
    pet_nanos: Vec<(u32, Vec<u32>)>,
    flying: bool,
    /// The server has been told that nothing is selected on entering.
    target: bool,
}

/// What the game's data says of the nano programs met, by program: read once each.
#[derive(Default)]
struct Cache {
    /// A program's tracer and what it does on landing.
    shots: HashMap<u32, (Option<mao_formats::gfx::Visual>, Option<mao_formats::gfx::Visual>)>,
    bursts: HashMap<u32, Option<mao_formats::gfx::Cast>>,
    auras: HashMap<u32, Option<mao_formats::gfx::Visual>>,
    /// The nanos' whole times.
    durations: HashMap<u32, u32>,
    polymorphs: HashMap<u32, Option<u32>>,
    vehicles: HashMap<u32, bool>,
}

/// The playfield: its ground, what stands in the way on it and where its ways out are.
pub(super) struct Land {
    pub(super) playfield: u32,
    pub(super) terrain: Option<Arc<mao_formats::terrain::Terrain>>,
    /// (shared with the viewer, for the camera's lines of sight where the playfield has no surfaces)
    pub(super) collision: Arc<mao_formats::collision::Collision>,
    pub(super) zones: Option<Arc<mao_formats::zones::Zones>>,
    pub(super) teleportals: Vec<mao_formats::surface::Teleportal>,
    pub(super) areas: Vec<mao_formats::areas::Area>,
    pub(super) base_environment: Option<[u8; 26]>,
    pub(super) booths: Vec<[f32; 3]>,
    pub(super) booth_signs: Vec<([f32; 3], crate::whompah::Sign)>,
}

/// The rooms of an interior: where the character is among them, which doors it may pass, which rooms are drawn.
#[derive(Default)]
struct Rooms {
    interior: Option<Arc<crate::interior::Interior>>,
    state: crate::interior::RoomState,
    /// The server put the character somewhere since the rooms were last looked at (`RoomState::placed`).
    placed: bool,
    shown: Vec<bool>,
}

/// How the character moves.
#[derive(Default)]
struct Motion {
    /// (the character as the original's steered vehicle: its velocity and the direction it was pushed in)
    velocity: [f32; 2],
    pushed: i8,
    /// The heading at the vehicle's last step: a turn since turns the velocity, `vehicle_turned`.
    stepped_heading: f32,
    /// The server's heights sit a little off the ground model's: walked is at the ground's height plus this, as seen
    /// where the character arrived.
    offset: f32,
    base: f32,
    rise: f32,
    vy: f32,
    airborne: bool,
    was_jumping: bool,
    /// The walking, turning and sidestepping the server was told last.
    moving: i8,
    turning: i8,
    strafing: i8,
    /// The side the mouse's steering has the character turning to: `mouse_turn`.
    mouse_side: i8,
    /// The vehicle's body, made anew on entering a playfield, and whether the character is in a jump.
    body: crate::vehicle::Body,
    body_reset: bool,
    jumping: bool,
    was_flying: bool,
}

/// The movement messages sent.
struct Reports {
    /// When the last one went out: for the next one's due time, and for the time it names.
    last: Instant,
    sent: Instant,
    /// The heading and the elevation the last one carried: `CheckMotionUpdate` reports a turn of more than 0.17 rad since.
    sent_heading: f32,
    sent_pitch: f32,
    /// (flying, the vehicle's elevation goes into the reports' rotation)
    pitch: f32,
    /// `MAO_OLD_REPORTS=1`.
    old: bool,
    /// Whether this pass has sent one, and whether one could not be sent.
    this_pass: bool,
    failed: bool,
    /// Where we told the server we were, the last minute: a report of ours echoed back is one of these.
    told: VecDeque<([f32; 3], Instant)>,
}

/// Walking by itself: after someone, or to a place.
struct Travel {
    following: Option<u32>,
    goto: Option<[f32; 2]>,
    /// Walking round obstacles: the best distance so far, when it last improved, the detour being tried
    /// (a turn away from the straight line, until when) and how many have been tried.
    best: f32,
    progress: Instant,
    detour: Option<(f32, Instant)>,
    detours: usize,
}

/// The mission terminal.
struct Missions {
    booth: Option<u32>,
    /// When missions were last asked for: the server's `Feedback` soon after, "too far away" and the like, is the answer.
    asked: Option<Instant>,
    /// `MAO_MISSION=type,instance[,scope[,difficulty]]` (decimal or 0x hex) asks that mission terminal
    /// for missions once the character has arrived (or 6 s into the session without a walk), and prints the offers.
    request: Option<(u32, u32, u8, [u8; 7])>,
    wait: Option<Instant>,
    used: bool,
}

/// The shop or the trade that is open.
struct Trade {
    booth: Option<(u32, u32)>,
    /// The server's `Open` for that shop has come: a Decline after it is this shop's, not the last one's.
    begun: bool,
    /// Where the character stood when the shop was opened: it is left [`SHOP_REACH`] from there.
    opened_at: Option<[f32; 3]>,
    /// The backpack places put into the open shop's trade: gone from the backpack when the trade completes. The server
    /// says nothing more of them: a sale's log has `AddItem` for each place, then `Complete`, then the shop opened anew.
    sold: Vec<u32>,
    rates: crate::shop::Rates,
    rows: Vec<crate::shop::Row>,
    /// The stock's items (low id, high id, quality).
    stock: Vec<(u32, u32, u32)>,
    /// After a trade completes the server wants the booth used again (as the original does) for the next one.
    reuse: Option<Instant>,
    /// The player a trade is open with, and each side's credits in it: kept until both sides' Complete has come.
    player: Option<u32>,
    cash: crate::shop::PlayerCash,
    /// The partner's items in the trade, by their slot in the partner's trade inventory: kept until their Complete
    /// (when they come) or the trade's end.
    their_items: crate::shop::TradeSlots<crate::shop::TheirItem>,
}

/// How far (over the ground) the character goes from where it opened a shop before the shop is left, in metres.
const SHOP_REACH: f32 = 8.0;

impl Trade {
    /// The shop is over: what was kept for it goes.
    fn leave_shop(&mut self) {
        self.booth = None;
        self.begun = false;
        self.opened_at = None;
        self.sold.clear();
        self.reuse = None;
    }

    /// The character at `position` has walked away from the open shop.
    fn out_of_reach(&self, position: [f32; 3]) -> bool {
        self.booth.is_some() && self.opened_at.is_some_and(|at| (at[0] - position[0]).hypot(at[2] - position[2]) > SHOP_REACH)
    }
}

/// The bag and bank rules (`bagrules.rs`, `bankrules.rs`).
struct Bags {
    /// The items still to be put away: inventory place, templates and quality, since when, and what for (`PUT_NEW`,
    /// `PUT_SORT`, `PUT_DEPOSIT`).
    queue: VecDeque<(u32, (u32, u32, u32), Instant, u8)>,
    /// The moves into a bag or the bank sent and not yet answered.
    moves: Vec<(u32, (u32, u32), Instant)>,
    /// The bags being looked into for it.
    opening: BTreeMap<(u32, u32), Instant>,
    /// What was said this round.
    said: BTreeSet<((u32, u32), u8)>,
    /// The facts read of each template.
    facts: HashMap<u32, Option<crate::bagrules::Facts>>,
    tick: Instant,
    /// The bags and the bank the window was last told of, and when.
    told_at: Instant,
    told: Vec<crate::bagrules::BagView>,
    bank_told: Option<usize>,
}

/// The item index (`itemindex.rs`).
struct Index {
    /// When the character's things were last looked at for it, and what they were.
    checked: Instant,
    signature: u64,
    names: HashMap<u32, String>,
    /// The bags still to be looked into for it, by inventory place, and when the last was used.
    scan: VecDeque<(u32, (u32, u32))>,
    scanned: Instant,
}

/// The characters' and the things' sounds.
struct Sounds {
    /// The notes' sounds: the controller's own (FUN_1004496c), the tiles' materials (N3's `n3TilemapController_t`, from
    /// 0xf4258:1) and the CRT `rand()` FUN_10045976 picks an event's variant with.
    generic: crate::sounds::Generic,
    materials: HashMap<u16, mao_formats::tilemap::TileMaterial>,
    rand: crate::audio::Rand,
    /// The mines' bleeps: the game clock's turns of a second and the mines' meshes' sphere words, by mesh.
    second_ticks: crate::hazards::SecondTicks,
    mine_spheres: std::cell::RefCell<HashMap<u32, Option<u32>>>,
}

/// The sound of the place.
struct Ambience {
    /// The district's music (FUN_100b72bf, once a second) and the playfield whose districts are loaded.
    districts: Option<(u32, Option<Arc<crate::sounds::DistrictMap>>)>,
    tick: Instant,
    /// The district and the weather at the character, for the environment's sounds (refreshed with the music).
    district: Option<u32>,
    weather: [f32; 14],
    /// The rain's lightning (its schedules made with the environment, at the first frame).
    lightning: Option<crate::ambience::Lightning>,
}

/// The effect scripts (`fxs`).
#[derive(Default)]
struct Scripts {
    playfield: Option<u32>,
    expansion: bool,
    /// Gamecode's `rand()` for the script events.
    rand: crate::audio::Rand,
    visuals: crate::fxs::visuals::Visuals,
    /// (the environment's own wind for the scripts' high wind: FUN_100becbe takes it before the frame's step)
    wind: crate::wind::Wind,
    /// The meshes' universal effects by mesh name, and the names' index to find the meshes by.
    mesh_effects: HashMap<String, Vec<i32>>,
    index: Option<mao_formats::instances::Instances>,
    /// The universal effects running: a number of its own, the object it goes with, the effect, and whether the
    /// viewer has been given it.
    universal: Vec<(u64, crate::fxs::Obj, i32, bool)>,
    universal_next: u64,
}

/// What the character's movement of one pass came to, for the steps after it.
#[derive(Clone, Copy)]
struct Step {
    /// The seconds since the last pass.
    dt: f32,
    /// Forward (1) or back (-1).
    walk: i8,
    /// The signed speed over the ground.
    speed: f32,
    /// The vehicle's nose up or down, flying.
    elevation: f32,
    /// The character jumped off in this pass.
    jumped: bool,
    /// The mouse's steering began, turned about or ended: the movement message that says so.
    mouse_message: Option<u8>,
}

impl Play {
    /// Pass after pass, until the connection ends or the window is gone.
    pub(super) fn run(mut self) {
        while self.pass().is_continue() {}
    }

    /// One pass: the messages that have come, what the player and the windows ask for, the character's step and the
    /// reports of it, and, some thirty times a second, the window told of it all.
    fn pass(&mut self) -> ControlFlow<()> {
        self.state.selected = self.target;
        self.prof_iter = crate::prof::lap("net-iteration", self.prof_iter);
        if self.receive()? {
            return ControlFlow::Continue(());
        }
        crate::prof::add("net-burst", Duration::from_micros(self.burst as u64));
        self.burst = 0;
        self.own_reports_echoed();
        self.set_down_within();
        self.zone()?;
        let mut keys = self.player_input();
        self.window_commands();
        self.typed_commands();
        self.selection_commands();
        self.autoplay();
        self.follow();
        self.go(&mut keys);
        self.camp(&keys);
        self.target_keys(&keys);
        self.city_houses();
        self.mail_commands();
        self.journal_commands();
        self.npc_chat_commands();
        self.shop_commands();
        self.inbox_due();
        self.look_into_bags();
        self.bag_rules();
        self.item_index();
        self.mission_window();
        self.mailbox_test();
        self.use_on_and_drop(&keys);
        self.special_action(&keys);
        self.social_action(&keys);
        self.slider_and_market(&keys);
        self.pick(&keys);
        self.duels_and_pets(&keys);
        self.grid_and_signup(&keys);
        self.city_window(&keys);
        self.cancel_nano(&keys);
        self.stacks_and_tradeskills(&keys);
        self.containers(&keys);
        self.move_items(&keys);
        self.cast(&keys);
        self.fire(&keys);
        self.mission_test();
        self.before_moving(&mut keys);
        let step = self.step(&mut keys);
        let due = self.report_due(&keys, &step);
        self.sound_frame(step.dt);
        self.effect_scripts(step.dt);
        self.ambience();
        self.send_reports(&keys, &step, due)?;
        self.others(&step);
        self.own_place(&keys, &step);
        self.reveal_map();
        // (the view gone past what the last update was made for: not left to wait for its turn)
        let uncovered = matches!((&self.shown_for, &keys.view), (Some(then), Some(now)) if !then.covers(now));
        if self.last_overlay.elapsed() >= Duration::from_millis(if uncovered { 10 } else { 33 }) {
            self.tell_window(&keys, &step)?;
        }
        ControlFlow::Continue(())
    }
}

/// The height of the ground at a place.
fn ground(terrain: &Option<Arc<mao_formats::terrain::Terrain>>, p: [f32; 3]) -> f32 {
    terrain.as_ref().map_or(0.0, |t| t.height_at(p[0], p[2], t.height_scale))
}

/// The server's heights sit a little off the ground model's: how much, where it has put the character.
// (not where the character arrives swimming: its height is the water's then, not the ground's)
fn ground_offset(terrain: &Option<Arc<mao_formats::terrain::Terrain>>, p: [f32; 3]) -> f32 {
    let g = ground(terrain, p);
    let wet = crate::liquid::current().and_then(|l| l.at(p)).is_some_and(|l| p[1] < l.height + SWIM_ABOVE && l.height - g > SWIM_DEPTH);
    if wet { 0.0 } else { p[1] - g }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A shop is left eight metres from where it was opened, whatever the height, and nothing is left without one.
    #[test]
    fn a_shop_is_left_by_walking_away() {
        let mut t = Trade { booth: Some((0xc75b, 1)), begun: true, opened_at: Some([100.0, 6.0, 50.0]), sold: vec![0x40], rates: crate::shop::Rates { buy: 0, sell: 0, kind: 0 }, rows: Vec::new(), stock: Vec::new(), reuse: Some(Instant::now()), player: None, cash: crate::shop::PlayerCash::default(), their_items: Default::default() };
        assert!(!t.out_of_reach([100.0, 6.0, 50.0]) && !t.out_of_reach([105.0, 40.0, 55.0]));
        assert!(t.out_of_reach([106.0, 6.0, 56.0]));
        t.leave_shop();
        assert!(!t.out_of_reach([900.0, 6.0, 900.0]));
        assert!(t.booth.is_none() && !t.begun && t.sold.is_empty() && t.reuse.is_none());
    }
}
