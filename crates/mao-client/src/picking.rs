//! What the mouse points at in the world and what its clicks do there: N3.dll's `n3Camera_t` and GUI.dll's
//! `ActionViewMouseHandler_c`.
//!
//! **The line.** `n3Camera_t::SetMousePos` (0x10020571) runs a line from the eye through the mouse, cut short where it
//! first meets the ground or a surface of the playfield (FUN_1001fe47: `viewer.rs`, with `Zones::line` and the terrain).
//! Its length is the view's; here [`LENGTH`], past anything [`GATHER`] lets in.
//!
//! **The list.** At most ten times a second ([`REBUILT`], `n3Playfield_t::RunCameraSelectionCollChecks` 0x1000d8d1) every
//! dynel within [`GATHER`] of the eye is tried against the line (FUN_10020a3c, `n3VisualDynel_t::FineCollisionCheck`
//! 0x10019452) and those it meets are kept, nearest first ([`on_line`]). **One's own character is one of them like any
//! other**, and is left out only in the first person.
//!
//! **The shapes** ([`Shape`]). A character (`VisualCATMesh_t::IsLineIntersecting`, DisplaySystem 0x10013a5c in the
//! drop-in's reading) is tried first by the meshes hung on its body, each a mesh of its own met by its triangles: the
//! head, a helmet, shoulder pads, a backpack, what the hands hold ([`BodyMesh::worn_hit`]). A hit there writes no
//! distance, and the list's entry keeps the 0 it began with (FUN_1000fc2b), so **a character met by something it wears
//! or holds is first on the line**, before anything nearer. Else the body: the box the posed vertices of its CAT mesh
//! fill in the mesh's own axes (randy31's `RCATMesh` line test, [`ray_box`]), and with the option
//! `BoundingBoxTargeting` off (it is on by default) the box and then the first triangle of the posed body that faces
//! the line ([`BodyMesh::skin_hit`]). A built-in object is met by the triangles of its mesh that face the line
//! ([`PickMesh::hit`], `VisualMesh_t::IsLineIntersecting`), each of its parts where its animation has it now
//! ([`PickMesh::posed`]: the function takes every mesh under the frame by its world matrix, shown or not), so an open
//! door's leaves are met where they hang open. Anything whose mesh is not known here is still a [`Shape::Post`], the
//! upright cylinder everything used to be.
//!
//! **The clicks** ([`left_click`], [`right_click`], [`double_click`]; FUN_1002cfac on the button's release, FUN_1002ce31
//! on its press). All of them act on what is under the pointer, [`Reference`], which keeps the last thing pointed at for
//! half a second (`InputConfig_t::SetCurrentReference` 0x1001a191), and nothing happens over nothing.
//!
//! **What is not there for the mouse** (`IsVisible`, the dynel's vtable +0x8c, asked before the shape). A character's
//! is `n3VisualDynel_t`'s flag alone; an item's (`SimpleItem_t` and the classes on it: doors, chests, corpses, booths,
//! machines) is [`item_visible`], by its owner, organization and side.
//!
//! Not ported: `n3VisualDynel_t`'s visibility flag itself (who clears it was not read), `Mine_t`'s rule (FUN_10085d03:
//! a mine not yet shown is there only for its owner), and the camera mode (0x39) in which nothing is pointed at.

use std::sync::Arc;
use std::time::{Duration, Instant};

use mao_formats::model::{Matrix, Model, Part};

/// How far from the eye a dynel may stand to be tried (`n3Playfield_t::RunCameraSelectionCollChecks`' float 0x1003ce54).
pub const GATHER: f32 = 200.0;
/// The line's length before the ground cuts it.
pub const LENGTH: f32 = 250.0;
/// How often the list is made, in seconds (its double 0x1003c890).
pub const REBUILT: f32 = 0.1;
/// How long what was last pointed at stays under the pointer when the pointer has left it (`SetCurrentReference`).
pub const MEMORY: Duration = Duration::from_millis(500);
/// How far the mouse may go while a button is down for its release still to be a click (GUI.dll's float 0x101aeafc): the
/// mouse's counts over 1000 (`InputConfig_t::FrameProcess`, the double 0x101ade10), summed.
pub const CLICK_TRAVEL: f32 = 0.02;

type V = [f32; 3];

fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn length(a: V) -> f32 {
    dot(a, a).sqrt()
}

fn scaled(a: V, k: f32) -> V {
    [a[0] * k, a[1] * k, a[2] * k]
}

fn transform(m: &Matrix, p: V) -> V {
    [p[0] * m[0] + p[1] * m[4] + p[2] * m[8] + m[12], p[0] * m[1] + p[1] * m[5] + p[2] * m[9] + m[13], p[0] * m[2] + p[1] * m[6] + p[2] * m[10] + m[14]]
}

/// The inverse of a placing matrix (rows: three axes and the place).
pub fn invert(m: &Matrix) -> Matrix {
    let (a, b, c) = ([m[0], m[1], m[2]], [m[4], m[5], m[6]], [m[8], m[9], m[10]]);
    let (bc, ca, ab) = (cross(b, c), cross(c, a), cross(a, b));
    let det = dot(a, bc);
    let k = if det != 0.0 { 1.0 / det } else { 0.0 };
    let mut out = [0.0; 16];
    for (i, row) in [[bc[0], ca[0], ab[0]], [bc[1], ca[1], ab[1]], [bc[2], ca[2], ab[2]]].into_iter().enumerate() {
        out[i * 4] = row[0] * k;
        out[i * 4 + 1] = row[1] * k;
        out[i * 4 + 2] = row[2] * k;
    }
    out[15] = 1.0;
    let t = transform(&out, [m[12], m[13], m[14]]);
    (out[12], out[13], out[14]) = (-t[0], -t[1], -t[2]);
    out
}

/// One of a mesh's parts: the sphere round it and its triangles, in the mesh's own space.
#[derive(Debug)]
pub struct MeshPart {
    centre: V,
    radius: f32,
    triangles: Vec<[V; 3]>,
}

