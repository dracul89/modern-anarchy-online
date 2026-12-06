//! The rooms of an instanced interior (a shop): the playfield definition object (type `0xf4241`) of such a playfield lists
//! rectangles of its tile-map (`0xf4249`, a `GNDA` map holding a dungeon's rooms side by side), each placed in the world by a
//! centre position and a turn. Derived from `RDBPlayfield_t::ReadBlob` and `n3Room_t`'s reader (FUN_10012803) in `N3.dll`.
//!
//! # The playfield object
//! After the 12-byte object head, little-endian: a version (10), the playfield's number, a 32-byte name, the tile-map's
//! instance, a word (10), the room count, then (version > 8) five words and 24 bytes that are skipped. When the tile-map's
//! instance differs from the playfield's number, `count` rooms follow (otherwise zones, the layout of an outdoor playfield).
//!
//! # A room
//! A flags byte (bits 0-1: the turn in quarter turns, bit 7: a 32-byte name follows the links), a byte (5), the rectangle
//! of tile-map cells `x0 y0 x1 y1` (`u16`, the far edge excluded), the centre `x y z` (`f32`), a link count with that many
//! `(u16, u16)` pairs (the doorways, [`Door`]: the room each opens into, −1 for a way out, and `cell << 2 | side`), the name, a size word and a count followed by that size minus 4 bytes (the light map: the count's 565
//! colours, one per vertex of the room's welded piece stream, zlib-packed; `n3Room_t::DepackLightmap` inflates them to two
//! bytes each, six in a file older than version 8; see [`room_parts`]), a word `(n + 1) * 0x3f1` and `n` water
//! surfaces (flags, a count of `f32` triples with the height rounded to a hundredth, a count of `u16` triples: a surface with
//! the low flag bit clear and other than three points is fanned round its centre, the others take their triangles), a count
//! of camera attractors ([`Attractor`], version 5 on: position, rotation, the guide point from version 6, its radius: 44
//! bytes each).
//!
//! # The shape
//! The tile-map's `DCGA` image says the type of each cell (its place in the map's type list; 0 is empty), `DHGA` is the
//! floor's height in steps of the tile-map's second float (0.2), `HCDA` the codes that scale the pieces, `XTHA` the texture
//! layers. The height sample `(i, j)` is the corner `((i + 1) × scale, (j + 1) × scale)` of the map (FUN_1001769d), so a cell's
//! floor rests on the four samples before and at it, and the floor sits `1.0` above the room's position (`n3Room_t` +0x38 is
//! -1.0, taken off in `GetFloorHeight` FUN_10010db5 and in the pieces' base). A room's cells are laid out from its centre:
//! cell `(x, y)` of the rectangle is centred at `((x - x0) - oddW / 2) × scale` along x and likewise along z, with `oddW` the
//! width rounded down to odd (`CreateDungeonRoom` FUN_10008563), and the whole room is turned by `flags & 3` quarter turns about
//! its centre (`VisualRoom_t::SetPosition(position, turn × π/2)`; a cell offset `(dx, dy)` becomes `(dy, -dx)` per turn,
//! checked against the shop booths the server places in them). The walls are the pieces of `dungeon.rs`, welded into one
//! vertex stream per room and coloured from the light map in that order (`CreateDungeonRoom` → FUN_100082a7). The maps in
//! the files hold more colours than the stream has vertices (playfield 1180: 416 for 226 welded vertices; N3.dll's own
//! weld gives the same 226 over the same tiles), so they were baked from other geometry and the original client, like this
//! one, colours the stream from the map's start regardless.

use std::collections::{BTreeMap, HashMap};
use std::fmt;

use crate::dungeon::{self, Cells, Laid, Piece, PieceTile, Surface, Tables};
use crate::model::{Material, Model, Part, Vertex, IDENTITY};
use crate::texture::OBJECT_HEAD;
use crate::tilemap::NewTilemap;

#[derive(Debug)]
pub enum Error {
    Truncated(&'static str),
    Layout(&'static str),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Truncated(what) => write!(f, "playfield truncated in {what}"),
            Error::Layout(what) => write!(f, "{what}"),
        }
    }
}

impl std::error::Error for Error {}

/// The database type of a playfield's definition.
pub const KIND: u32 = 0xf4241;

/// How far the floor sits above a room's position when the room has no cells: `-n3Room_t::+0x38` as the constructor
/// sets it (0x100100d8: -1).
pub const FLOOR_BASE: f32 = 1.0;

#[derive(Clone, Debug)]
pub struct Room {
    pub flags: u8,
    /// `x0 y0 x1 y1`: the tile-map cells (the far edge excluded).
    pub rect: [u16; 4],
    /// The centre.
    pub position: [f32; 3],
    pub links: Vec<(u16, u16)>,
    pub name: String,
    /// The water surfaces' triangles (the room's own frame, Y-up) with their flags.
    pub water: Vec<([[f32; 3]; 3], u32)>,
    /// The depacked light map: a 565 colour (`u16`) per vertex of the room's welded vertex stream, in its order (see
    /// `dungeon::light_colours`); empty when the room has none or it did not inflate.
    pub light: Vec<u8>,
    /// The camera's vantage points in the room (none before version 5).
    pub attractors: Vec<Attractor>,
}

/// A doorway of a room (`n3Room_t` +0x7c, the `links` as stored: `connect zone, cell << 2 | side`): the room it opens to
/// (`None` for a way out of the playfield, stored as −1), the cell it sits in (an index into the room's rectangle, row by
/// row) and which side of that cell it is on — 0 the far z, 1 the far x, 2 the near z, 3 the near x, before the room's turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Door {
    pub room: Option<u16>,
    pub cell: u16,
    pub side: u8,
}

/// A vantage point the camera is drawn to while the character is in the room (`PointCameraAttractor_t`, read by
/// FUN_10012803 from a version-5 record on): where the camera stands, its rotation, the guide point it watches from there
/// (the position itself before version 6) and the guide's radius. A radius under 1 disables it (the flag at +0x30).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Attractor {
    pub position: [f32; 3],
    pub rotation: [f32; 4],
    pub guide: [f32; 3],
    pub radius: f32,
}

impl Attractor {
    pub fn enabled(&self) -> bool {
        self.radius >= 1.0
    }
}

/// How far from a door's point a position still counts as at the door (`GetDoorLinkFromPos`, `_DAT_1003d370`).
pub const DOOR_REACH: f32 = 1.2;

impl Room {
    /// Quarter turns.
    pub fn turn(&self) -> u8 {
        self.flags & 3
    }

    /// A room-frame offset `(dx, dz)` turned the room's way.
    fn turn_xz(&self, mut dx: f32, mut dz: f32) -> (f32, f32) {
        for _ in 0..self.turn() {
            (dx, dz) = (dz, -dx);
        }
        (dx, dz)
    }

    /// The room's doors, from its links.
    pub fn doors(&self) -> impl Iterator<Item = Door> + '_ {
        self.links.iter().map(|&(zone, word)| Door { room: (zone != 0xffff).then_some(zone), cell: word >> 2, side: (word & 3) as u8 })
    }

    /// A door's point in the room's own frame (`GetDoorPosRot` 0x10010acf): its cell's centre moved 0.999 towards its side;
    /// and its facing in quarter turns once the room is turned (`(turn + side) & 3`).
    fn door_frame(&self, scale: f32, door: Door) -> ((f32, f32), u8) {
        let [x0, y0, x1, y1] = self.rect.map(|v| v as i64);
        let (w, h) = ((x1 - x0).max(1), y1 - y0);
        let (col, row) = (door.cell as i64 % w, door.cell as i64 / w);
        let (mut dx, mut dz) = ((col as f32 - odd(w) as f32 / 2.0) * scale, (row as f32 - odd(h) as f32 / 2.0) * scale);
        match door.side {
            0 => dz += 0.999,
            1 => dx += 0.999,
            2 => dz -= 0.999,
            _ => dx -= 0.999,
        }
        ((dx, dz), (self.turn() + door.side) & 3)
    }

    /// Where a door stands in the world (the game's frame, y up): its point on the floor there (the two height samples
    /// along its side averaged), turned with the room; and its facing in quarter turns.
    pub fn door_place(&self, grid: &Grid, door: Door) -> ([f32; 3], u8) {
        let ((dx, dz), facing) = self.door_frame(grid.scale, door);
        let [x0, y0, x1, _] = self.rect.map(|v| v as i64);
        let w = (x1 - x0).max(1);
        let (cx, cy) = (x0 + door.cell as i64 % w, y0 + door.cell as i64 / w);
        let surface = grid.surface();
        let (a, b) = match door.side {
            0 => ((cx - 1, cy), (cx, cy)),
            1 => ((cx, cy - 1), (cx, cy)),
            2 => ((cx - 1, cy - 1), (cx, cy - 1)),
            _ => ((cx - 1, cy - 1), (cx - 1, cy)),
        };
        let y = self.position[1] + grid.floor_base(self) + (surface.floor(a.0, a.1) + surface.floor(b.0, b.1)) / 2.0;
        let (dx, dz) = self.turn_xz(dx, dz);
        ([self.position[0] + dx, y, self.position[2] + dz], facing)
    }

    /// The door the world point `(x, z)` stands at, within [`DOOR_REACH`] along x and z (`GetDoorLinkFromPos` 0x100105f9),
    /// with its index among the room's doors.
    pub fn door_at(&self, grid: &Grid, x: f32, z: f32) -> Option<(usize, Door)> {
        self.doors().enumerate().find(|&(_, door)| {
            let (at, _) = self.door_place(grid, door);
            (at[0] - x).abs() < DOOR_REACH && (at[2] - z).abs() < DOOR_REACH
        })
    }

    /// The room's cell under the world point `(x, z)`, as tile-map coordinates, when it is one of the room's existing cells.
    pub fn cell_at(&self, grid: &Grid, x: f32, z: f32) -> Option<(i64, i64)> {
        let [x0, y0, x1, y1] = self.rect.map(|v| v as i64);
        let (w, h) = (x1 - x0, y1 - y0);
        let cell = grid.scale;
        let (mut dx, mut dy) = ((x - self.position[0]) / cell, (z - self.position[2]) / cell);
        // undo the turn: the forward turn is (dx, dy) -> (dy, -dx), so its inverse is (dx, dy) -> (-dy, dx)
        for _ in 0..self.turn() {
            (dx, dy) = (-dy, dx);
        }
        let (cx, cy) = ((dx + odd(w) as f32 / 2.0 + 0.5).floor() as i64, (dy + odd(h) as f32 / 2.0 + 0.5).floor() as i64);
        (cx >= 0 && cy >= 0 && cx < w && cy < h && grid.at(x0 + cx, y0 + cy).is_some_and(|(place, _)| place != 0)).then_some((x0 + cx, y0 + cy))
    }

    /// Whether the world point (the game's frame, y up) is inside the room (`n3Room_t::IsPosInside` 0x10011664): over one of
    /// its cells, higher than half a unit under the cell's lowest corner and no higher than half a unit over its roof — the
    /// cell type's height (the tile-map's `HSTA` table, `RDBTilemap_t` +0x8244 indexed by the type, FUN_10016429; 8 past its end, where the original reads past the array) scaled by `1 + 0.25 × the cell's code`.
    pub fn contains(&self, grid: &Grid, p: [f32; 3]) -> bool {
        let Some((cx, cy)) = self.cell_at(grid, p[0], p[2]) else { return false };
        let surface = grid.surface();
        let lowest = [(cx, cy), (cx - 1, cy), (cx - 1, cy - 1), (cx, cy - 1)].into_iter().map(|(x, y)| surface.floor(x, y)).fold(f32::MAX, f32::min);
        let floor = self.position[1] + grid.floor_base(self) + lowest;
        let place = grid.at(cx, cy).map_or(0, |(place, _)| place);
        let height = grid.type_heights.get(place as usize).copied().unwrap_or(8.0);
        let roof = floor + height * (1.0 + 0.25 * surface.code(cx, cy));
        floor - 0.5 < p[1] && p[1] <= roof + 0.5
    }
}

#[derive(Clone, Debug)]
pub struct RoomPlayfield {
    pub number: u32,
    pub name: String,
    /// The instance of the tile-map (`0xf4249`) the rooms are cut from.
    pub tilemap: u32,
    pub rooms: Vec<Room>,
}

impl RoomPlayfield {
    /// The room the world point is in (`n3Playfield_t::PosToRoom` 0x1000c8aa): `hint`, the room it was in, when it still is;
    /// else the first that [`Room::contains`] it.
    pub fn room_at(&self, grid: &Grid, p: [f32; 3], hint: Option<usize>) -> Option<usize> {
        if let Some(h) = hint
            && self.rooms.get(h).is_some_and(|r| r.contains(grid, p))
        {
            return Some(h);
        }
        self.rooms.iter().position(|r| r.contains(grid, p))
    }

    /// Links the rooms' doors by where they stand (the building generator's FUN_100c92b3, which does this for a generated
    /// building whose rooms are copies of a template's): two doors that face each other (facings two quarter turns apart)
    /// within a tenth of a unit along x and z and three tenths in height are the two sides of one doorway, and each is set to
    /// open into the other's room. A door that meets none is a way out.
    pub fn connect_doors(&mut self, grid: &Grid) {
        let mut places: Vec<(usize, usize, [f32; 3], u8)> = Vec::new();
        for (i, room) in self.rooms.iter().enumerate() {
            for (k, door) in room.doors().enumerate() {
                let (at, facing) = room.door_place(grid, door);
                places.push((i, k, at, facing));
            }
        }
        let mut target: Vec<Option<u16>> = vec![None; places.len()];
        for (a, &(_, _, at, facing)) in places.iter().enumerate() {
            if target[a].is_some() {
                continue;
            }
            let other = places.iter().enumerate().position(|(b, &(_, _, bt, bf))| b != a && target[b].is_none() && bf == (facing + 2) & 3 && (bt[0] - at[0]).abs() < 0.1 && (bt[1] - at[1]).abs() < 0.3 && (bt[2] - at[2]).abs() < 0.1);
            if let Some(b) = other {
                target[a] = Some(places[b].0 as u16);
                target[b] = Some(places[a].0 as u16);
            }
        }
        for (n, &(i, k, _, _)) in places.iter().enumerate() {
            self.rooms[i].links[k].0 = target[n].unwrap_or(0xffff);
        }
    }
}

/// One room of a generated building (a mission dungeon: the server's `BuildingRoomInfo_t`, read by Gamecode's FUN_100cad28):
/// the template room to copy, its floor (-16..16), its place on the building's grid of 10-unit blocks and its turn in
/// quarter turns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuildingRoom {
    pub room: u16,
    pub floor: i8,
    pub x: u8,
    pub y: u8,
    pub turn: u8,
}

/// A generated building's rooms (Gamecode's FUN_100ca6f8, `ACGBuildingGeneratorData_t`'s playfield): each record's template
/// room copied, turned and placed. From the block's corner `(x × 10, 0, height × 10 − y × 10 − ⌊scale⌋ × size)` (`size` the
/// room's tiles across the world's z once turned, FUN_100cacbc), its centre is the room's half `(oddW / 2, 0, oddH / 2)` (`n3Room_t`
/// +0x68, FUN_10012803) times the tile-map's scale plus `(1, 0, 1)`, turned with the room, then moved back into the block by the
/// turn (90°: z + tilesX × scale; 180°: x + tilesX × scale, z + tilesZ × scale; 270°: x + tilesZ × scale). The height is the
/// template room's, raised `floor_step` per floor above the lowest. A building whose floor step is 0 (the Shadowlands'
/// missions: their template rooms all stand at the same height) has its floors side by side instead: each floor
/// `width × 10 + 100` further along x than the one below it (FUN_100ca6f8: `(floor − lowest) × (width × 10 + 100)` added
/// to the x when the step is 0, nothing otherwise). `width` and `height` are the building's in world units (blocks × 10).
/// Returns the rooms and, for each, the template room it came from (whose zone's statels it takes). `None` for a record
/// naming no template room. The copies' doors still name the template's rooms: [`RoomPlayfield::connect_doors`] links them
/// by where they stand.
pub fn generate(template: &RoomPlayfield, scale: f32, width: u32, height: u32, floor_step: f32, records: &[BuildingRoom]) -> Option<(RoomPlayfield, Vec<usize>)> {
    let lowest = records.iter().map(|r| r.floor).min().unwrap_or(0);
    // (the floors' spacing along x: the original's test is of the step as an integer, `ACGBuildingGeneratorData_t` +0x34)
    let floor_stride = if floor_step == 0.0 { width as f32 + 100.0 } else { 0.0 };
    let mut rooms = Vec::new();
    let mut sources = Vec::new();
    for r in records {
        let source = template.rooms.get(r.room as usize)?;
        let tiles_x = source.rect[2].saturating_sub(source.rect[0]) as f32;
        let tiles_z = source.rect[3].saturating_sub(source.rect[1]) as f32;
        let odd = |n: u16| ((n.saturating_sub(1)) & !1) + 1;
        let half = (odd(source.rect[2].saturating_sub(source.rect[0])) as f32 * 0.5, odd(source.rect[3].saturating_sub(source.rect[1])) as f32 * 0.5);
        let turn = r.turn & 3;
        let (mut dx, mut dz) = (half.0 * scale + 1.0, half.1 * scale + 1.0);
        for _ in 0..turn {
            (dx, dz) = (dz, -dx);
        }
        match turn {
            1 => dz += tiles_x * scale,
            2 => {
                dx += tiles_x * scale;
                dz += tiles_z * scale;
            }
            3 => dx += tiles_z * scale,
            _ => {}
        }
        let size = if turn & 1 == 1 { tiles_x } else { tiles_z };
        let corner = (r.x as f32 * 10.0, height as f32 - r.y as f32 * 10.0 - (scale as i32) as f32 * size);
        let mut room = source.clone();
        room.flags = (source.flags & !3) | turn;
        let floor = (r.floor - lowest) as f32;
        room.position = [corner.0 + dx + floor * floor_stride, source.position[1] + floor * floor_step, corner.1 + dz];
        // (the camera's vantage points go with the room: `PointCameraAttractor_t`'s move, slot 6 of its table)
        room.attractors = source.attractors.iter().map(|a| Attractor { position: move_between(source, &room, a.position), guide: move_between(source, &room, a.guide), ..*a }).collect();
        rooms.push(room);
        sources.push(r.room as usize);
    }
    Some((RoomPlayfield { rooms, ..template.clone() }, sources))
}

/// A point of the room `from` as it stands in its template, moved with the room to where `to` (a generated copy of it)
/// stands: taken into the room's own frame (its turn undone about its centre), turned the copy's way and put at the copy's
/// centre (the height moved by the copy's).
pub fn move_between(from: &Room, to: &Room, p: [f32; 3]) -> [f32; 3] {
    let (mut dx, mut dz) = (p[0] - from.position[0], p[2] - from.position[2]);
    for _ in 0..from.turn() {
        (dx, dz) = (-dz, dx);
    }
    let (dx, dz) = to.turn_xz(dx, dz);
    [to.position[0] + dx, p[1] - from.position[1] + to.position[1], to.position[2] + dz]
}

struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn take(&mut self, n: usize, what: &'static str) -> Result<&[u8], Error> {
        let b = self.data.get(self.at..self.at + n).ok_or(Error::Truncated(what))?;
        self.at += n;
        Ok(b)
    }
    fn u8(&mut self, what: &'static str) -> Result<u8, Error> {
        Ok(self.take(1, what)?[0])
    }
    fn u16(&mut self, what: &'static str) -> Result<u16, Error> {
        Ok(u16::from_le_bytes(self.take(2, what)?.try_into().unwrap()))
    }
    fn u32(&mut self, what: &'static str) -> Result<u32, Error> {
        Ok(u32::from_le_bytes(self.take(4, what)?.try_into().unwrap()))
    }
    fn f32(&mut self, what: &'static str) -> Result<f32, Error> {
        Ok(f32::from_bits(self.u32(what)?))
    }
}

/// The data version of a playfield definition object (its first word, `RDBPlayfield_t` +0x64 as `ReadBlob` 0x1001c115
/// keeps it).
pub fn version(object: &[u8]) -> Option<u32> {
    Reader { data: object, at: OBJECT_HEAD }.u32("the version").ok()
}

/// The rooms of a playfield definition object (an outdoor playfield, which has zones instead, gives `None`).
pub fn parse(object: &[u8]) -> Result<Option<RoomPlayfield>, Error> {
    parse_with_end(object).map(|(rooms, _)| rooms)
}