/// A built-in object's mesh for the mouse.
#[derive(Debug, Default)]
pub struct PickMesh {
    parts: Vec<MeshPart>,
}

/// Whether a line from `from` along `along` (its whole length, squared `long2`) may meet what a sphere holds, as
/// `VisualMesh_t::IsLineIntersecting` asks before a mesh's triangles: the line passes within the radius, the centre's
/// foot on it is no farther than the length and the radius, and the centre is not behind the start.
fn sphere_ahead(from: V, along: V, long2: f32, centre: V, radius: f32) -> bool {
    let relative = sub(from, centre);
    let across = cross(relative, along);
    if dot(across, across) / long2 > radius * radius {
        return false;
    }
    let projection = scaled(along, dot(relative, along) / long2);
    length(projection) < long2.sqrt() + radius && dot(projection, along) < 0.0
}

/// The first triangle, in the order given, that faces the line from `from` along `along` and that the line crosses at
/// or before its end: how far along it, as a part of its length (randy31's mesh `IsRayIntersecting` asked for the first
/// hit, and `RCATMesh`'s FUN for its triangles: the same test, with no lower bound, so a triangle behind the start
/// counts).
fn first_facing(from: V, along: V, triangles: impl Iterator<Item = [V; 3]>) -> Option<f32> {
    for [a, b, c] in triangles {
        let normal = cross(sub(b, a), sub(c, b));
        let facing = dot(along, normal);
        if facing >= 0.0 {
            continue;
        }
        let t = dot(sub(a, from), normal) / facing;
        let p = [from[0] + along[0] * t, from[1] + along[1] * t, from[2] + along[2] * t];
        let first = cross(sub(b, a), sub(p, a));
        if dot(first, cross(sub(c, b), sub(p, b))) < 0.0 || dot(cross(sub(a, c), sub(p, c)), first) < 0.0 || t.is_nan() || t > 1.0 {
            continue;
        }
        return Some(t);
    }
    None
}

impl PickMesh {
    pub fn of(model: &Model) -> PickMesh {
        PickMesh::posed(model.parts.iter().map(|p| (p, p.world)))
    }

    /// Of parts each under a matrix of its own: an animated model's as its animation has them at a moment
    /// (`Animated::world_at`), which is where `VisualMesh_t::IsLineIntersecting` finds them (each mesh under the frame
    /// by its world matrix; the walk does not ask whether a mesh is shown).
    pub fn posed<'a>(parts: impl Iterator<Item = (&'a Part, Matrix)>) -> PickMesh {
        let parts = parts
            .filter(|(p, _)| !p.indices.is_empty())
            .map(|(part, world)| {
                let points: Vec<V> = part.vertices.iter().map(|v| transform(&world, v.position)).collect();
                let (centre, radius) = mao_formats::bounds::sphere(&points);
                let triangles = part.indices.chunks_exact(3).filter_map(|t| Some([*points.get(t[0] as usize)?, *points.get(t[1] as usize)?, *points.get(t[2] as usize)?])).collect();
                MeshPart { centre, radius, triangles }
            })
            .collect();
        PickMesh { parts }
    }

    /// `VisualMesh_t::IsLineIntersecting`: part after part, the line must pass through the part's sphere with the sphere
    /// ahead of it, and then the first triangle (in the mesh's order, not the nearest: randy31's `IsRayIntersecting` as
    /// the function asks it) that faces the line and that it crosses before its end is the hit. The distance along it.
    pub fn hit(&self, from: V, to: V) -> Option<f32> {
        let along = sub(to, from);
        let long2 = dot(along, along);
        if long2 == 0.0 {
            return None;
        }
        for part in &self.parts {
            if !sphere_ahead(from, along, long2, part.centre, part.radius) {
                continue;
            }
            if let Some(t) = first_facing(from, along, part.triangles.iter().copied()) {
                return Some(length(scaled(along, t)));
            }
        }
        None
    }
}

/// A character's posed meshes for the mouse: the CAT mesh's and each one hung on the body (`blobshadow::Posed`, which
/// holds the drawn parts' own geometry; the line is tried against it without the whole copy a shell takes).
#[derive(Clone, Debug, Default)]
pub struct BodyMesh {
    pub posed: crate::blobshadow::Posed,
}

/// A point of this client's world (Z up) in the game's (Y up), whose handedness the triangles' facing is told in.
fn game(p: V) -> V {
    [p[0], p[2], p[1]]
}

/// The triangles `indices` makes of `points`.
fn triangles<'a>(points: &'a [V], indices: &'a [u16]) -> impl Iterator<Item = [V; 3]> + 'a {
    indices.chunks_exact(3).filter_map(|t| Some([*points.get(t[0] as usize)?, *points.get(t[1] as usize)?, *points.get(t[2] as usize)?]))
}

impl BodyMesh {
    /// A piece's points in the game's axes.
    fn points(&self, piece: &crate::blobshadow::Piece) -> Vec<V> {
        piece.vertices.iter().map(|v| game(self.posed.at(piece, v.position))).collect()
    }

    /// `VisualCATMesh_t::IsLineIntersecting`'s first part: whether the line (world, Z up) meets one of the meshes hung on
    /// the body, each tried as `VisualMesh_t::IsLineIntersecting` tries a mesh (its sphere, then its triangles that
    /// face the line; no distance is asked for). The sphere is made of the posed vertices here, where the original has
    /// the mesh's own.
    pub fn worn_hit(&self, from: V, to: V) -> bool {
        let (from, to) = (game(from), game(to));
        let along = sub(to, from);
        let long2 = dot(along, along);
        if long2 == 0.0 {
            return false;
        }
        self.posed.worn().iter().filter(|piece| !piece.indices.is_empty()).any(|piece| {
            let points = self.points(piece);
            let (centre, radius) = mao_formats::bounds::sphere(&points);
            sphere_ahead(from, along, long2, centre, radius) && first_facing(from, along, triangles(&points, &piece.indices)).is_some()
        })
    }