/// [`parse`] with the offset just past the rooms (where Gamecode's `RDBPlayfieldAnarchy_t` reads on; for an outdoor
/// playfield the offset is past the header only, the zones left to the caller).
pub fn parse_with_end(object: &[u8]) -> Result<(Option<RoomPlayfield>, usize), Error> {
    let mut r = Reader { data: object, at: OBJECT_HEAD };
    let version = r.u32("the version")?;
    if version < 7 {
        return Err(Error::Layout("playfield data format older than 7"));
    }
    let number = r.u32("the number")?;
    let name_bytes = r.take(32, "the name")?;
    let name = String::from_utf8_lossy(&name_bytes[..name_bytes.iter().position(|&b| b == 0).unwrap_or(32)]).into_owned();
    let tilemap = r.u32("the tile-map")?;
    r.u32("a word")?;
    let count = r.u32("the room count")?;
    if version > 8 {
        r.take(20 + 24, "the extra header")?;
    }
    if tilemap == number {
        return Ok((None, r.at));
    }
    if count == 0 {
        return Ok((None, r.at));
    }
    if count >= 50_000 {
        return Err(Error::Layout("invalid room count"));
    }
    let mut rooms = Vec::new();
    for _ in 0..count {
        let flags = r.u8("a room's flags")?;
        r.u8("a room's second byte")?;
        let rect = [r.u16("a room's rectangle")?, r.u16("a room's rectangle")?, r.u16("a room's rectangle")?, r.u16("a room's rectangle")?];
        let position = [r.f32("a room's position")?, r.f32("a room's position")?, r.f32("a room's position")?];
        let links = r.u16("the link count")?;
        let mut link_list = Vec::new();
        for _ in 0..links {
            link_list.push((r.u16("a link")?, r.u16("a link")?));
        }
        let name = if flags & 0x80 != 0 {
            let b = r.take(32, "a room's name")?;
            String::from_utf8_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(32)]).into_owned()
        } else {
            String::new()
        };
        // The packed light map: `count` colours, `DepackLightmap`'s two bytes each (six before version 8).
        let size = r.u32("the light map's size")? as usize;
        let count = r.u32("the light map's vertex count")? as usize;
        let packed = r.take(size.checked_sub(4).ok_or(Error::Layout("light map too small"))?, "the light map")?;
        let light = if count == 0 { Vec::new() } else { depack(packed, count.saturating_mul(if version > 7 { 2 } else { 6 })) };
        // The water surfaces.
        let water_word = r.u32("the water word")?;
        let mut water = Vec::new();
        if water_word != 0 {
            if water_word % 0x3f1 != 0 {
                return Err(Error::Layout("broken water data"));
            }
            for _ in 0..(water_word / 0x3f1 - 1) {
                let surface_flags = r.u32("a surface's flags")?;
                let n = r.u32("a surface's point count")? as usize;
                if n > 100_000 {
                    return Err(Error::Layout("too many water points"));
                }
                let mut points = Vec::with_capacity(n);
                for _ in 0..n {
                    let x = r.f32("a surface's point")?;
                    let y = r.f32("a surface's point")?;
                    let z = r.f32("a surface's point")?;
                    points.push([x, (y * 100.0 + 0.5).floor() / 100.0, z]);
                }
                let triangles = r.u32("a surface's triangle count")? as usize;
                let indices = r.take(triangles * 6, "a surface's triangles")?;
                let index = |k: usize| u16::from_le_bytes([indices[2 * k], indices[2 * k + 1]]) as usize;
                if surface_flags & 1 == 0 && n != 3 {
                    if n > 0 {
                        let mut centre = [0.0f32; 3];
                        for p in &points {
                            for c in 0..3 {
                                centre[c] += p[c];
                            }
                        }
                        let centre = centre.map(|v| v / n as f32);
                        for k in 0..n {
                            let before = if k == 0 { n - 1 } else { k - 1 };
                            water.push(([centre, points[before], points[k]], surface_flags));
                        }
                    }
                } else {
                    for t in 0..triangles {
                        let (a, b, c) = (index(t * 3), index(t * 3 + 1), index(t * 3 + 2));
                        if a < n && b < n && c < n {
                            water.push(([points[a], points[b], points[c]], surface_flags));
                        }
                    }
                }
            }
        }
        // The camera attractors (version 5 on): position, rotation, the guide (version 6 on; else the position) and the
        // guide's radius.
        let mut attractors = Vec::new();
        if version > 4 {
            let count = r.u32("the attractor count")? as usize;
            if count >= 1000 {
                return Err(Error::Layout("too many camera attractors"));
            }
            for _ in 0..count {
                let position = [r.f32("an attractor")?, r.f32("an attractor")?, r.f32("an attractor")?];
                let rotation = [r.f32("an attractor")?, r.f32("an attractor")?, r.f32("an attractor")?, r.f32("an attractor")?];
                let guide = if version > 5 { [r.f32("an attractor")?, r.f32("an attractor")?, r.f32("an attractor")?] } else { position };
                let radius = r.f32("an attractor")?;
                attractors.push(Attractor { position, rotation, guide, radius });
            }
        }
        rooms.push(Room { flags, rect, position, links: link_list, name, water, light, attractors });
    }
    Ok((Some(RoomPlayfield { number, name, tilemap, rooms }), r.at))
}

/// `n3Room_t::DepackLightmap` (0x10010eb7): the zlib-packed light map inflated to `size` bytes; nothing when it does not
/// inflate.
fn depack(packed: &[u8], size: usize) -> Vec<u8> {
    use std::io::Read;
    let mut out = Vec::with_capacity(size.min(1 << 24));
    match flate2::read::ZlibDecoder::new(packed).take(size as u64).read_to_end(&mut out) {
        Ok(_) => out,
        Err(_) => Vec::new(),
    }
}

/// The cell images of a `GNDA` tile-map that a room is cut from, and the cell words worked out from them.
pub struct Grid {
    pub width: usize,
    pub height: usize,
    /// The type of each cell (its place in the type list; 0 where there is no ground).
    pub cells: Vec<u8>,
    pub heights: Vec<u8>,
    /// The codes (`HCDA`) that scale the pieces' heights.
    pub codes: Vec<u8>,
    /// The texture layers of each cell, `layers` to a cell: the floor's, the ceiling's, the walls' (a piece's tile `k` takes
    /// layer `k`).
    pub layers: usize,
    pub tiles: Vec<u8>,
    /// The width of a cell and the height of a step.
    pub scale: f32,
    pub step: f32,
    /// The texture (an instance of type `0xf6959`, with lower qualities in `0xf6967` and `0xf6968`) of each tile value: the
    /// table at the head of the `XTHA` chunk (a count, then that many words).
    pub palette: Vec<u32>,
    pub tables: Tables,
    pub words: Cells,
    /// Each tile type's height (`HSTA`: a short in tenths per type, `RDBTilemap_t` +0x8244), by its place in the type list.
    pub type_heights: Vec<f32>,
}

/// The quality type of the room textures.
pub const TEXTURE: u32 = 0xf6959;

/// The type of the meshes' textures, which a room takes one of when its number has the top bit.
pub const MESH_TEXTURE: u32 = 0xf6954;

/// The texture resource a tile value's number names: a room texture (type `0xf6959`), or, with the top bit set, a
/// mesh texture (type `0xf6954`) of the number without that bit (`VisualRoom_t::AddMaterial`, displaysystem
/// `rdb.rs`). The org headquarters' and the notum silo's rooms name all of theirs that way; read as room textures
/// there were none, and their floors and walls were drawn blank (2026-11-15).
pub fn texture_identity(number: u32) -> (u32, u32) {
    if number & 0x8000_0000 != 0 { (MESH_TEXTURE, number & 0x7fff_ffff) } else { (TEXTURE, number) }
}

fn decode(body: &[u8]) -> Option<image::DynamicImage> {
    let start = body.windows(4).position(|w| w == b"\x89PNG")?;
    image::load_from_memory(&body[start..]).ok()
}

impl Grid {
    pub fn new(map: &NewTilemap) -> Option<Grid> {
        let chunk = |tag: &[u8; 4]| map.chunks.iter().find(|c| &c.tag == tag);
        let cells = decode(&chunk(b"DCGA")?.body)?.to_luma8();
        let heights = decode(&chunk(b"DHGA")?.body)?.to_luma8();
        let (width, height) = (cells.width() as usize, cells.height() as usize);
        let codes = chunk(b"HCDA").and_then(|c| decode(&c.body)).map(|i| i.to_luma8().into_raw()).filter(|v| v.len() == width * height).unwrap_or_else(|| vec![0; width * height]);
        let doors: Vec<u32> = chunk(b"IRHA").map(|c| c.body.chunks_exact(4).map(|b| u32::from_le_bytes(b.try_into().unwrap())).collect()).unwrap_or_default();
        // The `TAHA` chunk: a count of lists (a short), each an index byte, a length byte and that many shorts; then an image.
        let (lists, choices) = match chunk(b"TAHA") {
            Some(c) => {
                let mut lists = HashMap::new();
                let mut at = 2;
                let count = c.body.get(..2).map(|b| u16::from_le_bytes([b[0], b[1]])).unwrap_or(0);
                for _ in 0..count {
                    let Some(&[index, len]) = c.body.get(at..at + 2) else { break };
                    at += 2;
                    let list: Vec<u16> = (0..len as usize).filter_map(|k| c.body.get(at + 2 * k..at + 2 * k + 2).map(|b| u16::from_le_bytes([b[0], b[1]]))).collect();
                    at += 2 * len as usize;
                    lists.insert(index, list);
                }
                let image = c.body.get(at..).and_then(decode).map(|i| i.to_luma8().into_raw()).filter(|v| v.len() == width * height);
                (lists, image)
            }
            None => (HashMap::new(), None),
        };
        // The `XTHA` chunk (FUN_10077f0a): a count and that many words (the palette; shorts in version 1), then the layer
        // count (a short, unless a PNG follows at once: 3) and the layers' images, three to a PNG (a two-channel remainder is
        // the red and green of one, a one-channel remainder a grey one).
        let (palette, layers, tiles) = match chunk(b"XTHA") {
            Some(c) => {
                let count = c.body.get(..2).map(|b| u16::from_le_bytes([b[0], b[1]])).unwrap_or(0) as usize;
                let entry = if c.version == 1 { 2 } else { 4 };
                let palette: Vec<u32> = (0..count).filter_map(|i| c.body.get(2 + entry * i..2 + entry * i + entry).map(|b| if entry == 2 { u16::from_le_bytes([b[0], b[1]]) as u32 } else { u32::from_le_bytes(b.try_into().unwrap()) })).collect();
                let mut at = 2 + entry * count;
                let layers = if c.body.get(at + 1..at + 4) == Some(b"PNG") {
                    3
                } else {
                    let n = c.body.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]])).unwrap_or(0) as usize;
                    at += 2;
                    n
                };
                let mut tiles = vec![0u8; width * height * layers];
                let mut base = 0;
                while base < layers {
                    let Some(start) = c.body.get(at..).and_then(|b| b.windows(4).position(|w| w == b"\x89PNG")) else { break };
                    let Some(image) = decode(&c.body[at + start..]) else { break };
                    let left = layers - base;
                    let (pixels, stride): (Vec<u8>, usize) = if left == 1 { (image.to_luma8().into_raw(), 1) } else { (image.to_rgb8().into_raw(), 3) };
                    if pixels.len() == width * height * stride {
                        for cell in 0..width * height {
                            for k in 0..left.min(3) {
                                tiles[cell * layers + base + k] = pixels[cell * stride + k];
                            }
                        }
                    }
                    // (the PNG's own length: the next one follows it)
                    at += start + 8;
                    base += 3;
                }
                (palette, layers, tiles)
            }
            None => (Vec::new(), 0, Vec::new()),
        };
        let cells = cells.into_raw();
        let tables = Tables::new(&map.tile_types, &map.type_tables, lists);
        let images = dungeon::CellImages { width, height, places: &cells, doors: &doors, choices: choices.as_deref() };
        let words = dungeon::cells(&images, &tables);
        // (`MAO_TILEMAP_DUMP=<file>`: the input and the cell words for `ao-difftest`'s replay of N3.dll's builder)
        if let Some(path) = std::env::var_os("MAO_TILEMAP_DUMP") {
            let _ = std::fs::write(path, dungeon::replay_dump(&images, &tables, &words));
        }
        let type_heights = chunk(b"HSTA").map(|c| c.body.chunks_exact(2).take(map.tile_types.len()).map(|b| u16::from_le_bytes([b[0], b[1]]) as f32 / 10.0).collect()).unwrap_or_default();
        Some(Grid { width, height, cells, heights: heights.into_raw(), codes, layers, tiles, scale: map.scale, step: map.second, palette, tables, words, type_heights })
    }

    fn at(&self, x: i64, y: i64) -> Option<(u8, u8)> {
        if x < 0 || y < 0 || x as usize >= self.width || y as usize >= self.height {
            return None;
        }
        let i = y as usize * self.width + x as usize;
        Some((self.cells[i] & 0x7f, self.heights[i]))
    }

    /// The texture of a tile value: the palette's entry at the value, 0 included (`n3GroundRenderer_t::CreateDungeonRoom`
    /// 0x10008563 gives each layer `palette[byte]` with no exception, FUN_10001c3b lays every tile that has vertices and
    /// `VisualRoom_t::AddMaterial` 0x1006e916 draws every texture it is handed). Until 2026-12-06 a value of 0 was taken for
    /// "none" and its tiles were laid but not drawn: the Phasefront Display (playfield 9041) lost its four walls and showed
    /// the dark between its pillars, and 52 playfields lost 65,670 tiles in all (Alien Wrecked, the Crashed Kyr'Ozch
    /// Destroyer and the Pyramid of Home most of their walls). None past the table, and none for an entry of 1: that is
    /// the database's red "Error" picture (0xf6959:1), which the original would draw (it is a real texture), on the tiles
    /// of three playfields (Profspecroom, the Alien Mind Room, a Jobe apartment) and on all of Pandemonium Judecca's, whose
    /// palette is that one entry; left undrawn until a look at the original says those rooms show it.
    fn texture(&self, value: u8) -> Option<u32> {
        self.palette.get(value as usize).copied().filter(|&t| t > 1)
    }

    /// The cell's texture layers.
    fn tile(&self, x: i64, y: i64) -> &[u8] {
        if x < 0 || y < 0 || x as usize >= self.width || y as usize >= self.height {
            return &[];
        }
        let at = (y as usize * self.width + x as usize) * self.layers;
        self.tiles.get(at..at + self.layers).unwrap_or(&[])
    }

    /// How far the room's floor sits above its position: `-n3Room_t::+0x38`, which `RDBPlayfield_t::CalculateRoomHeights`
    /// (0x1001bd82) sets to the lowest height of the room's cells that are there (so the lowest floor is at the room's
    /// height); [`FLOOR_BASE`] for a room without any.
    pub fn floor_base(&self, room: &Room) -> f32 {
        let [x0, y0, x1, y1] = room.rect.map(|v| v as i64);
        let mut lowest = f32::MAX;
        for y in y0..y1 {
            for x in x0..x1 {
                if let Some((place, height)) = self.at(x, y)
                    && place != 0
                {
                    lowest = lowest.min(height as f32 * self.step);
                }
            }
        }
        if lowest == f32::MAX { FLOOR_BASE } else { -lowest }
    }

    fn surface(&self) -> Surface<'_> {
        Surface { width: self.width, height: self.height, heights: &self.heights, codes: &self.codes, scale: self.scale, step: self.step }
    }

    /// Every piece the playfield's rooms need, to load before [`model`].
    pub fn pieces_needed(&self, rooms: &RoomPlayfield) -> std::collections::BTreeSet<u16> {
        let mut set = std::collections::BTreeSet::new();
        for room in &rooms.rooms {
            let rect = room.rect.map(|v| v as usize);
            set.extend(dungeon::pieces_needed(&self.words, &self.tables, &self.cells, rect));
        }
        set
    }
}

/// Where a statel of the room's zone stands in the world (and which way it faces): its position is relative to the room's
/// centre, its height too (`n3Room_t::CalcGlobalFromTemplatePos` adds the room's whole position, +0x50), and the room's
/// turn turns both.
pub fn place_statel(room: &Room, position: [f32; 3], rotation: [f32; 4]) -> ([f32; 3], [f32; 4]) {
    let (dx, dz) = room.turn_xz(position[0], position[2]);
    let half = room.turn() as f32 * std::f32::consts::FRAC_PI_4;
    let (s, c) = half.sin_cos();
    let a = [0.0, s, 0.0, c];
    let b = rotation;
    let q = [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ];
    ([room.position[0] + dx, room.position[1] + position[1], room.position[2] + dz], q)
}

/// The room's water triangles placed like its statels (the server's frame, x, height, z), each with its liquid type, for
/// `crate::liquid::surfaces`.
pub fn water(room: &Room) -> Vec<(u32, [[f32; 3]; 3])> {
    room.water
        .iter()
        .map(|(points, flags)| {
            let placed = points.map(|p| {
                let (dx, dz) = room.turn_xz(p[0], p[2]);
                [room.position[0] + dx, p[1], room.position[2] + dz]
            });
            (flags & 0x1f, placed)
        })
        .collect()
}

/// The width (or height) of a room rounded down to odd: the cells are laid from the centre by half of it.
fn odd(n: i64) -> i64 {
    ((n - 1) & !1) + 1
}

/// A room's cells as a surface (its floor on the tile-map's height samples) with the pieces that wall it, in the viewer's Z-up
/// world (x, the server's z, height). `material` is given to the parts; `pieces` holds the loaded pieces by instance.
pub fn room_parts(grid: &Grid, room: &Room, material: &Material, pieces: &HashMap<u16, Piece>) -> Vec<Part> {
    let [x0, y0, x1, y1] = room.rect.map(|v| v as i64);
    let (w, h) = (x1 - x0, y1 - y0);
    let cell = grid.scale;
    let surface = grid.surface();
    // The centre of a cell in the room's own frame (before its turn).
    let centre = |cx: i64, cy: i64| (((cx - x0) as f32 - odd(w) as f32 / 2.0) * cell, ((cy - y0) as f32 - odd(h) as f32 / 2.0) * cell);
    let (cx0, cz0) = (room.position[0], room.position[2]);
    let base = grid.floor_base(room);
    let floor = room.position[1] + base;
    // A point of the room's frame (Y-up, relative to the centre) in the world.
    let world = |dx: f32, y: f32, dz: f32| {
        let (dx, dz) = room.turn_xz(dx, dz);
        [cx0 + dx, cz0 + dz, y]
    };
    let name = if room.name.is_empty() { "room".to_string() } else { room.name.clone() };
    let textured = |texture: Option<u32>| {
        let mut material = material.clone();
        if let Some(t) = texture {
            material.textures = vec![texture_identity(t)];
            material.diffuse = [1.0; 3];
            material.ambient = [1.0; 3];
        }
        material
    };
    // One part per texture (a new one when the 16-bit indices run out).
    let mut groups: BTreeMap<Option<u32>, Vec<Part>> = BTreeMap::new();
    let mut push = |texture: Option<u32>, vertices: &[Vertex], indices: &[u16]| {
        let parts = groups.entry(texture).or_default();
        if parts.last().is_none_or(|part| part.vertices.len() + vertices.len() > 65_535) {
            parts.push(Part { name: name.clone(), world: IDENTITY, vertices: Vec::new(), indices: Vec::new(), material: textured(texture) });
        }
        let part = parts.last_mut().unwrap();
        let base = part.vertices.len() as u16;
        part.vertices.extend_from_slice(vertices);
        part.indices.extend(indices.iter().map(|&i| base + i));
    };
    // The floor: a quad per cell on the four corners' samples (the one before the cell at its near corner). The original
    // draws it apart from the room's pieces (from the height map, not light-mapped), so it stays outside the coloured stream.
    for cy in y0..y1 {
        for cx in x0..x1 {
            let Some((place, _)) = grid.at(cx, cy) else { continue };
            if place == 0 {
                continue;
            }
            let (mx, mz) = centre(cx, cy);
            let half = cell / 2.0;
            let corners = [(mx - half, mz - half, surface.floor(cx - 1, cy - 1)), (mx + half, mz - half, surface.floor(cx, cy - 1)), (mx + half, mz + half, surface.floor(cx, cy)), (mx - half, mz + half, surface.floor(cx - 1, cy))];
            let p: Vec<[f32; 3]> = corners.iter().map(|&(x, z, y)| world(x, floor + y, z)).collect();
            let (d1, d2) = ([p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]], [p[3][0] - p[1][0], p[3][1] - p[1][1], p[3][2] - p[1][2]]);
            let n = [d1[1] * d2[2] - d1[2] * d2[1], d1[2] * d2[0] - d1[0] * d2[2], d1[0] * d2[1] - d1[1] * d2[0]];
            let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-6);
            let normal = if n[2] < 0.0 { [-n[0] / len, -n[1] / len, -n[2] / len] } else { [n[0] / len, n[1] / len, n[2] / len] };
            let uv = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
            let vertices: Vec<Vertex> = (0..4).map(|k| Vertex { position: p[k], normal, uv: uv[k], colour: Vertex::UNBAKED }).collect();
            push(grid.tile(cx, cy).first().and_then(|&v| grid.texture(v)), &vertices, &[0, 1, 2, 0, 2, 3]);
        }
    }
    // The pieces: the room's welded vertex stream with the light map's colour per vertex (FUN_100082a7: white when the map
    // has too few), each texture's triangles gathering the vertices they use.
    let (vertices, lists) = lay_room(grid, room, pieces);
    let colours = dungeon::light_colours(&room.light, vertices.len());
    for (texture, indices) in lists {
        let mut local: HashMap<u32, u16> = HashMap::new();
        let (mut gathered, mut remapped): (Vec<Vertex>, Vec<u16>) = (Vec::new(), Vec::new());
        for triangle in indices.chunks_exact(3) {
            if gathered.len() + 3 > 65_535 {
                push(texture, &gathered, &remapped);
                gathered.clear();
                remapped.clear();
                local.clear();
            }
            for &i in triangle {
                let at = *local.entry(i).or_insert_with(|| {
                    let v = &vertices[i as usize];
                    let (nx, nz) = room.turn_xz(v.normal[0], v.normal[2]);
                    gathered.push(Vertex { position: world(v.position[0], room.position[1] + v.position[1], v.position[2]), normal: [nx, nz, v.normal[1]], uv: v.uv, colour: colours[i as usize] });
                    (gathered.len() - 1) as u16
                });
                remapped.push(at);
            }
            // (the corners' order turned round: the points were put from the game's upright frame into the viewer's, which
            // mirrors them, and the part is given in the viewer's own frame, so its faces must be wound for that frame as
            // the floor's are. Left as they came, the walls and ceilings faced outwards: with the faces turned away no
            // longer drawn, a room's own walls were gone from inside it and the next room showed through.)
            let last = remapped.len() - 1;
            remapped.swap(last - 1, last);
        }
        if !remapped.is_empty() {
            push(texture, &gathered, &remapped);
        }
    }
    groups.into_values().flatten().collect()
}