    /// `RCATMesh`'s line test past its box, as it is asked with `BoundingBoxTargeting` off (randy31 FUN_10056599): the
    /// first triangle of the posed body, list after list, that faces the line and that it crosses at or before its end;
    /// how far along, as a part of the line's length. (The original passes over a list whose vertices' box the line
    /// misses: no triangle of such a list can be crossed.)
    pub fn skin_hit(&self, from: V, to: V) -> Option<f32> {
        let (from, to) = (game(from), game(to));
        let along = sub(to, from);
        self.posed.skin().iter().find_map(|piece| first_facing(from, along, triangles(&self.points(piece), &piece.indices)))
    }
}

/// What an item's `IsVisible` reads of it (Gamecode FUN_10088598): its `MoreFlags` (stat 177) and `OwnerInstance`
/// (433), each None while the item has no such stat, its organization (5, `Clan`), its side (33) and its side on a
/// battle station (668).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ItemSight {
    pub more_flags: Option<i64>,
    pub owner: Option<i64>,
    pub clan: i64,
    pub side: i64,
    pub station_side: i64,
}

/// One's own facts the same check reads: the character's instance, organization, side and battle station side, and
/// whether the playfield is a battle station (`n3Playfield_t::IsBattleStation`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OwnSight {
    pub instance: i64,
    pub clan: i64,
    pub side: i64,
    pub station_side: i64,
    pub battle_station: bool,
}

/// `IsVisible` of `SimpleItem_t` and the classes on it (Gamecode FUN_10088598, the vtable's +0x8c of `Door_t`,
/// `Chest_t`, `Corpse_t`, `VendingMachine_t`, `QuestBooth_t`, `WeaponItem_t` ...), which the mouse's list asks before
/// the shape (FUN_10020a3c): whether the item is there for this player. An item with both `OwnerInstance` and
/// `MoreFlags` is, by the flags: 0x40 its owner's alone (an owner of 0 is anyone), 0x80 its organization's alone (0
/// anyone), 0x100 its side's alone (a side of 0 anyone; on a battle station the station's sides, and 0 is a side like
/// another). **The function keeps the flags and each value it reads in one place**: after the owner's instance has
/// been read (not 0, and one's own) the next two bits are tested in that number, and after the organization's the
/// last in that; so an item of flag 0x40 with an owner is its organization's alone only when the owner's instance has
/// bit 0x80. Ported as it is. No item template has `OwnerInstance`: it is the server's to give, and 18 templates have
/// one of the flags (16 battle station mines 0x100, two alien items 0x40; `statmask`, an example in mao-formats).
pub fn item_visible(item: &ItemSight, own: &OwnSight) -> bool {
    let (Some(flags), Some(owner)) = (item.more_flags, item.owner) else { return true };
    let mut word = flags;
    if word & 0x40 != 0 {
        word = owner;
        if word != 0 && word != own.instance {
            return false;
        }
    }
    if word & 0x80 != 0 {
        word = item.clan;
        if word != 0 && word != own.clan {
            return false;
        }
    }
    if word & 0x100 != 0 {
        return if own.battle_station { item.station_side == own.station_side } else { item.side == 0 || item.side == own.side };
    }
    true
}

/// randy31's FUN for `RCATMesh`'s bounds (`catmesh.rs` `ray_box`): where a line from `from` along the unit `along` enters
/// the box; `from` itself when it starts inside.
pub fn ray_box(from: V, along: V, lo: V, hi: V) -> Option<V> {
    let (mut side, mut plane, mut inside) = ([false; 3], [0.0; 3], true);
    for c in 0..3 {
        if lo[c] > from[c] {
            (plane[c], side[c], inside) = (lo[c], true, false);
        } else if hi[c] < from[c] {
            (plane[c], side[c], inside) = (hi[c], true, false);
        }
    }
    if inside {
        return Some(from);
    }
    let t: [f32; 3] = std::array::from_fn(|c| if side[c] && along[c] != 0.0 { (plane[c] - from[c]) / along[c] } else { -1.0 });
    let which = (1..3).fold(0, |w, c| if t[c] > t[w] { c } else { w });
    if t[which] < 0.0 {
        return None;
    }
    let mut hit = [0.0; 3];
    for c in 0..3 {
        hit[c] = if c == which { plane[c] } else { along[c] * t[which] + from[c] };
        if c != which && (lo[c] > hit[c] || hi[c] < hit[c]) {
            return None;
        }
    }
    Some(hit)
}

/// Where the line from `from` along the unit `along` first meets an upright cylinder.
fn post_hit(from: V, along: V, feet: V, r: f32, h: f32) -> Option<f32> {
    let (ox, oy) = (from[0] - feet[0], from[1] - feet[1]);
    let a = along[0] * along[0] + along[1] * along[1];
    let mut best: Option<f32> = None;
    let mut take = |t: f32| {
        if t > 0.0 && best.is_none_or(|b| t < b) {
            best = Some(t);
        }
    };
    // the side
    if a > 1e-9 {
        let b = 2.0 * (ox * along[0] + oy * along[1]);
        let c = ox * ox + oy * oy - r * r;
        let disc = b * b - 4.0 * a * c;
        if disc >= 0.0 {
            for t in [(-b - disc.sqrt()) / (2.0 * a), (-b + disc.sqrt()) / (2.0 * a)] {
                let z = from[2] + t * along[2];
                if z >= feet[2] && z <= feet[2] + h {
                    take(t);
                }
            }
        }
    }
    // the top and the bottom
    if along[2].abs() > 1e-9 {
        for cap in [feet[2], feet[2] + h] {
            let t = (cap - from[2]) / along[2];
            let (x, y) = (ox + t * along[0], oy + t * along[1]);
            if x * x + y * y <= r * r {
                take(t);
            }
        }
    }
    best
}