/// The tiles a cell lays, in order, each with its index in its piece (the cell's texture layer it takes) and its turn
/// (FUN_10001a91, then FUN_10001c3b): the walls of the cell's wall bits, then its own piece. A cell whose own piece has no
/// floor (no tiles, or none of its first tile's triangles: the edge and diagonal pieces, whose first tile is empty) takes
/// the floor of its type's piece beside its own type (FUN_10016967(type, type, 0): the type's own tile, slot 5), laid
/// unturned between the walls and its own piece; of that piece only the first tile is laid, wherever it comes in the cell
/// (the original compares the piece objects). A tile without vertices lays nothing.
fn cell_tiles<'p>(grid: &Grid, pieces: &'p HashMap<u16, Piece>, place: u8, cx: i64, cy: i64) -> Vec<(usize, u8, &'p PieceTile)> {
    let mut list = dungeon::cell_pieces(&grid.words, &grid.tables, place, cx as usize, cy as usize);
    let floorless = list.last().and_then(|(id, _)| pieces.get(id)).is_some_and(|p| p.tiles.first().is_none_or(|t| t.indices.is_empty()));
    let fallback = floorless.then(|| dungeon::fallback_piece(&grid.tables, place)).filter(|&f| f != 0);
    if let Some(f) = fallback {
        list.insert(list.len() - 1, (f, 0));
    }
    let mut out = Vec::new();
    for (id, turn) in list {
        let Some(piece) = pieces.get(&id) else { continue };
        for (k, tile) in piece.tiles.iter().enumerate() {
            if !tile.vertices.is_empty() && (fallback != Some(id) || k == 0) {
                out.push((k, turn, tile));
            }
        }
    }
    out
}

/// The room's pieces' vertices in its own frame (Y-up about the centre, the floor `floor_base` up), one stream for the whole
/// room as the original's `CreateDungeonRoom` fills it — cell by cell along the rows, each tile's vertices welded onto the
/// earlier ones they coincide with — and its triangles by texture, as indices into the stream. The tiles are laid whether or
/// not their texture layer has a texture (the light map colours the stream in this order), but only textured ones are drawn.
/// Replayed through N3.dll's own weld over playfield 1180 (`ao-difftest`'s `n3_weld`), the stream came out identical.
fn lay_room(grid: &Grid, room: &Room, pieces: &HashMap<u16, Piece>) -> (Vec<Laid>, BTreeMap<Option<u32>, Vec<u32>>) {
    let [x0, y0, x1, y1] = room.rect.map(|v| v as i64);
    let (w, h) = (x1 - x0, y1 - y0);
    let cell = grid.scale;
    let surface = grid.surface();
    // The centre of a cell in the room's own frame (before its turn).
    let centre = |cx: i64, cy: i64| (((cx - x0) as f32 - odd(w) as f32 / 2.0) * cell, ((cy - y0) as f32 - odd(h) as f32 / 2.0) * cell);
    let base = grid.floor_base(room);
    let mut vertices: Vec<Laid> = Vec::new();
    let mut lists: BTreeMap<Option<u32>, Vec<u32>> = BTreeMap::new();
    // Where each cell's vertices begin (the original's sliding window of counts): a tile is welded against the cells of the
    // row before, from the column before to the one after, and against everything laid since the cell before began.
    let mut starts = vec![0usize; (w * h).max(0) as usize];
    let start = |starts: &[usize], k: i64| if k < 0 { 0 } else { starts.get(k as usize).copied().unwrap_or(0) };
    for cy in y0..y1 {
        for cx in x0..x1 {
            let k = (cy - y0) * w + (cx - x0);
            starts[k as usize] = vertices.len();
            let above = start(&starts, k - w - 1)..start(&starts, k - w + 2);
            let left = start(&starts, k - 1);
            let Some((place, _)) = grid.at(cx, cy) else { continue };
            if place == 0 {
                continue;
            }
            let (mx, mz) = centre(cx, cy);
            let mut add = |texture: Option<u32>, laid: Vec<Laid>, triangles: &[u16], drawn: bool| {
                let begin = vertices.len();
                vertices.extend(laid);
                let mut indices: Vec<u32> = triangles.iter().map(|&i| (begin + i as usize) as u32).collect();
                dungeon::weld(&mut vertices, &mut indices, begin, above.clone(), left);
                if drawn {
                    lists.entry(texture).or_default().extend(indices);
                }
            };
            let tile = grid.tile(cx, cy);
            for (k, turn, tile_mesh) in cell_tiles(grid, pieces, place, cx, cy) {
                let texture = tile.get(k).and_then(|&v| grid.texture(v));
                let laid = dungeon::lay(&surface, cx as usize, cy as usize, tile_mesh, turn, [mx, base, mz]);
                let count = laid.len();
                let triangles: Vec<u16> = tile_mesh.indices.iter().copied().filter(|&i| (i as usize) < count).collect();
                add(texture, laid, &triangles[..triangles.len() / 3 * 3], texture.is_some());
            }
        }
    }
    (vertices, lists)
}

/// The rooms' floors as the vehicle stands on them (`n3RoomSurface_t::CalculateClosestPoint` 0x10013ee6), in the game's
/// Y-up world: each cell's four height samples (as [`room_parts`] lays them) as two planes, split from the near corner to the
/// far one unless bit 0x4000 of the cell word before it (the turn's low bit) splits them the other way; wound to face up.
pub fn floor_triangles(grid: &Grid, rooms: &RoomPlayfield) -> Vec<[[f32; 3]; 3]> {
    let surface = grid.surface();
    let mut out = Vec::new();
    for room in &rooms.rooms {
        let [x0, y0, x1, y1] = room.rect.map(|v| v as i64);
        let (w, h) = (x1 - x0, y1 - y0);
        let cell = grid.scale;
        let floor = room.position[1] + grid.floor_base(room);
        let world = |dx: f32, y: f32, dz: f32| {
            let (dx, dz) = room.turn_xz(dx, dz);
            [room.position[0] + dx, y, room.position[2] + dz]
        };
        for cy in y0..y1 {
            for cx in x0..x1 {
                let Some((place, _)) = grid.at(cx, cy) else { continue };
                if place == 0 {
                    continue;
                }
                let (mx, mz) = (((cx - x0) as f32 - odd(w) as f32 / 2.0) * cell, ((cy - y0) as f32 - odd(h) as f32 / 2.0) * cell);
                let half = cell / 2.0;
                let p = [
                    world(mx - half, floor + surface.floor(cx - 1, cy - 1), mz - half),
                    world(mx + half, floor + surface.floor(cx, cy - 1), mz - half),
                    world(mx + half, floor + surface.floor(cx, cy), mz + half),
                    world(mx - half, floor + surface.floor(cx - 1, cy), mz + half),
                ];
                let (wx, wy) = ((cx - 1).max(0) as usize, (cy - 1).max(0) as usize);
                let other = grid.words.words.get(wy * grid.words.width + wx).is_some_and(|w| w & 0x4000 != 0);
                let pair = if other { [[p[0], p[1], p[3]], [p[1], p[2], p[3]]] } else { [[p[0], p[1], p[2]], [p[0], p[2], p[3]]] };
                for t in pair {
                    // (the KD records' normal is (p0 − p2) × (p1 − p0): up)
                    let (a, b) = ([t[0][0] - t[2][0], t[0][1] - t[2][1], t[0][2] - t[2][2]], [t[1][0] - t[0][0], t[1][1] - t[0][1], t[1][2] - t[0][2]]);
                    let ny = a[2] * b[0] - a[0] * b[2];
                    out.push(if ny >= 0.0 { t } else { [t[0], t[2], t[1]] });
                }
            }
        }
    }
    out
}

/// The ground plane's squares (min x, min z, max x, max z) of the rooms' existing cells: where a character may be
/// (`n3RoomSurface_t::VetoRoomTransition` refuses a place in no room).
pub fn floor_cells(grid: &Grid, rooms: &RoomPlayfield) -> Vec<[f32; 4]> {
    let mut out = Vec::new();
    for room in &rooms.rooms {
        let [x0, y0, x1, y1] = room.rect.map(|v| v as i64);
        let (w, h) = (x1 - x0, y1 - y0);
        let cell = grid.scale;
        for cy in y0..y1 {
            for cx in x0..x1 {
                if !grid.at(cx, cy).is_some_and(|(place, _)| place != 0) {
                    continue;
                }
                let (mx, mz) = (((cx - x0) as f32 - odd(w) as f32 / 2.0) * cell, ((cy - y0) as f32 - odd(h) as f32 / 2.0) * cell);
                let half = cell / 2.0;
                let (ax, az) = room.turn_xz(mx - half, mz - half);
                let (bx, bz) = room.turn_xz(mx + half, mz + half);
                let (ax, az, bx, bz) = (room.position[0] + ax, room.position[2] + az, room.position[0] + bx, room.position[2] + bz);
                out.push([ax.min(bx), az.min(bz), ax.max(bx), az.max(bz)]);
            }
        }
    }
    out
}

/// Whether the world point `(x, z)` is over one of the room's existing cells. `reversed` turns the room the other way (the check
/// that told the two senses apart: the machines and terminals built into a playfield stand on floor cells).
pub fn covers(grid: &Grid, room: &Room, x: f32, z: f32, reversed: bool) -> bool {
    if !reversed {
        return room.cell_at(grid, x, z).is_some();
    }
    let [x0, y0, x1, y1] = room.rect.map(|v| v as i64);
    let (w, h) = (x1 - x0, y1 - y0);
    let cell = grid.scale;
    let (mut dx, mut dy) = ((x - room.position[0]) / cell, (z - room.position[2]) / cell);
    for _ in 0..room.turn() {
        (dx, dy) = (dy, -dx);
    }
    let (cx, cy) = ((dx + odd(w) as f32 / 2.0 + 0.5).floor() as i64, (dy + odd(h) as f32 / 2.0 + 0.5).floor() as i64);
    cx >= 0 && cy >= 0 && cx < w && cy < h && grid.at(x0 + cx, y0 + cy).is_some_and(|(place, _)| place != 0)
}

/// A room's cells in words, a line each (for looking into a room that draws wrongly): the cell, its type, its wall
/// bits, and each of its pieces with its turn and, for every tile of the piece, how many vertices it has and the
/// texture its layer gives it (`-` for none: such a tile is laid but not drawn).
pub fn describe_room(grid: &Grid, room: &Room, pieces: &HashMap<u16, Piece>) -> Vec<String> {
    let [x0, y0, x1, y1] = room.rect.map(|v| v as i64);
    let mut out = Vec::new();
    for cy in y0..y1 {
        for cx in x0..x1 {
            let Some((place, _)) = grid.at(cx, cy) else { continue };
            let tile = grid.tile(cx, cy);
            let mut line = format!("cell {cx},{cy}: type {place}, walls {:#06b}, layers {:?}:", grid.words.wall_bits(cx as usize, cy as usize), tile);
            for (id, turn) in dungeon::cell_pieces(&grid.words, &grid.tables, place, cx as usize, cy as usize) {
                line += &format!(" piece {id} turn {turn}");
                match pieces.get(&id) {
                    None => line += " (not loaded)",
                    Some(piece) => {
                        for (k, t) in piece.tiles.iter().enumerate() {
                            let texture = tile.get(k).and_then(|&v| grid.texture(v));
                            line += &format!(" [{}v {}]", t.vertices.len(), texture.map_or("-".to_string(), |t| t.to_string()));
                        }
                    }
                }
            }
            out.push(line);
        }
    }
    out
}

/// All the rooms of a playfield as one model.
pub fn model(grid: &Grid, rooms: &RoomPlayfield, material: &Material, pieces: &HashMap<u16, Piece>) -> Model {
    model_by_room(grid, rooms, material, pieces).0
}