/// What the line is tried against (see the module's text). The matrices take the world (Z up) into the shape's own space.
#[derive(Clone, Debug)]
pub enum Shape {
    /// A character: its box in the mesh's own axes; its posed meshes where they are known (`mesh`); `boxed` the option
    /// `BoundingBoxTargeting`.
    Body { to_mesh: Matrix, lo: V, hi: V, mesh: Option<Arc<BodyMesh>>, boxed: bool },
    Mesh { mesh: Arc<PickMesh>, to_mesh: Matrix },
    Post { feet: V, radius: f32, height: f32 },
}

impl Shape {
    /// How far along the line from `from` to `to` (world, Z up) it is met; in the shape's own measure, as the original's
    /// numbers are.
    pub fn hit(&self, from: V, to: V) -> Option<f32> {
        match self {
            Shape::Body { to_mesh, lo, hi, mesh, boxed } => {
                // (what it wears or holds: no distance is written, and the list's 0 stays)
                if mesh.as_ref().is_some_and(|m| m.worn_hit(from, to)) {
                    return Some(0.0);
                }
                let (a, b) = (transform(to_mesh, from), transform(to_mesh, to));
                let d = sub(b, a);
                let long = length(d);
                if long == 0.0 {
                    return None;
                }
                let entry = ray_box(a, scaled(d, 1.0 / long), *lo, *hi)?;
                let at = length(sub(a, entry));
                if long < at {
                    return None;
                }
                match mesh {
                    Some(m) if !*boxed => m.skin_hit(from, to).map(|t| t * long),
                    _ => Some(at),
                }
            }
            Shape::Mesh { mesh, to_mesh } => mesh.hit(transform(to_mesh, from), transform(to_mesh, to)),
            Shape::Post { feet, radius, height } => {
                let d = sub(to, from);
                let long = length(d);
                if long == 0.0 {
                    return None;
                }
                post_hit(from, scaled(d, 1.0 / long), *feet, *radius, *height).filter(|t| *t <= long)
            }
        }
    }
}

/// Something the mouse can point at.
#[derive(Clone, Debug)]
pub struct Pickable {
    pub kind: u32,
    pub id: u32,
    /// Where it stands (world, Z up).
    pub at: V,
    pub shape: Shape,
    /// One's own character.
    pub own: bool,
    /// What the pointer over it shows (`crate::pointer::world`).
    pub class: Class,
}

/// What a thing under the pointer is, for the pointer's look (GUI.dll `InputConfig_t::CheckObjectUnderMouse`, 0x1001a33f):
/// the facts of the thing and of oneself it reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Class {
    /// Nothing to show (identity types 0 and 0x9c52, and 0x9c47, which only marks the press).
    #[default]
    Nothing,
    /// One's own character.
    Own,
    /// A non-player character: `friendly` its state flags (stat 224) have 0x20000000, `talks` its flags (stat 0) have 2 in
    /// bits 22 and 23.
    Npc { friendly: bool, talks: bool },
    /// Another player: `mate` in one's team (stat 6, the team, the same and not 0), `same_side` its side (stat 33) one's
    /// own, `vulnerable` its state flags have 0x4000001 or `N3Msg_HasVulnerableFightMode` holds.
    Player { mate: bool, same_side: bool, vulnerable: bool },
    /// Anything else: its `Can` stat (30), where it is known.
    Thing { can: Option<i64> },
}

/// The list: everything within [`GATHER`] of `from` that the line meets, nearest first; one's own character is left out
/// in the first person (FUN_10020a3c: the camera's mode 0).
pub fn on_line(pickables: &[Pickable], from: V, to: V, first_person: bool) -> Vec<(u32, u32)> {
    let mut met: Vec<(f32, (u32, u32))> = pickables
        .iter()
        .filter(|p| !(p.own && first_person) && length(sub(p.at, from)) < GATHER)
        .filter_map(|p| Some((p.shape.hit(from, to)?, (p.kind, p.id))))
        .collect();
    met.sort_by(|a, b| a.0.total_cmp(&b.0));
    met.into_iter().map(|m| m.1).collect()
}

/// `n3Camera_t::GetNextTarget` (0x10020723), asked with the selected target: the one after it on the line, round to the
/// first again, or the first when the selected one is not on it. So a second click in the same place takes what stands
/// behind the first.
pub fn next_on_line(line: &[(u32, u32)], selected: Option<u32>) -> Option<(u32, u32)> {
    match selected.and_then(|s| line.iter().position(|l| l.1 == s)) {
        Some(at) => line.get((at + 1) % line.len()).copied(),
        None => line.first().copied(),
    }
}

/// `n3Camera_t::GetObjectUnderColLine` (0x1002069c): the selected target when the line meets it, else the first on it.
pub fn under_line(line: &[(u32, u32)], selected: Option<u32>) -> Option<(u32, u32)> {
    selected.and_then(|s| line.iter().copied().find(|l| l.1 == s)).or_else(|| line.first().copied())
}

/// What is under the pointer (`InputConfig_t` +0xb0), kept as `SetCurrentReference` keeps it.
#[derive(Debug, Default)]
pub struct Reference {
    shown: Option<(u32, u32)>,
    kept: Option<(u32, u32)>,
    since: Option<Instant>,
}

impl Reference {
    pub fn set(&mut self, under: Option<(u32, u32)>, now: Instant) {
        match under {
            Some(_) => (self.shown, self.kept, self.since) = (under, under, Some(now)),
            None if self.since.is_none_or(|s| now.duration_since(s) > MEMORY) => (self.shown, self.kept) = (None, None),
            None => self.shown = self.kept,
        }
    }

    pub fn get(&self) -> Option<(u32, u32)> {
        self.shown
    }
}

/// The mouse in the world: the list, when it was last made, and what is under the pointer.
#[derive(Debug, Default)]
pub struct Pointer {
    pub line: Vec<(u32, u32)>,
    pub under: Reference,
    made: Option<Instant>,
    /// The left button's last press, for a double click.
    pressed: Option<(Instant, (f64, f64))>,
}