/// All the rooms of a playfield as one model, with each room's range of its parts (to show a room on its own).
pub fn model_by_room(grid: &Grid, rooms: &RoomPlayfield, material: &Material, pieces: &HashMap<u16, Piece>) -> (Model, Vec<std::ops::Range<usize>>) {
    let mut parts: Vec<Part> = Vec::new();
    let mut ranges = Vec::new();
    for r in &rooms.rooms {
        let start = parts.len();
        parts.extend(room_parts(grid, r, material, pieces));
        ranges.push(start..parts.len());
    }
    (Model { parts, instances: Vec::new(), water: None, lod_groups: Vec::new() }, ranges)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_texture_number_with_the_top_bit_is_a_mesh_texture() {
        assert_eq!(texture_identity(0x48a61), (TEXTURE, 0x48a61));
        assert_eq!(texture_identity(0x8003c070), (MESH_TEXTURE, 0x3c070));
    }

    fn object(rooms: &[Vec<u8>]) -> Vec<u8> {
        let mut d = vec![0u8; OBJECT_HEAD];
        d.extend_from_slice(&10u32.to_le_bytes());
        d.extend_from_slice(&1180u32.to_le_bytes());
        let mut name = [0u8; 32];
        name[..4].copy_from_slice(b"shop");
        d.extend_from_slice(&name);
        d.extend_from_slice(&1140u32.to_le_bytes());
        d.extend_from_slice(&10u32.to_le_bytes());
        d.extend_from_slice(&(rooms.len() as u32).to_le_bytes());
        d.extend_from_slice(&[0; 44]);
        for r in rooms {
            d.extend_from_slice(r);
        }
        d
    }

    fn room(flags: u8, rect: [u16; 4], position: [f32; 3], name: Option<&str>, water: bool) -> Vec<u8> {
        let mut d = vec![flags, 5];
        for v in rect {
            d.extend_from_slice(&v.to_le_bytes());
        }
        for v in position {
            d.extend_from_slice(&v.to_le_bytes());
        }
        d.extend_from_slice(&1u16.to_le_bytes());
        d.extend_from_slice(&[5, 0, 10, 0]);
        if let Some(n) = name {
            let mut b = [0u8; 32];
            b[..n.len()].copy_from_slice(n.as_bytes());
            d.extend_from_slice(&b);
        }
        // A light map of 8 bytes, water or none, one camera attractor.
        d.extend_from_slice(&12u32.to_le_bytes());
        d.extend_from_slice(&416u32.to_le_bytes());
        d.extend_from_slice(&[0; 8]);
        if water {
            // one square surface, fanned
            d.extend_from_slice(&(2 * 0x3f1u32).to_le_bytes());
            d.extend_from_slice(&2u32.to_le_bytes());
            d.extend_from_slice(&4u32.to_le_bytes());
            for p in [[0.0f32, 1.004, 0.0], [4.0, 1.004, 0.0], [4.0, 1.004, 4.0], [0.0, 1.004, 4.0]] {
                for v in p {
                    d.extend_from_slice(&v.to_le_bytes());
                }
            }
            d.extend_from_slice(&0u32.to_le_bytes());
        } else {
            d.extend_from_slice(&0x3f1u32.to_le_bytes());
        }
        d.extend_from_slice(&1u32.to_le_bytes());
        for v in [3.0f32, 4.0, 5.0, 0.0, 0.0, 0.0, 1.0, 6.0, 7.0, 8.0, 2.5] {
            d.extend_from_slice(&v.to_le_bytes());
        }
        d
    }

    #[test]
    fn rooms_are_read_in_order() {
        let data = object(&[room(0, [10, 115, 21, 124], [208.0, 5.0, 202.0], None, false), room(0x83, [8, 34, 29, 70], [146.0, 5.0, 174.0], Some("Clan_Basic_2"), false)]);
        let p = parse(&data).unwrap().unwrap();
        assert_eq!((p.number, p.tilemap, p.name.as_str()), (1180, 1140, "shop"));
        assert_eq!(p.rooms.len(), 2);
        assert_eq!(p.rooms[0].rect, [10, 115, 21, 124]);
        assert_eq!(p.rooms[0].position, [208.0, 5.0, 202.0]);
        assert_eq!(p.rooms[0].links, vec![(5, 10)]);
        assert_eq!(p.rooms[0].doors().collect::<Vec<_>>(), vec![Door { room: Some(5), cell: 2, side: 2 }]);
        assert_eq!(p.rooms[0].attractors, vec![Attractor { position: [3.0, 4.0, 5.0], rotation: [0.0, 0.0, 0.0, 1.0], guide: [6.0, 7.0, 8.0], radius: 2.5 }]);
        assert_eq!((p.rooms[1].name.as_str(), p.rooms[1].turn()), ("Clan_Basic_2", 3));
    }

    #[test]
    fn a_rooms_water_is_fanned_and_placed() {
        let data = object(&[room(1, [0, 0, 4, 4], [100.0, 5.0, 200.0], None, true)]);
        let p = parse(&data).unwrap().unwrap();
        let w = &p.rooms[0].water;
        assert_eq!(w.len(), 4);
        // the height is rounded to a hundredth; the centre is the square's middle
        assert_eq!(w[0].0[0], [2.0, 1.0, 2.0]);
        let placed = water(&p.rooms[0]);
        // a quarter turn: (x, z) -> (z, -x), in the server's frame
        assert_eq!(placed[0].1[0], [102.0, 1.0, 198.0]);
        assert_eq!(placed[0].0, 2);
    }

    impl Grid {
        fn clone_heights(&self, h: u8) -> Grid {
            let mut g = grid(self.width, self.height, vec![h; self.width * self.height]);
            g.step = self.step;
            g
        }
    }

    fn grid(width: usize, height: usize, heights: Vec<u8>) -> Grid {
        let cells = vec![1u8; width * height];
        let tables = Tables::new(&[0, 1], &[], HashMap::new());
        let images = dungeon::CellImages { width, height, places: &cells, doors: &[], choices: None };
        let words = dungeon::cells(&images, &tables);
        Grid { width, height, cells, heights, codes: vec![0; width * height], layers: 0, tiles: Vec::new(), scale: 2.0, step: 0.2, palette: Vec::new(), tables, words, type_heights: Vec::new() }
    }

    #[test]
    fn a_flat_room_is_a_floor_at_its_height() {
        let grid = grid(4, 4, vec![0; 16]);
        let room = Room { flags: 0, rect: [0, 0, 2, 2], position: [10.0, 5.0, 20.0], links: Vec::new(), name: String::new(), water: Vec::new(), light: Vec::new(), attractors: Vec::new() };
        let part = room_parts(&grid, &room, &Material::default(), &HashMap::new()).remove(0);
        // four cells, no walls
        assert_eq!(part.vertices.len(), 16);
        let xs: Vec<f32> = part.vertices.iter().map(|v| v.position[0]).collect();
        // two cells wide: odd width 1, so the cells are centred at -1 and +1 (relative), spanning -2 .. 2
        assert!(xs.iter().all(|x| (8.0..=12.0).contains(x)), "{xs:?}");
        // (the room's lowest cell is at its height: `CalculateRoomHeights`)
        assert!(part.vertices.iter().all(|v| v.position[2] == 5.0));
        let mut raised = grid.clone_heights(3);
        assert_eq!(raised.floor_base(&room), -0.6);
        raised.heights[0] = 0;
        assert_eq!(raised.floor_base(&room), 0.0);
    }

    #[test]
    fn the_floor_rests_on_the_samples_before_each_cell() {
        // sample (1, 1) is the far corner of cell (1, 1) and the near corner of cell (2, 2)
        let mut heights = vec![0u8; 16];
        heights[5] = 10;
        let grid = grid(4, 4, heights);
        let room = Room { flags: 0, rect: [0, 0, 4, 4], position: [0.0, 0.0, 0.0], links: Vec::new(), name: String::new(), water: Vec::new(), light: Vec::new(), attractors: Vec::new() };
        let part = room_parts(&grid, &room, &Material::default(), &HashMap::new()).remove(0);
        let raised: Vec<&Vertex> = part.vertices.iter().filter(|v| v.position[2] > 1.5).collect();
        // the corner is shared by four cells, whose quads tilt apart there: the weld keeps vertices whose normals differ
        assert_eq!(raised.len(), 4, "{raised:?}");
        assert!(raised.iter().all(|v| (v.position[2] - 2.0).abs() < 1e-5));
        // cells 0..4 centred at (k - 1.5) * 2 (odd width 3): the corner between cells 1 and 2 is at 0
        assert!(raised.iter().all(|v| v.position[0].abs() < 1e-5 && v.position[1].abs() < 1e-5), "{raised:?}");
    }

    #[test]
    fn a_turned_room_swaps_its_sides() {
        let grid = grid(8, 8, vec![0; 64]);
        let room = Room { flags: 1, rect: [0, 0, 4, 2], position: [0.0, 0.0, 0.0], links: Vec::new(), name: String::new(), water: Vec::new(), light: Vec::new(), attractors: Vec::new() };
        let part = room_parts(&grid, &room, &Material::default(), &HashMap::new()).remove(0);
        let (mut xs, mut zs) = (Vec::new(), Vec::new());
        for v in &part.vertices {
            xs.push(v.position[0]);
            zs.push(v.position[1]);
        }
        let span = |v: &[f32]| v.iter().cloned().fold(f32::MIN, f32::max) - v.iter().cloned().fold(f32::MAX, f32::min);
        assert_eq!((span(&xs), span(&zs)), (4.0, 8.0));
    }

    #[test]
    fn covers_agrees_with_the_floor() {
        let grid = grid(8, 8, vec![0; 64]);
        let room = Room { flags: 0, rect: [0, 0, 3, 3], position: [100.0, 0.0, 200.0], links: Vec::new(), name: String::new(), water: Vec::new(), light: Vec::new(), attractors: Vec::new() };
        let part = room_parts(&grid, &room, &Material::default(), &HashMap::new()).remove(0);
        let min_x = part.vertices.iter().map(|v| v.position[0]).fold(f32::MAX, f32::min);
        let max_x = part.vertices.iter().map(|v| v.position[0]).fold(f32::MIN, f32::max);
        assert!(covers(&grid, &room, min_x + 0.1, 200.0, false));
        assert!(covers(&grid, &room, max_x - 0.1, 200.0, false));
        assert!(!covers(&grid, &room, min_x - 0.1, 200.0, false));
        assert!(!covers(&grid, &room, max_x + 0.1, 200.0, false));
    }

    fn dump_weld_scenario(grid: &Grid, room: &Room, pieces: &HashMap<u16, Piece>, out: &mut Vec<u8>) -> usize {
        let [x0, y0, x1, y1] = room.rect.map(|v| v as i64);
        let (w, h) = (x1 - x0, y1 - y0);
        let cell = grid.scale;
        let surface = grid.surface();
        let centre = |cx: i64, cy: i64| (((cx - x0) as f32 - odd(w) as f32 / 2.0) * cell, ((cy - y0) as f32 - odd(h) as f32 / 2.0) * cell);
        let base = grid.floor_base(room);
        let mut vertices: Vec<Laid> = Vec::new();
        let mut starts = vec![0usize; (w * h).max(0) as usize];
        let start = |starts: &[usize], k: i64| if k < 0 { 0 } else { starts.get(k as usize).copied().unwrap_or(0) };
        let mut tiles = 0usize;
        let put_vertex = |out: &mut Vec<u8>, v: &Laid| {
            for c in v.position.iter().chain(v.normal.iter()) {
                out.extend_from_slice(&c.to_le_bytes());
            }
            out.extend_from_slice(&0u32.to_le_bytes());
            for c in &v.uv {
                out.extend_from_slice(&c.to_le_bytes());
            }
        };
        for cy in y0..y1 {
            for cx in x0..x1 {
                let k = (cy - y0) * w + (cx - x0);
                starts[k as usize] = vertices.len();
                let above = start(&starts, k - w - 1)..start(&starts, k - w + 2);
                let left = start(&starts, k - 1);
                let Some((place, _)) = grid.at(cx, cy) else { continue };
                if place == 0 {
                    continue;
                }
                let (mx, mz) = centre(cx, cy);
                for (_, turn, tile_mesh) in cell_tiles(grid, pieces, place, cx, cy) {
                    let laid = dungeon::lay(&surface, cx as usize, cy as usize, tile_mesh, turn, [mx, base, mz]);
                    let count = laid.len();
                    let begin = vertices.len();
                    let mut indices: Vec<u32> = tile_mesh.indices.iter().copied().filter(|&i| (i as usize) < count).map(|i| (begin + i as usize) as u32).collect();
                    indices.truncate(indices.len() / 3 * 3);
                    for v in [begin, k as usize, w as usize, count] {
                        out.extend_from_slice(&(v as u32).to_le_bytes());
                    }
                    for v in &laid {
                        put_vertex(out, v);
                    }
                    out.extend_from_slice(&(indices.len() as u32).to_le_bytes());
                    for &i in &indices {
                        out.extend_from_slice(&(i as u16).to_le_bytes());
                    }
                    vertices.extend(laid);
                    dungeon::weld(&mut vertices, &mut indices, begin, above.clone(), left);
                    out.extend_from_slice(&((vertices.len() - begin) as u32).to_le_bytes());
                    for v in &vertices[begin..] {
                        put_vertex(out, v);
                    }
                    for &i in &indices {
                        out.extend_from_slice(&(i as u16).to_le_bytes());
                    }
                    tiles += 1;
                }
            }
        }
        tiles
    }

    /// With `MAO_GAME` and `MAO_ROOMS_CHECK=<first>-<last>` (playfield numbers): each room's welded vertex count against
    /// its light map's colours (the original's welded stream has one colour a vertex), the rooms that differ printed.
    #[test]
    fn rooms_against_their_light_maps() {
        let (Some(game), Some(range)) = (std::env::var_os("MAO_GAME"), std::env::var("MAO_ROOMS_CHECK").ok()) else { return };
        let (first, last) = range.split_once('-').map(|(a, b)| (a.parse::<u32>().unwrap(), b.parse::<u32>().unwrap())).unwrap();
        use crate::resource::{Id, ResourceDatabase};
        let db = ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap();
        let (mut same, mut differ) = (0, 0);
        for pf in first..=last {
            let Some(rooms) = db.get(Id { kind: KIND, instance: pf }).ok().flatten().and_then(|d| parse(&d).ok().flatten()) else { continue };
            let Some(map) = db.get(Id { kind: 0xf4249, instance: rooms.tilemap }).ok().flatten().and_then(|d| crate::tilemap::parse_new(&d).ok()) else { continue };
            let Some(grid) = Grid::new(&map) else { continue };
            let mut pieces = HashMap::new();
            for id in grid.pieces_needed(&rooms) {
                if let Ok(Some(o)) = db.get(Id { kind: dungeon::PIECE, instance: id as u32 })
                    && let Some(p) = dungeon::parse_piece(&o)
                {
                    pieces.insert(id, p);
                }
            }
            for (i, room) in rooms.rooms.iter().enumerate() {
                let (ours, theirs) = (lay_room(&grid, room, &pieces).0.len(), room.light.len() / 2);
                if theirs == 0 {
                    continue;
                }
                if ours == theirs {
                    same += 1;
                } else {
                    differ += 1;
                    eprintln!("playfield {pf} room {i} {:?}: {ours} vertices, light map {theirs}", room.name);
                }
            }
        }
        eprintln!("{same} rooms match their light maps, {differ} differ");
    }

    /// With `MAO_GAME`: the clan shop's rooms (playfield 1180) weld to exactly as many vertices as their light maps hold
    /// colours, one a vertex of the original's welded stream (416, 646, 132, 132, 705, 132 and 2382). The tiles go through
    /// `ao-difftest`'s `n3_weld` replay of N3.dll's weld with `MAO_WELD_DUMP=<file>`, the cells' pieces through its
    /// `n3_tilemap` replay of the builder (`MAO_TILEMAP_DUMP` on [`Grid::new`]). Until 2026-12-04 they came to 226, 349,
    /// 108, 108, 515, 108 and 941: no piece for a corner cell of a diagonal wall (slot 5 of the table), no fallback floor
    /// under a floorless piece, and the z slopes of a ramp at the wrong edges.
    #[test]
    fn the_shops_rooms_weld_as_the_original_does() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        use crate::resource::{Id, ResourceDatabase};
        let db = ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap();
        let rooms = parse(&db.get(Id { kind: KIND, instance: 1180 }).unwrap().unwrap()).unwrap().unwrap();
        let map = crate::tilemap::parse_new(&db.get(Id { kind: 0xf4249, instance: rooms.tilemap }).unwrap().unwrap()).unwrap();
        let grid = Grid::new(&map).unwrap();
        let mut pieces = HashMap::new();
        for id in grid.pieces_needed(&rooms) {
            if let Ok(Some(o)) = db.get(Id { kind: dungeon::PIECE, instance: id as u32 })
                && let Some(p) = dungeon::parse_piece(&o)
            {
                pieces.insert(id, p);
            }
        }
        let counts: Vec<usize> = rooms.rooms.iter().map(|room| lay_room(&grid, room, &pieces).0.len()).collect();
        assert_eq!(counts, [416, 646, 132, 132, 705, 132, 2382]);
        let colours: Vec<usize> = rooms.rooms.iter().map(|room| room.light.len() / 2).collect();
        assert_eq!(colours, [416, 646, 132, 132, 705, 132, 2382]);
        // every room is coloured (the map is never short), and a wall vertex takes the map's colour with full alpha
        let parts = room_parts(&grid, &rooms.rooms[0], &Material::default(), &pieces);
        let walls: Vec<&Vertex> = parts.iter().flat_map(|p| &p.vertices).filter(|v| v.colour[3] == 255).collect();
        assert!(!walls.is_empty() && walls.iter().any(|v| v.colour[..3] != [255, 255, 255]), "the light map colours the walls");
        if let Some(path) = std::env::var_os("MAO_WELD_DUMP") {
            let mut body = Vec::new();
            let mut total = 0usize;
            for room in &rooms.rooms {
                total += dump_weld_scenario(&grid, room, &pieces, &mut body);
                // a room boundary: a tile record with begin = u32::MAX, then the light map's colour count and our total
                body.extend_from_slice(&u32::MAX.to_le_bytes());
                body.extend_from_slice(&((room.light.len() / 2) as u32).to_le_bytes());
                body.extend_from_slice(&(lay_room(&grid, room, &pieces).0.len() as u32).to_le_bytes());
            }
            let mut out = (total as u32).to_le_bytes().to_vec();
            out.extend_from_slice(&body);
            std::fs::write(&path, out).unwrap();
        }
    }

    #[test]
    fn a_door_stands_at_its_cells_side_and_a_point_there_finds_it() {
        let grid = grid(8, 8, vec![0; 64]);
        // a 4 x 2 room at (100, 0, 200): cell 5 is column 1 of the second row; side 1 is its far x edge
        let mut room = Room { flags: 0, rect: [0, 0, 4, 2], position: [100.0, 0.0, 200.0], links: vec![(2, 5 << 2 | 1)], name: String::new(), water: Vec::new(), light: Vec::new(), attractors: Vec::new() };
        let door = room.doors().next().unwrap();
        assert_eq!(door, Door { room: Some(2), cell: 5, side: 1 });
        // odd width 3: columns at -3, -1, 1, 3; rows at -1, 1 (odd height 1): cell 5 is centred at (-1, 1), the door 0.999 further in x
        let (at, facing) = room.door_place(&grid, door);
        assert!((at[0] - 99.999).abs() < 1e-3 && (at[2] - 201.0).abs() < 1e-3, "{at:?}");
        assert_eq!(facing, 1);
        assert_eq!(room.door_at(&grid, 99.5, 201.5), Some((0, door)));
        assert_eq!(room.door_at(&grid, 97.0, 201.5), None);
        // turned a quarter: (dx, dz) -> (dz, -dx), the facing one further
        room.flags = 1;
        let (at, facing) = room.door_place(&grid, door);
        assert!((at[0] - 101.0).abs() < 1e-3 && (at[2] - 200.001).abs() < 1e-3, "{at:?}");
        assert_eq!(facing, 2);
    }

    #[test]
    fn a_room_contains_points_between_its_floor_and_roof() {
        let mut grid = grid(4, 4, vec![0; 16]);
        grid.type_heights = vec![0.0, 6.0];
        let room = Room { flags: 0, rect: [0, 0, 2, 2], position: [10.0, 5.0, 20.0], links: Vec::new(), name: String::new(), water: Vec::new(), light: Vec::new(), attractors: Vec::new() };
        let rooms = RoomPlayfield { number: 1, name: String::new(), tilemap: 1, rooms: vec![room] };
        // the floor is at the room's height (its lowest cell), the roof 6 above
        assert!(rooms.rooms[0].contains(&grid, [10.0, 5.0, 20.0]));
        assert!(rooms.rooms[0].contains(&grid, [10.0, 4.6, 20.0]));
        assert!(!rooms.rooms[0].contains(&grid, [10.0, 4.4, 20.0]));
        assert!(rooms.rooms[0].contains(&grid, [10.0, 11.4, 20.0]));
        assert!(!rooms.rooms[0].contains(&grid, [10.0, 11.6, 20.0]));
        assert!(!rooms.rooms[0].contains(&grid, [13.0, 5.0, 20.0]), "outside the two cells");
        assert_eq!(rooms.room_at(&grid, [10.0, 5.0, 20.0], None), Some(0));
        assert_eq!(rooms.room_at(&grid, [10.0, 5.0, 20.0], Some(0)), Some(0));
        assert_eq!(rooms.room_at(&grid, [30.0, 5.0, 20.0], Some(0)), None);
    }

    #[test]
    fn doors_that_face_each_other_are_linked() {
        // two 2 x 2 rooms side by side along x: room 0 at x 0..4 with a door on cell 1's far x side, room 1 at x 4..8 with
        // a door on cell 0's near x side; a third door that meets nothing is a way out
        let a = Room { flags: 0, rect: [0, 0, 2, 2], position: [2.0, 0.0, 2.0], links: vec![(0xffff, 1 << 2 | 1), (0xffff, 0 << 2 | 3)], name: String::new(), water: Vec::new(), light: Vec::new(), attractors: Vec::new() };
        let b = Room { flags: 0, rect: [0, 0, 2, 2], position: [6.0, 0.0, 2.0], links: vec![(7, 0 << 2 | 3)], name: String::new(), water: Vec::new(), light: Vec::new(), attractors: Vec::new() };
        let mut rooms = RoomPlayfield { number: 1, name: String::new(), tilemap: 1, rooms: vec![a, b] };
        rooms.connect_doors(&grid(8, 8, vec![0; 64]));
        let doors: Vec<Vec<Door>> = rooms.rooms.iter().map(|r| r.doors().collect()).collect();
        assert_eq!(doors[0][0], Door { room: Some(1), cell: 1, side: 1 });
        assert_eq!(doors[0][1], Door { room: None, cell: 0, side: 3 });
        assert_eq!(doors[1][0], Door { room: Some(0), cell: 0, side: 3 });
    }

    /// With `MAO_GAME`: in every room playfield, a door that opens into another room meets a door of that room opening back,
    /// within reach — which also checks the quarter-turn sense on every room, not just the one shop's booths.
    #[test]
    fn every_doorway_has_its_two_sides() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        use crate::resource::{Id, ResourceDatabase};
        let db = ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap();
        let (mut doors, mut unmatched, mut playfields, mut old_maps) = (0usize, Vec::new(), 0usize, Vec::new());
        for pf in crate::playfield::all(&db) {
            let Some(object) = db.get(Id { kind: KIND, instance: pf.number }).ok().flatten() else { continue };
            let Ok(Some(rooms)) = parse(&object) else { continue };
            let Some(map) = db.get(Id { kind: 0xf4249, instance: rooms.tilemap }).ok().flatten().and_then(|o| crate::tilemap::parse_new(&o).ok()) else {
                old_maps.push(pf.number);
                continue;
            };
            if &map.tag != b"GNDA" {
                old_maps.push(pf.number);
            }
            let Some(grid) = Grid::new(&map) else { continue };
            playfields += 1;
            for (i, room) in rooms.rooms.iter().enumerate() {
                for door in room.doors() {
                    // (a door onto the room itself is an opening in it, not a way to another room: the generator skips them too)
                    let Some(other) = door.room.filter(|&o| o as usize != i) else { continue };
                    doors += 1;
                    let (at, facing) = room.door_place(&grid, door);
                    let back = rooms.rooms.get(other as usize).and_then(|o| o.doors().find(|d| d.room == Some(i as u16) && {
                        let (bt, bf) = o.door_place(&grid, *d);
                        (bt[0] - at[0]).abs() < DOOR_REACH && (bt[2] - at[2]).abs() < DOOR_REACH && bf == (facing + 2) & 3
                    }));
                    if back.is_none() && unmatched.len() < 24 {
                        let nearest = rooms.rooms.get(other as usize).map(|o| o.doors().map(|d| { let (bt, bf) = o.door_place(&grid, d); (((bt[0] - at[0]).powi(2) + (bt[2] - at[2]).powi(2)).sqrt(), bt[1] - at[1], bf, d.room) }).fold((f32::MAX, 0.0, 0u8, None), |a, b| if b.0 < a.0 { b } else { a }));
                        unmatched.push(format!("pf {} room {i} {:?} rect {:?} turn {} door {door:?} at {at:?} facing {facing}: room {other} ({:?}, turn {}) nearest door {nearest:?}", pf.number, room.name, room.rect, room.turn(), rooms.rooms[other as usize].rect, rooms.rooms[other as usize].turn()));
                    }
                    if back.is_none() {
                        unmatched.push(String::new());
                    }
                }
            }
        }
        let missing = unmatched.len();
        for line in unmatched.iter().filter(|l| !l.is_empty()) {
            eprintln!("{line}");
        }
        eprintln!("{playfields} room playfields, {doors} doors into other rooms, {missing} without a matching door back");
        assert!(doors > 1000 && missing * 100 < doors, "{missing} of {doors} doors unmatched");
        // (the old `CHGA` tile-maps, whose branch of the cell constructor is not ported: no room playfield has one)
        assert!(old_maps.is_empty(), "room playfields on a tile-map that is not GNDA: {old_maps:?}");
    }

    /// With `MAO_GAME`: every room playfield's tile-map has its `HSTA` heights (whose size word, counting the shorts alone,
    /// once hid them: every room was 8 high), one for each cell type it uses.
    #[test]
    fn every_room_tilemap_has_a_height_for_each_cell_type() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        use crate::resource::{Id, ResourceDatabase};
        let db = ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap();
        let (mut seen, mut maps) = (std::collections::BTreeSet::new(), 0usize);
        for pf in crate::playfield::all(&db) {
            let Some(object) = db.get(Id { kind: KIND, instance: pf.number }).ok().flatten() else { continue };
            let Ok(Some(rooms)) = parse(&object) else { continue };
            if !seen.insert(rooms.tilemap) {
                continue;
            }
            let Some(map) = db.get(Id { kind: 0xf4249, instance: rooms.tilemap }).ok().flatten().and_then(|o| crate::tilemap::parse_new(&o).ok()) else { continue };
            let Some(grid) = Grid::new(&map) else { continue };
            maps += 1;
            assert_eq!(grid.type_heights.len(), map.tile_types.len(), "tile-map {}", rooms.tilemap);
            let used = grid.cells.iter().map(|c| (c & 0x7f) as usize).max().unwrap_or(0);
            assert!(used < grid.type_heights.len(), "tile-map {}: type {used} of {}", rooms.tilemap, grid.type_heights.len());
        }
        assert!(maps > 50, "{maps}");
    }
}