impl Pointer {
    /// Whether it is time to make the list again.
    pub fn due(&mut self, now: Instant) -> bool {
        let due = self.made.is_none_or(|made| now.duration_since(made).as_secs_f32() > REBUILT);
        if due {
            self.made = Some(now);
        }
        due
    }

    /// The left button went down at `at`: whether this is the second press of a double click. The original has the event
    /// from the window system (`NewGuiSpot_t::CheckHotSpot`'s event 3); here Windows' own defaults, half a second and a
    /// box four pixels across, and a third press starts afresh.
    pub fn second_press(&mut self, now: Instant, at: (f64, f64)) -> bool {
        let second = self.pressed.is_some_and(|(when, from)| now.duration_since(when) <= Duration::from_millis(500) && (at.0 - from.0).abs() <= 2.0 && (at.1 - from.1).abs() <= 2.0);
        self.pressed = (!second).then_some((now, at));
        second
    }
}

/// What a click in the world asks of the game.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Deed {
    /// A left click: the thing becomes the target.
    #[default]
    Select,
    /// A window's "use" of a thing: it becomes the target and is used.
    SelectAndUse,
    /// A right click: used, the target stays (`N3Msg_DefaultActionOnDynel` on a character, else `N3Msg_UseItem`).
    Use,
    /// A double click's `N3Msg_DefaultActionOnDynel`.
    Default,
    /// Ctrl + left click on a character: it becomes the target and the fight goes to it (`N3Msg_SwitchTarget`).
    Switch,
    /// Shift + left click: its info page.
    Info,
}

impl Deed {
    /// Whether it makes the thing the target.
    pub fn selects(self) -> bool {
        matches!(self, Deed::Select | Deed::SelectAndUse | Deed::Switch)
    }
}

/// Whether the deed uses the thing. `N3Msg_DefaultActionOnDynel` (Gamecode 0x1002939b) does nothing to one's own
/// character, and of anything but a character it takes only what its `Can` stat (30) says can be got (bit 0) or used
/// (bit 3); a right click on such a thing is a plain use (FUN_1002cfac). `can` is none where the thing's stats are not
/// known here.
pub fn uses(deed: Deed, character: bool, own: bool, can: Option<i64>) -> bool {
    match deed {
        Deed::SelectAndUse => true,
        Deed::Use => !(character && own),
        Deed::Default if character => !own,
        Deed::Default => can.is_none_or(|c| c & 9 != 0),
        _ => false,
    }
}

/// The left button's release (FUN_1002cfac): with Ctrl on a character the fight goes to it, with Shift the info page,
/// else the next on the line (what is under the pointer when the list has nothing). Alt is not looked at.
pub fn left_click(line: &[(u32, u32)], selected: Option<u32>, under: Option<(u32, u32)>, ctrl: bool, shift: bool) -> Option<((u32, u32), Deed)> {
    let under = under?;
    Some(if ctrl && under.0 == mao_net::n3::CHARACTER {
        (under, Deed::Switch)
    } else if shift {
        (under, Deed::Info)
    } else {
        (next_on_line(line, selected).unwrap_or(under), Deed::Select)
    })
}

/// The right button's release (FUN_1002cfac): what is under the pointer is used, whatever the keys.
pub fn right_click(under: Option<(u32, u32)>) -> Option<((u32, u32), Deed)> {
    under.map(|u| (u, Deed::Use))
}

/// A double click's second press (FUN_1002ce31): the default action on what is under the pointer, unless that is one's
/// own character or the option `DoubleclickAction` is off. (The release that follows is a click as any other.)
pub fn double_click(under: Option<(u32, u32)>, own: Option<u32>, option: bool) -> Option<((u32, u32), Deed)> {
    under.filter(|u| option && Some(u.1) != own).map(|u| (u, Deed::Default))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn post(id: (u32, u32), x: f32, y: f32, radius: f32, height: f32, own: bool) -> Pickable {
        Pickable { kind: id.0, id: id.1, at: [x, y, 0.0], shape: Shape::Post { feet: [x, y, 0.0], radius, height }, own, class: Class::default() }
    }

    #[test]
    fn a_line_meets_the_near_side_of_a_post() {
        let shape = Shape::Post { feet: [0.0; 3], radius: 0.5, height: 2.0 };
        // from 10 m west at chest height, looking east at a 0.5 m cylinder 2 m tall
        assert!((shape.hit([-10.0, 0.0, 1.0], [10.0, 0.0, 1.0]).unwrap() - 9.5).abs() < 1e-4);
        // over its top, behind the start, short of it: missed
        assert!(shape.hit([-10.0, 0.0, 3.0], [10.0, 0.0, 3.0]).is_none());
        assert!(shape.hit([10.0, 0.0, 1.0], [20.0, 0.0, 1.0]).is_none());
        assert!(shape.hit([-10.0, 0.0, 1.0], [-5.0, 0.0, 1.0]).is_none());
        // looking down on it: its top
        assert!((shape.hit([0.1, 0.0, 10.0], [0.1, 0.0, -10.0]).unwrap() - 8.0).abs() < 1e-4);
    }

    /// A character's box stands in its own axes: a body turned a quarter is met on its other side.
    #[test]
    fn a_body_is_met_by_its_box_as_it_is_turned() {
        // (a body 2 wide along its own x, 0.5 deep, 2 tall, standing at (10, 0) and turned a quarter: its x along the world's y)
        let place: Matrix = [0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 10.0, 0.0, 0.0, 1.0];
        let shape = Shape::Body { to_mesh: invert(&place), lo: [-1.0, -0.25, 0.0], hi: [1.0, 0.25, 2.0], mesh: None, boxed: true };
        // from the west it is 0.25 deep, so met at 9.75; and it is wide along y
        assert!((shape.hit([0.0, 0.8, 1.0], [20.0, 0.8, 1.0]).unwrap() - 9.75).abs() < 1e-3);
        assert!(shape.hit([0.0, 1.2, 1.0], [20.0, 1.2, 1.0]).is_none());
        // over its head; short of it
        assert!(shape.hit([0.0, 0.0, 2.5], [20.0, 0.0, 2.5]).is_none());
        assert!(shape.hit([0.0, 0.0, 1.0], [5.0, 0.0, 1.0]).is_none());
        // a line that starts inside it meets it at once
        assert_eq!(shape.hit([10.0, 0.0, 1.0], [20.0, 0.0, 1.0]), Some(0.0));
    }

    #[test]
    fn a_placing_matrix_is_undone() {
        let m: Matrix = [0.0, 2.0, 0.0, 0.0, -2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 2.0, 0.0, 3.0, 4.0, 5.0, 1.0];
        let back = transform(&invert(&m), transform(&m, [1.0, 2.0, 3.0]));
        assert!(length(sub(back, [1.0, 2.0, 3.0])) < 1e-5, "{back:?}");
    }

    /// Only the triangle's front is met, and the first in the mesh's order.
    #[test]
    fn a_mesh_is_met_on_the_faces_towards_the_line() {
        // (two squares' halves across the x axis, at x 1 and x 3, their fronts to -x)
        let face = |x: f32| [[x, -1.0, -1.0], [x, 1.0, -1.0], [x, -1.0, 1.0]];
        let mesh = PickMesh { parts: vec![MeshPart { centre: [2.0, 0.0, 0.0], radius: 3.0, triangles: vec![face(3.0), face(1.0)] }] };
        let normal = cross(sub(face(1.0)[1], face(1.0)[0]), sub(face(1.0)[2], face(1.0)[1]));
        assert!(normal[0] > 0.0, "{normal:?}");
        // (the fronts here are towards +x: a line from there meets them, in the mesh's order, not the nearest)
        assert!((mesh.hit([10.0, -0.5, -0.5], [-10.0, -0.5, -0.5]).unwrap() - 7.0).abs() < 1e-4);
        // from behind: nothing
        assert!(mesh.hit([-10.0, -0.5, -0.5], [10.0, -0.5, -0.5]).is_none());
        // beside the triangle, short of it, or the sphere behind the line's start
        assert!(mesh.hit([10.0, 0.9, 0.9], [-10.0, 0.9, 0.9]).is_none());
        assert!(mesh.hit([10.0, -0.5, -0.5], [5.0, -0.5, -0.5]).is_none());
        assert!(mesh.hit([-10.0, -0.5, -0.5], [-20.0, -0.5, -0.5]).is_none());
    }

    /// A click steps along what the mouse's line meets, as the original's `GetNextTarget`: an NPC in front of a pad (the
    /// user's of 2026-11-15, a shuttle's ring behind an NPC in Tir County). One's own character takes its turn by its
    /// distance, and is not on the line in the first person.
    #[test]
    fn a_second_click_takes_what_stands_behind() {
        let (npc, pad, own) = ((0xc350, 0x7b23d5c0), (0xc73d, 0xc0070287), (0xc350, 7));
        let pickables = [post(pad, 20.0, 0.0, 2.0, 2.2, false), post(own, 2.0, 0.0, 0.5, 1.9, true), post(npc, 15.0, 0.0, 0.5, 1.9, false), post((0xc350, 9), 15.0, 9.0, 0.5, 1.9, false)];
        let (from, to) = ([0.0, 0.0, 1.0], [100.0, 0.0, 1.0]);
        let line = on_line(&pickables, from, to, false);
        assert_eq!(line, [own, npc, pad]);
        assert_eq!(on_line(&pickables, from, to, true), [npc, pad]);
        assert_eq!(next_on_line(&line, None), Some(own));
        assert_eq!(next_on_line(&line, Some(own.1)), Some(npc));
        assert_eq!(next_on_line(&line, Some(npc.1)), Some(pad));
        assert_eq!(next_on_line(&line, Some(pad.1)), Some(own));
        assert_eq!(next_on_line(&line, Some(0x1234)), Some(own));
        // (what is under the pointer: the selected one when the line meets it, else the first)
        assert_eq!(under_line(&line, Some(pad.1)), Some(pad));
        assert_eq!(under_line(&line, Some(0x1234)), Some(own));
        assert_eq!(under_line(&line, None), Some(own));
        // (alone on the line, a thing is taken again and again)
        assert_eq!(next_on_line(&[pad], Some(pad.1)), Some(pad));
        assert_eq!((next_on_line(&[], Some(7)), under_line(&[], None)), (None, None));
        // (past 200 m from the eye nothing is tried)
        assert_eq!(on_line(&[post(npc, 199.0, 0.0, 0.5, 1.9, false), post(pad, 201.0, 0.0, 2.0, 2.2, false)], from, [300.0, 0.0, 1.0], false), [npc]);
        // (the line cut short at the ground ends before what stands behind)
        assert_eq!(on_line(&pickables, from, [10.0, 0.0, 1.0], false), [own]);
    }

    /// FUN_1002cfac and FUN_1002ce31.
    #[test]
    fn what_the_clicks_ask_for() {
        let (npc, pad, own) = ((mao_net::n3::CHARACTER, 0x70), (0xc73d, 0x71), (mao_net::n3::CHARACTER, 7));
        let line = [npc, pad];
        // (a plain click steps on; Alt is no key to it)
        assert_eq!(left_click(&line, Some(npc.1), Some(npc), false, false), Some((pad, Deed::Select)));
        // (with nothing on the line any more, what the pointer last was on)
        assert_eq!(left_click(&[], None, Some(pad), false, false), Some((pad, Deed::Select)));
        // (over nothing, nothing, whatever the keys)
        assert_eq!(left_click(&line, None, None, true, true), None);
        assert_eq!(right_click(None), None);
        // (Ctrl on a character, also with Shift; on anything else Ctrl is no key)
        assert_eq!(left_click(&line, None, Some(npc), true, false), Some((npc, Deed::Switch)));
        assert_eq!(left_click(&line, None, Some(npc), true, true), Some((npc, Deed::Switch)));
        assert_eq!(left_click(&line, Some(npc.1), Some(pad), true, false), Some((pad, Deed::Select)));
        // (Shift: the page of what is under the pointer)
        assert_eq!(left_click(&line, None, Some(pad), false, true), Some((pad, Deed::Info)));
        assert_eq!(left_click(&line, None, Some(pad), true, true), Some((pad, Deed::Info)));
        assert_eq!(right_click(Some(pad)), Some((pad, Deed::Use)));
        // (a double click, not on oneself nor with the option off)
        assert_eq!(double_click(Some(pad), Some(own.1), true), Some((pad, Deed::Default)));
        assert_eq!((double_click(Some(own), Some(own.1), true), double_click(Some(pad), Some(own.1), false)), (None, None));
        // (who is made the target, and what is used)
        assert!(Deed::Select.selects() && Deed::Switch.selects() && !Deed::Use.selects() && !Deed::Default.selects() && !Deed::Info.selects());
        assert!(uses(Deed::Use, false, false, Some(0)) && uses(Deed::Use, true, false, None) && !uses(Deed::Use, true, true, None));
        assert!(uses(Deed::Default, false, false, Some(8)) && uses(Deed::Default, false, false, Some(1)) && uses(Deed::Default, false, false, None));
        assert!(!uses(Deed::Default, false, false, Some(0x200)) && !uses(Deed::Default, true, true, None) && !uses(Deed::Select, false, false, None));
    }

    #[test]
    fn what_was_pointed_at_stays_half_a_second() {
        let t = Instant::now();
        let mut r = Reference::default();
        r.set(None, t);
        assert_eq!(r.get(), None);
        r.set(Some((1, 2)), t);
        r.set(None, t + Duration::from_millis(400));
        assert_eq!(r.get(), Some((1, 2)));
        r.set(None, t + Duration::from_millis(501));
        assert_eq!(r.get(), None);
        // (and it does not come back)
        r.set(None, t + Duration::from_millis(502));
        assert_eq!(r.get(), None);
    }

    /// Two presses on one spot soon after each other; a third starts afresh; a press elsewhere or later is a first.
    #[test]
    fn a_double_click_is_two_presses_close_together() {
        let t = Instant::now();
        let at = |ms: u64| t + Duration::from_millis(ms);
        let mut p = Pointer::default();
        assert!(!p.second_press(at(0), (100.0, 100.0)));
        assert!(p.second_press(at(300), (101.0, 99.0)));
        assert!(!p.second_press(at(400), (101.0, 99.0)));
        assert!(!p.second_press(at(1000), (101.0, 99.0)));
        assert!(!p.second_press(at(1100), (110.0, 99.0)));
    }

    #[test]
    fn the_list_is_made_ten_times_a_second() {
        let t = Instant::now();
        let at = |ms: u64| t + Duration::from_millis(ms);
        let mut p = Pointer::default();
        assert!(p.due(at(0)) && !p.due(at(60)) && p.due(at(120)) && !p.due(at(180)) && p.due(at(240)));
    }

    /// A body standing at the origin, 1 wide and deep and 2 tall, its box in the world's axes; its surface (world, Z up)
    /// one triangle of its own inside the box, facing west, and one hung beside it at 2 to 3 north, 3 east, facing west.
    fn armed(boxed: bool) -> Shape {
        let piece = |points: [V; 3]| crate::blobshadow::Piece {
            vertices: points.iter().map(|&position| mao_formats::model::Vertex { position, ..Default::default() }).collect(),
            indices: vec![0, 1, 2].into(),
            place: mao_formats::model::IDENTITY,
        };
        let (own, hung) = (piece([[0.0, -0.4, 0.2], [0.0, 0.4, 0.2], [0.0, -0.4, 1.2]]), piece([[3.0, 2.0, 0.0], [3.0, 3.0, 0.0], [3.0, 2.0, 1.0]]));
        let mesh = BodyMesh { posed: crate::blobshadow::Posed::new(vec![own, hung], 1) };
        Shape::Body { to_mesh: mao_formats::model::IDENTITY, lo: [-0.5, -0.5, 0.0], hi: [0.5, 0.5, 2.0], mesh: Some(Arc::new(mesh)), boxed }
    }

    /// What a character holds is a mesh of its own, met by its triangles that face the line, outside the body's box; and
    /// a character met by it is first on the line, before a thing that stands nearer (the original writes no distance
    /// for such a hit, and the list's entry keeps its 0).
    #[test]
    fn a_character_is_met_by_what_it_holds_and_is_then_first() {
        let shape = armed(true);
        // (through the held triangle, past the box)
        assert_eq!(shape.hit([-10.0, 2.2, 0.2], [10.0, 2.2, 0.2]), Some(0.0));
        // (from behind it does not face the line; beside it; short of it)
        assert_eq!(shape.hit([10.0, 2.2, 0.2], [-10.0, 2.2, 0.2]), None);
        assert_eq!(shape.hit([-10.0, 2.9, 0.9], [10.0, 2.9, 0.9]), None);
        assert_eq!(shape.hit([-10.0, 2.2, 0.2], [2.0, 2.2, 0.2]), None);
        // (the body's box as before)
        assert!((shape.hit([-10.0, 0.3, 1.8], [10.0, 0.3, 1.8]).unwrap() - 9.5).abs() < 1e-4);
        let things = [post((1, 1), -5.0, 2.2, 0.5, 2.0, false), Pickable { kind: 2, id: 2, at: [0.0; 3], shape, own: false, class: Class::default() }];
        assert_eq!(on_line(&things, [-10.0, 2.2, 0.2], [10.0, 2.2, 0.2], false), [(2, 2), (1, 1)]);
        // (by its box it is where it stands: behind the post)
        assert_eq!(on_line(&things, [-10.0, 0.3, 1.8], [10.0, 0.3, 1.8], false), [(2, 2)]);
        let things = [post((1, 1), -5.0, 0.3, 0.5, 2.0, false), things[1].clone()];
        assert_eq!(on_line(&things, [-10.0, 0.3, 1.5], [10.0, 0.3, 1.5], false), [(1, 1), (2, 2)]);
    }

    /// With `BoundingBoxTargeting` off the box is not enough: the line must cross a triangle of the posed body that
    /// faces it, and the distance is to that triangle.
    #[test]
    fn a_body_is_met_by_its_triangles_when_the_box_option_is_off() {
        let (boxed, exact) = (armed(true), armed(false));
        // (through the body's triangle: the box's side at 9.5, the triangle at 10)
        assert!((boxed.hit([-10.0, -0.2, 0.5], [10.0, -0.2, 0.5]).unwrap() - 9.5).abs() < 1e-4);
        assert!((exact.hit([-10.0, -0.2, 0.5], [10.0, -0.2, 0.5]).unwrap() - 10.0).abs() < 1e-4);
        // (through the box past the triangle; and from behind it)
        assert!(boxed.hit([-10.0, 0.3, 1.8], [10.0, 0.3, 1.8]).is_some());
        assert_eq!(exact.hit([-10.0, 0.3, 1.8], [10.0, 0.3, 1.8]), None);
        assert_eq!(exact.hit([10.0, -0.2, 0.5], [-10.0, -0.2, 0.5]), None);
        // (outside the box nothing of the body is asked)
        assert_eq!(exact.hit([-10.0, -0.2, 2.5], [10.0, -0.2, 2.5]), None);
    }

    /// A model's part is met where its animation has it: a door's leaf swung away is not met where it hangs shut.
    #[test]
    fn a_moving_part_is_met_where_it_is() {
        let vertex = |position: [f32; 3]| mao_formats::model::Vertex { position, ..Default::default() };
        // (the mesh's own axes: a triangle in the plane x = 0 that faces the line coming along x)
        let leaf = Part { name: "leaf".into(), world: mao_formats::model::IDENTITY, vertices: vec![vertex([0.0, 0.0, 0.0]), vertex([0.0, 0.0, 1.0]), vertex([0.0, 1.0, 0.0])].into(), indices: vec![0, 1, 2].into(), material: Default::default() };
        let (from, to) = ([-10.0, 0.2, 0.2], [10.0, 0.2, 0.2]);
        let shut = PickMesh::posed([(&leaf, leaf.world)].into_iter());
        assert!((shut.hit(from, to).unwrap() - 10.0).abs() < 1e-4);
        // (moved 5 along the line; moved 3 aside)
        let mut along = mao_formats::model::IDENTITY;
        along[12] = 5.0;
        assert!((PickMesh::posed([(&leaf, along)].into_iter()).hit(from, to).unwrap() - 15.0).abs() < 1e-4);
        let mut aside = mao_formats::model::IDENTITY;
        aside[13] = 3.0;
        assert_eq!(PickMesh::posed([(&leaf, aside)].into_iter()).hit(from, to), None);
        // (a model at rest is its parts under their own matrices)
        let model = Model { parts: vec![Part { world: along, ..leaf.clone() }], ..Default::default() };
        assert!((PickMesh::of(&model).hit(from, to).unwrap() - 15.0).abs() < 1e-4);
    }

    /// An item is there for the mouse by its owner, organization and side (`SimpleItem_t`'s `IsVisible`), with the
    /// original's own slip: the flags' place is taken by each value read.
    #[test]
    fn an_item_is_there_for_its_owner_organization_or_side() {
        let own = OwnSight { instance: 7, clan: 60, side: 2, station_side: 1, battle_station: false };
        let item = |more_flags: i64, owner: i64| ItemSight { more_flags: Some(more_flags), owner: Some(owner), clan: 50, side: 1, station_side: 1 };
        // (without both stats it is there for everyone)
        assert!(item_visible(&ItemSight::default(), &own));
        assert!(item_visible(&ItemSight { owner: None, ..item(0x1c0, 9) }, &own));
        assert!(item_visible(&ItemSight { more_flags: None, ..item(0x1c0, 9) }, &own));
        // (the owner's alone; an owner of 0 is anyone)
        assert!(item_visible(&item(0x40, 7), &own) && !item_visible(&item(0x40, 9), &own) && item_visible(&item(0x40, 0), &own));
        // (the organization's alone, 0 anyone)
        assert!(!item_visible(&item(0x80, 9), &own));
        assert!(item_visible(&ItemSight { clan: 60, ..item(0x80, 9) }, &own) && item_visible(&ItemSight { clan: 0, ..item(0x80, 9) }, &own));
        // (the side's alone, 0 anyone; on a battle station the station's sides)
        assert!(!item_visible(&item(0x100, 9), &own));
        assert!(item_visible(&ItemSight { side: 2, ..item(0x100, 9) }, &own) && item_visible(&ItemSight { side: 0, ..item(0x100, 9) }, &own));
        assert!(item_visible(&item(0x100, 9), &OwnSight { battle_station: true, ..own }));
        assert!(!item_visible(&ItemSight { station_side: 0, ..item(0x100, 9) }, &OwnSight { battle_station: true, ..own }));
        // (the slip: with 0x40 and an owner, the organization's bit is the owner's instance's, not the flags')
        assert!(item_visible(&item(0x40 | 0x80, 7), &own), "7 has no bit 0x80: the organization is not asked");
        let marked = OwnSight { instance: 0x87, ..own };
        assert!(!item_visible(&item(0x40, 0x87), &marked), "0x87 has bit 0x80: the organization is asked, and differs");
        assert!(item_visible(&ItemSight { clan: 60, ..item(0x40, 0x87) }, &marked));
        // (and after the organization's number the side's bit is that number's: 60 has none, 0x160 has)
        assert!(item_visible(&ItemSight { clan: 60, ..item(0x80 | 0x100, 9) }, &own));
        let guild = OwnSight { clan: 0x160, ..own };
        assert!(!item_visible(&ItemSight { clan: 0x160, ..item(0x80, 9) }, &guild));
    }
}
