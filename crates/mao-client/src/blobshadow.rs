//! The characters' shadows as the original draws them: `GfxVisualSimpleShadow_c` (DisplaySystem, `dropin/displaysystem/src/
//! gfxshadow.rs`: FUN_1001f0e9 the constructor, FUN_1001e556 `Update`, FUN_1001e75d the vertex gather, FUN_1001e90e the draw)
//! driven by Gamecode's shadow control (FUN_100ed21e makes one per CAT mesh, FUN_100ed439 feeds it every frame, FUN_100ed0c0 lays
//! its points on the ground). The original has no other cast shadows: a character throws a black, translucent blob — a solid disc
//! with a fading rim — stretched from its mesh's extent along the light, laid on the terrain.
//!
//! The rule, in the original's order:
//! - The colour is black with alpha 0x5f outdoors, 0x2f in a dungeon (the constructor's argument).
//! - `Update` gets the light's direction (`VisualEnvFX_t` +0x7e8's +0x104: the ground light, or straight down when it has none;
//!   in a dungeon straight down), the camera's position, the ground point under the character and the ground's normal. It builds
//!   a basis `d`, `e` across the light (seeded with the up axis, or the x axis when the light is within 0.95 of vertical).
//! - The vertex callback takes every fourth vertex of the mesh above the ground point's height and keeps the extent of their
//!   offsets from the mesh's position in that basis.
//! - The draw: half extents `hx`, `hy`; the segment count from the extent's size and the distance to the camera
//!   (`v = (√(√(hx² + hy²) × π) + 0.2) × (1 − dist / 50)`, `2^round(log2(20v + 1) − 0.49999)`, at most 300; fewer than four draws
//!   nothing — so the blob is gone some 50 units out). Nothing unless `light · normal < −0.1`; the alpha is scaled by
//!   `(−dot − 0.1) / 0.3` (at most 1). Points are projected along the light onto the ground plane. The solid rim sits at
//!   `0.7 + 0.2 × h × dot` of the extent (at least 0.1; `h` the projection distance), the transparent rim at `1 − 0.4 × dot`.
//!   The whole draw is faded to 0.9.
//! - The ground callback sets each point's height to the tile-map's at it plus 0.02, outdoors, unless the character stands on
//!   something other than the ground (its ground point differs from the heightmap by more than 0.2).
//!
//! The viewer works in its Z-up frame; the maths is the same with the up axis swapped.

use mao_formats::model::{multiply, Matrix, Part, Shared, Vertex};
use std::sync::{Arc, OnceLock};

/// A character's mesh, as the shadow sees it: where it stands (the mesh frame's translation) and every fourth vertex, in the
/// viewer's world (Z up).
#[derive(Clone, Debug, Default)]
pub struct Caster {
    pub translation: [f32; 3],
    pub points: Vec<[f32; 3]>,
    /// The points' unit normals (world, Z up), for the effects that throw from the body's surface (Stars mode 15).
    pub normals: Vec<[f32; 3]>,
    /// The whole posed mesh, for the shells drawn over the character (the original's `GfxVisualShield`) and for the mouse
    /// (`picking::BodyMesh`).
    pub surface: Posed,
    /// The player's own character (moved on between updates like its parts).
    pub own: bool,
    /// Whose mesh it is (the entity's id; 0 until the one who makes it says).
    pub id: u32,
    /// The mesh's size as it stands: see [`Size`].
    pub size: Size,
    /// The body's attractors by name and their frames on the posed body, row-vector matrices in the server's frame (Y up), for
    /// the effects attached to them (`effects::Locator::attractor`).
    pub attractors: Vec<(String, Matrix)>,
    /// The body is a creature's (an NPC template's mesh: a creature, a pet, what a polymorph, a craft or a mech turns a
    /// character into), not a player's own: the buff rings go by its own bones and attractors (`effects::ring_frame`) and round the body
    /// where it has none of their names (`effects::BodyFit`).
    pub creature: bool,
    /// The box the posed vertices of the CAT mesh fill in the mesh's own axes, and what places that in the world: what the
    /// mouse meets (`picking::Shape::Body`). The original's line test is the CAT mesh's own (`VisualCATMesh_t::
    /// IsLineIntersecting`, randy31's skinned bounds of the body alone): the head, a helmet, shoulder pads, a backpack and
    /// what the hands hold are meshes of their own and are not in it (they are met by their triangles: `Posed::worn`). With them in, a character's box reached up over its
    /// head and out to its weapon, and a click past one's own shoulder on a statue in front took one's own character
    /// (2026-12-06, the Shadowlands' portal statues).
    pub body: Body,
}

/// See [`Caster::body`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Body {
    pub place: Matrix,
    pub lo: [f32; 3],
    pub hi: [f32; 3],
}

/// How large a character's mesh is as it stands, from its posed points:
/// - `height`: the original's mesh height, the diameter of the mesh's bounding sphere (`VisualMesh_t::GetMeshHeight`,
///   `mao_formats::bounds::sphere`), which the name tag and the target's indicator stand on. The original takes it of
///   the mesh at rest and of the largest of the body's meshes; here it is of the posed body with what it holds, which
///   for a standing body is nearly the same.
/// - `top` and `reach`: how far the points go above the feet and out from the upright through them, for the cylinder the
///   mouse picks it by (the original casts the mouse's line against the dynel's collision).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    pub height: f32,
    pub top: f32,
    pub reach: f32,
}

impl Size {
    /// Of points in the world (Z up) round `feet`.
    pub fn of(points: &[[f32; 3]], feet: [f32; 3]) -> Size {
        if points.is_empty() {
            return Size::default();
        }
        let (_, radius) = mao_formats::bounds::sphere(points);
        let (mut top, mut reach2) = (0.0f32, 0.0f32);
        for p in points {
            top = top.max(p[2] - feet[2]);
            reach2 = reach2.max((p[0] - feet[0]).powi(2) + (p[1] - feet[1]).powi(2));
        }
        Size { height: 2.0 * radius, top, reach: reach2.sqrt() }
    }

    /// The cylinder the mouse picks the character by: its radius and height. Not thinner than a person's arm's reach
    /// or lower than a small creature, so that a thin or a lying body can still be clicked, and no wider than it is
    /// tall or 3 units (a body with a long weapon or a tail is picked by its trunk).
    pub fn pick(&self) -> (f32, f32) {
        if self.top <= 0.0 {
            return (0.5, 1.9);
        }
        let height = self.top.max(0.6);
        (self.reach.clamp(0.3, height.clamp(0.5, 3.0)), height)
    }
}

/// A character's whole posed mesh (world, Z up): every vertex's place, normal and texture coordinates, and the triangles by
/// index.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Surface {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
}

/// One of the meshes a character is drawn with and what places it in the world (Z up).
#[derive(Clone, Debug)]
pub struct Piece {
    pub vertices: Shared<Vertex>,
    pub indices: Shared<u16>,
    pub place: Matrix,
}

/// A character's meshes as they stand, holding the drawn parts' own geometry. Only a shell over the character needs them
/// as one [`Surface`], so that copy is made when it is first asked for: one for every character about in every update
/// took a seventh of the time a crowd's update took (2026-12-16).
#[derive(Clone, Debug, Default)]
pub struct Posed {
    pieces: Arc<Vec<Piece>>,
    /// How many of the pieces are the CAT mesh's (the body's own: they come first). The others are meshes hung on it: the
    /// head, a helmet, shoulder pads, a backpack, what the hands hold.
    skin: usize,
    /// Moved on since it was posed.
    by: [f32; 3],
    made: Arc<OnceLock<Surface>>,
    /// The CAT mesh's pieces alone as one surface, made when first asked for ([`Posed::skin_surface`]).
    made_skin: Arc<OnceLock<Surface>>,
}

impl Posed {
    pub fn new(pieces: Vec<Piece>, skin: usize) -> Posed {
        Posed { pieces: Arc::new(pieces), skin, ..Posed::default() }
    }

    /// The CAT mesh's pieces.
    pub fn skin(&self) -> &[Piece] {
        &self.pieces[..self.skin.min(self.pieces.len())]
    }

    /// The pieces hung on the body.
    pub fn worn(&self) -> &[Piece] {
        &self.pieces[self.skin.min(self.pieces.len())..]
    }

    /// Where a piece's vertex stands in the world.
    pub fn at(&self, piece: &Piece, position: [f32; 3]) -> [f32; 3] {
        let p = transform(&piece.place, position);
        [p[0] + self.by[0], p[1] + self.by[1], p[2] + self.by[2]]
    }

    /// The same meshes moved on.
    pub fn shifted(&self, by: [f32; 3]) -> Posed {
        Posed { pieces: self.pieces.clone(), skin: self.skin, by: [self.by[0] + by[0], self.by[1] + by[1], self.by[2] + by[2]], made: Default::default(), made_skin: Default::default() }
    }

    /// A body as the window shows it: `model`'s placed parts (one piece a placement, in their order), each moved on by
    /// `moved` (a row-vector matrix in the world, Z up), the first `skin` of them its CAT mesh's. The player's own body
    /// is drawn on its way from one of the network's poses to the next, turned and moved on since the last update
    /// (`owntween`, `Scene::move_follow_turned`): a shell over it is made of this, and not of the newest pose where
    /// the update left it (see [`shown_move`]).
    pub fn shown(model: &mao_formats::model::Model, skin: usize, moved: &Matrix) -> Posed {
        let pieces = model
            .instances
            .iter()
            .filter_map(|(index, place)| model.parts.get(*index).map(|part| Piece { vertices: part.vertices.clone(), indices: part.indices.clone(), place: multiply(&multiply(&part.world, place), moved) }))
            .collect();
        Posed::new(pieces, skin)
    }

    /// How many pieces there are.
    pub fn len(&self) -> usize {
        self.pieces.len()
    }

    /// How many of the pieces are the CAT mesh's.
    pub fn skin_len(&self) -> usize {
        self.skin.min(self.pieces.len())
    }

    /// The scale the CAT mesh is drawn at: the length its first piece's frame gives a unit along x (1 with no piece).
    /// The original's shell is made in the mesh's own measure and scaled by the renderer's scale (`GfxVisualShield2`,
    /// FUN_1001dc74: `RCATMesh_t` +0x78): a creature drawn at three times its template's size has its shell three
    /// times as far off its skin.
    pub fn scale(&self) -> f32 {
        let Some(piece) = self.pieces.first() else { return 1.0 };
        let m = &piece.place;
        let length = (m[0] * m[0] + m[1] * m[1] + m[2] * m[2]).sqrt();
        if length.is_finite() && length > 1.0e-6 { length } else { 1.0 }
    }

    /// Whether the copy has been made.
    #[cfg(test)]
    pub fn is_made(&self) -> bool {
        self.made.get().is_some()
    }

    pub fn surface(&self) -> &Surface {
        self.made.get_or_init(|| self.gathered(&self.pieces))
    }

    /// The CAT mesh alone as one surface: what a shell is drawn over. The original's shields are a callback of the
    /// target's CAT mesh renderer (Gamecode FUN_10111877: `n3VisualDynel_t::GetCatMesh`, then `GfxVisualShield2` on its
    /// `RCATMesh_t`; `RegisterVertexCallback`): the head, a helmet, shoulder pads, a backpack and what the hands hold
    /// are meshes of their own and get no shell, and the 1000 vertices past which flag 0x40000 draws none are the CAT
    /// mesh's.
    pub fn skin_surface(&self) -> &Surface {
        self.made_skin.get_or_init(|| self.gathered(self.skin()))
    }

    fn gathered(&self, pieces: &[Piece]) -> Surface {
        let mut surface = Surface::default();
        for piece in pieces {
            let turn = turning(&piece.place);
            let first = surface.positions.len() as u32;
            for v in &piece.vertices {
                surface.positions.push(self.at(piece, v.position));
                surface.normals.push(unit_normal(&turn, v.normal));
                surface.uvs.push(v.uv);
            }
            surface.indices.extend(piece.indices.iter().map(|&i| first + i as u32));
        }
        surface
    }
}

/// What moves the player's own body from where an update left it to where the window shows it, as a row-vector matrix
/// in the world (Z up): turned by `angle` radians about the vertical through `pivot` (positive turns +x towards +y),
/// then moved by `delta`, as `mao_render::Scene::move_follow_turned` moves its parts.
pub fn shown_move(delta: [f32; 3], pivot: [f32; 3], angle: f32) -> Matrix {
    let (s, c) = angle.sin_cos();
    let turned = [pivot[0] * c - pivot[1] * s, pivot[0] * s + pivot[1] * c];
    [c, s, 0.0, 0.0, -s, c, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, pivot[0] - turned[0] + delta[0], pivot[1] - turned[1] + delta[1], delta[2], 1.0]
}

/// A matrix without its translation.
fn turning(m: &Matrix) -> Matrix {
    let mut turn = *m;
    (turn[12], turn[13], turn[14]) = (0.0, 0.0, 0.0);
    turn
}

/// A normal turned by `turn`, of unit length (up where it has none).
fn unit_normal(turn: &Matrix, normal: [f32; 3]) -> [f32; 3] {
    let n = transform(turn, normal);
    let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if l > 0.0 { [n[0] / l, n[1] / l, n[2] / l] } else { [0.0, 0.0, 1.0] }
}

fn transform(m: &Matrix, p: [f32; 3]) -> [f32; 3] {
    [
        p[0] * m[0] + p[1] * m[4] + p[2] * m[8] + m[12],
        p[0] * m[1] + p[1] * m[5] + p[2] * m[9] + m[13],
        p[0] * m[2] + p[1] * m[6] + p[2] * m[10] + m[14],
    ]
}

impl Caster {
    /// A character drawn as `parts` placed by `place` (each part's own matrix first); the first `cat` of them are its CAT
    /// mesh's, which make the box the mouse meets (all of them when that is 0 or more than there are).
    pub fn new(parts: &[Part], place: &Matrix, own: bool, cat: usize) -> Caster {
        let boxed = if cat == 0 || cat > parts.len() { parts.len() } else { cat };
        let (mut points, mut normals) = (Vec::new(), Vec::new());
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for part in &parts[..boxed] {
            for v in &part.vertices {
                let p = transform(&part.world, v.position);
                for c in 0..3 {
                    (lo[c], hi[c]) = (lo[c].min(p[c]), hi[c].max(p[c]));
                }
            }
        }
        let mut pieces = Vec::with_capacity(parts.len());
        for part in parts {
            let m = multiply(&part.world, place);
            let turn = turning(&m);
            for v in part.vertices.iter().step_by(4) {
                points.push(transform(&m, v.position));
                normals.push(unit_normal(&turn, v.normal));
            }
            pieces.push(Piece { vertices: part.vertices.clone(), indices: part.indices.clone(), place: m });
        }
        let translation = transform(place, [0.0; 3]);
        let size = Size::of(&points, translation);
        let body = if lo[0] <= hi[0] { Body { place: *place, lo, hi } } else { Body { place: *place, ..Body::default() } };
        Caster { translation, points, normals, surface: Posed::new(pieces, boxed), own, id: 0, size, attractors: Vec::new(), creature: false, body }
    }

    pub fn shifted(&self, by: [f32; 3]) -> Caster {
        let add = |p: &[f32; 3]| [p[0] + by[0], p[1] + by[1], p[2] + by[2]];
        // (the attractors' frames are in the server's frame: Y up)
        let attractors = self
            .attractors
            .iter()
            .map(|(name, m)| {
                let mut m = *m;
                (m[12], m[13], m[14]) = (m[12] + by[0], m[13] + by[2], m[14] + by[1]);
                (name.clone(), m)
            })
            .collect();
        let mut body = self.body;
        (body.place[12], body.place[13], body.place[14]) = (body.place[12] + by[0], body.place[13] + by[1], body.place[14] + by[2]);
        Caster { translation: add(&self.translation), points: self.points.iter().map(add).collect(), normals: self.normals.clone(), surface: self.surface.shifted(by), own: self.own, id: self.id, size: self.size, attractors, creature: self.creature, body }
    }
}

/// The alpha of the blob's colour outdoors and in a dungeon (FUN_100ed21e: `0x5f000000`, `0x2f000000`).
pub const ALPHA_OUTDOORS: u8 = 0x5f;
pub const ALPHA_DUNGEON: u8 = 0x2f;

/// Where a blob is laid: the ground's point under the character and its normal, and how to find the ground's height at a point
/// (none when the character does not stand on the heightmap, or indoors: the points keep the plane's height).
pub struct Ground<'a> {
    pub point: [f32; 3],
    pub normal: [f32; 3],
    pub height: Option<&'a dyn Fn(f32, f32) -> f32>,
}

/// A vertex of the blob: position (Z up) and colour with alpha.
pub type BlobVertex = ([f32; 3], [f32; 4]);

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale(a: [f32; 3], k: f32) -> [f32; 3] {
    [a[0] * k, a[1] * k, a[2] * k]
}

/// The blob of one character as a triangle list (empty when the original would draw none). `light` is the direction the light
/// travels (unit, Z up), `eye` the camera's position, `alpha` the colour's alpha byte.
pub fn blob(caster: &Caster, light: [f32; 3], eye: [f32; 3], ground: &Ground, alpha: u8) -> Vec<BlobVertex> {
    let t = caster.translation;
    let (c2, c3) = (ground.point, ground.normal);
    // The basis across the light (`Update`): the pole case within 0.95 of vertical.
    let (d, e) = if light[2].abs() >= 0.95 {
        let e = cross(light, [1.0, 0.0, 0.0]);
        (cross(e, light), e)
    } else {
        let d = cross([0.0, 0.0, 1.0], light);
        (d, cross(light, d))
    };
    // The extent of the mesh above the ground point, in that basis (the vertex callback).
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (1e30f32, 1e30f32, -1e30f32, -1e30f32);
    for &p in &caster.points {
        if p[2] < c2[2] {
            continue;
        }
        let r = sub(p, t);
        let (cx, cy) = (dot(d, r), dot(e, r));
        min_x = min_x.min(cx);
        min_y = min_y.min(cy);
        max_x = max_x.max(cx);
        max_y = max_y.max(cy);
    }
    let (cx, cy) = ((max_x + min_x) * 0.5, (max_y + min_y) * 0.5);
    let (hx, hy) = ((max_x - min_x) * 0.5, (max_y - min_y) * 0.5);
    if !(hx > 0.0) || !(hy > 0.0) {
        return Vec::new();
    }
    // The segment count from the size and the distance.
    let dist = sub(t, eye);
    let dist = dot(dist, dist).sqrt();
    let fade = 1.0 - dist / 50.0;
    let v = (((hx * hx + hy * hy).sqrt() * std::f32::consts::PI).sqrt() + 0.2) * fade;
    let v = if v > 0.0 { v } else { 0.0 };
    let n = ((v * 20.0 + 1.0).ln() / 2f32.ln() - 0.49999).round().max(0.0) as u32;
    let segments = (1usize << n.min(31)).min(300);
    if segments < 4 {
        return Vec::new();
    }
    let dot_ln = dot(light, c3);
    if !(dot_ln < -0.1) {
        return Vec::new();
    }
    let (plane_add, plane_mul) = (-dot(c2, c3), -1.0 / dot_ln);
    let alpha_scale = ((-dot_ln - 0.1) / 0.3).min(1.0);
    let full = (alpha as f32 * alpha_scale).round().clamp(0.0, 255.0) / 255.0 * 0.9;
    let centre = add(add(t, scale(d, cx)), scale(e, cy));
    let height_of = |p: [f32; 3]| (dot(p, c3) + plane_add) * plane_mul;
    let project = |p: [f32; 3]| add(p, scale(light, height_of(p)));
    let inner_scale = dot_ln * -0.4 + 1.0;
    let lay = |mut p: [f32; 3]| {
        if let Some(height) = ground.height {
            p[2] = height(p[0], p[1]) + 0.02;
        }
        p
    };
    let centre_point = lay(project(centre));
    let step = 2.0 * std::f32::consts::PI / segments as f32;
    let mut solid = Vec::with_capacity(segments);
    let mut clear = Vec::with_capacity(segments);
    let mut angle = 0.0f32;
    for _ in 0..segments {
        let (sa, ca) = angle.sin_cos();
        let ring = add(scale(d, ca * hx), scale(e, sa * hy));
        let p_in = add(centre, scale(ring, inner_scale));
        let h_in = height_of(p_in);
        clear.push(lay(add(p_in, scale(light, h_in))));
        let oc = (0.7 + 0.2 * h_in * dot_ln).max(0.1);
        solid.push(lay(project(add(centre, scale(ring, oc)))));
        angle += step;
    }
    let dark = [0.0, 0.0, 0.0, full];
    let none = [0.0, 0.0, 0.0, 0.0];
    let mut out = Vec::with_capacity(segments * 9);
    for k in 0..segments {
        let next = (k + 1) % segments;
        out.extend_from_slice(&[(centre_point, dark), (solid[k], dark), (solid[next], dark)]);
        out.extend_from_slice(&[(solid[k], dark), (clear[k], none), (solid[next], dark)]);
        out.extend_from_slice(&[(solid[next], dark), (clear[k], none), (clear[next], none)]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The box the mouse meets a body by stands in the mesh's own axes, whatever way the body is turned, and goes with it.
    #[test]
    fn a_body_keeps_its_box_in_its_own_axes() {
        let vertex = |position: [f32; 3]| mao_formats::model::Vertex { position, ..Default::default() };
        let part = Part { name: "body".into(), world: mao_formats::model::IDENTITY, vertices: vec![vertex([-1.0, 0.0, -0.25]), vertex([1.0, 2.0, 0.25])].into(), indices: Vec::new().into(), material: Default::default() };
        // (turned a quarter and stood at (10, 20, 5))
        let place: Matrix = [0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 10.0, 20.0, 5.0, 1.0];
        let caster = Caster::new(&[part], &place, false, 0);
        assert_eq!((caster.body.lo, caster.body.hi), ([-1.0, 0.0, -0.25], [1.0, 2.0, 0.25]));
        let moved = caster.shifted([1.0, 2.0, 3.0]);
        assert_eq!((moved.body.place[12], moved.body.place[13], moved.body.place[14]), (11.0, 22.0, 8.0));
        assert_eq!(moved.body.lo, caster.body.lo);
    }

    /// The box is the CAT mesh's alone (the first `cat` parts), as the original's `VisualCATMesh_t::IsLineIntersecting`
    /// tests its skinned bounds: the head and the weapon hung on the body after it stay out of it, though they are drawn
    /// and throw the shadow.
    #[test]
    fn the_box_is_the_bodys_alone() {
        let vertex = |position: [f32; 3]| mao_formats::model::Vertex { position, ..Default::default() };
        let part = |name: &str, a: [f32; 3], b: [f32; 3]| Part { name: name.into(), world: mao_formats::model::IDENTITY, vertices: vec![vertex(a), vertex(b)].into(), indices: Vec::new().into(), material: Default::default() };
        let parts = [
            part("body", [-0.4, 0.0, -0.2], [0.4, 1.5, 0.2]),
            part("head", [-0.15, 1.5, -0.15], [0.15, 1.85, 0.15]),
            part("rifle", [0.3, 1.0, 0.0], [0.4, 1.1, 1.2]),
        ];
        let caster = Caster::new(&parts, &mao_formats::model::IDENTITY, true, 1);
        assert_eq!((caster.body.lo, caster.body.hi), ([-0.4, 0.0, -0.2], [0.4, 1.5, 0.2]));
        // (every part is still in the drawn surface and the shadow's points)
        assert_eq!(caster.surface.surface().positions.len(), 6);
        // (0, or a count past the parts: all of them, for a body whose CAT mesh is not known apart)
        for cat in [0, 4] {
            let all = Caster::new(&parts, &mao_formats::model::IDENTITY, true, cat);
            assert_eq!((all.body.lo, all.body.hi), ([-0.4, 0.0, -0.2], [0.4, 1.85, 1.2]));
        }
    }

    /// A shell goes over the CAT mesh alone, as the original's shields are its renderer's callback: the head and the
    /// weapon hung on the body are not in the surface a shell is made of, and do not count towards its vertices.
    #[test]
    fn a_shells_surface_is_the_bodys_alone() {
        let vertex = |position: [f32; 3]| mao_formats::model::Vertex { position, normal: [0.0, 1.0, 0.0], ..Default::default() };
        let part = |name: &str, a: [f32; 3], b: [f32; 3]| Part { name: name.into(), world: mao_formats::model::IDENTITY, vertices: vec![vertex(a), vertex(b), vertex(b)].into(), indices: vec![0, 1, 2].into(), material: Default::default() };
        let parts = [part("body", [-0.4, 0.0, -0.2], [0.4, 1.5, 0.2]), part("head", [-0.15, 1.5, -0.15], [0.15, 1.85, 0.15]), part("rifle", [0.3, 1.0, 0.0], [0.4, 1.1, 1.2])];
        let caster = Caster::new(&parts, &mao_formats::model::IDENTITY, true, 1);
        assert_eq!((caster.surface.len(), caster.surface.skin_len()), (3, 1));
        assert_eq!(caster.surface.surface().positions.len(), 9);
        let skin = caster.surface.skin_surface();
        assert_eq!((skin.positions.len(), skin.indices.clone()), (3, vec![0, 1, 2]));
        assert_eq!(skin.positions[1], [0.4, 1.5, 0.2]);
        // (moved on with the body)
        assert_eq!(caster.surface.shifted([1.0, 0.0, 0.0]).skin_surface().positions[1], [1.4, 1.5, 0.2]);
        // (a body whose CAT mesh is not known apart: all of it)
        assert_eq!(Caster::new(&parts, &mao_formats::model::IDENTITY, true, 0).surface.skin_surface().positions.len(), 9);
    }

    /// The scale a body is drawn at is read off its frame: a creature at three times its template's size.
    #[test]
    fn a_bodys_scale_is_its_frames() {
        let vertex = |position: [f32; 3]| mao_formats::model::Vertex { position, ..Default::default() };
        let part = Part { name: "body".into(), world: mao_formats::model::IDENTITY, vertices: vec![vertex([1.0, 0.0, 0.0])].into(), indices: Vec::new().into(), material: Default::default() };
        // (three times the size, turned a quarter, stood at (10, 20, 5))
        let place: Matrix = [0.0, 3.0, 0.0, 0.0, -3.0, 0.0, 0.0, 0.0, 0.0, 0.0, 3.0, 0.0, 10.0, 20.0, 5.0, 1.0];
        assert!((Caster::new(std::slice::from_ref(&part), &place, false, 1).surface.scale() - 3.0).abs() < 1e-6);
        assert_eq!(Caster::new(&[part], &mao_formats::model::IDENTITY, false, 1).surface.scale(), 1.0);
        assert_eq!(Posed::default().scale(), 1.0);
    }

    /// The player's own body as the window shows it: the shown model's placed parts, turned about the feet and moved
    /// on as the renderer moves the drawn parts between updates (`Scene::move_follow_turned`).
    #[test]
    fn the_shown_body_is_turned_and_moved_as_it_is_drawn() {
        // (a quarter turn about (10, 20) takes the point a unit along x from it to a unit along y; then the move)
        let moved = shown_move([0.5, 0.25, 0.125], [10.0, 20.0, 7.0], std::f32::consts::FRAC_PI_2);
        let p = transform(&moved, [11.0, 20.0, 3.0]);
        assert!((p[0] - 10.5).abs() < 1e-5 && (p[1] - 21.25).abs() < 1e-5 && (p[2] - 3.125).abs() < 1e-5, "{p:?}");
        // (no turn: the move alone)
        assert_eq!(transform(&shown_move([1.0, 2.0, 3.0], [10.0, 20.0, 7.0], 0.0), [4.0, 5.0, 6.0]), [5.0, 7.0, 9.0]);
        let vertex = |position: [f32; 3]| mao_formats::model::Vertex { position, normal: [1.0, 0.0, 0.0], ..Default::default() };
        let part = |at: [f32; 3]| Part { name: "p".into(), world: mao_formats::model::IDENTITY, vertices: vec![vertex(at)].into(), indices: Vec::new().into(), material: Default::default() };
        // (stood at (10, 20, 0))
        let place: Matrix = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 10.0, 20.0, 0.0, 1.0];
        let model = mao_formats::model::Model { parts: vec![part([1.0, 0.0, 3.0]), part([0.0, 0.0, 1.8])], instances: vec![(0, place), (1, place)], ..Default::default() };
        let shown = Posed::shown(&model, 1, &moved);
        assert_eq!((shown.len(), shown.skin_len()), (2, 1));
        let skin = shown.skin_surface();
        assert_eq!(skin.positions.len(), 1);
        assert!((skin.positions[0][0] - 10.5).abs() < 1e-5 && (skin.positions[0][1] - 21.25).abs() < 1e-5 && (skin.positions[0][2] - 3.125).abs() < 1e-5, "{:?}", skin.positions[0]);
        // (and the normals turn with it)
        assert!(skin.normals[0][0].abs() < 1e-5 && (skin.normals[0][1] - 1.0).abs() < 1e-5, "{:?}", skin.normals[0]);
    }

    /// The surface says which of its triangles are the body's own and which each mesh's hung on it, for the mouse.
    #[test]
    fn the_surface_keeps_the_body_and_what_hangs_on_it_apart() {
        let vertex = |position: [f32; 3]| mao_formats::model::Vertex { position, ..Default::default() };
        let part = |name: &str, at: f32, triangles: u16| Part {
            name: name.into(),
            world: mao_formats::model::IDENTITY,
            vertices: vec![vertex([at, 0.0, 0.0]), vertex([at + 1.0, 0.0, 0.0]), vertex([at, 1.0, 0.0])].into(),
            indices: (0..triangles).flat_map(|_| [0, 1, 2]).collect(),
            material: Default::default(),
        };
        // (a body of two parts, a head, a part with nothing to draw, a rifle)
        let parts = [part("body", 0.0, 2), part("legs", 2.0, 1), part("head", 4.0, 1), part("none", 6.0, 0), part("rifle", 8.0, 3)];
        let caster = Caster::new(&parts, &mao_formats::model::IDENTITY, false, 2);
        let names = |pieces: &[Piece]| pieces.iter().map(|p| (p.vertices[0].position[0], p.indices.len() / 3)).collect::<Vec<_>>();
        assert_eq!(names(caster.surface.skin()), [(0.0, 2), (2.0, 1)]);
        assert_eq!(names(caster.surface.worn()), [(4.0, 1), (6.0, 0), (8.0, 3)]);
        assert_eq!(caster.surface.surface().indices[9..12], [6, 7, 8]);
        let moved = caster.shifted([1.0, 0.0, 0.0]);
        assert_eq!((moved.surface.skin().len(), moved.surface.worn().len()), (2, 3));
        assert_eq!(moved.surface.surface().positions[12], [9.0, 0.0, 0.0]);
        // (a body whose CAT mesh is not known apart is all body)
        let all = Caster::new(&parts, &mao_formats::model::IDENTITY, false, 0);
        assert_eq!((all.surface.skin().len(), all.surface.worn().len()), (5, 0));
    }

    /// The whole copy of a body is made when it is asked for, not with the body; the geometry it holds meanwhile is the
    /// drawn parts' own; and it is each part's vertices and triangles one after another, placed in the world.
    #[test]
    fn the_whole_copy_is_made_when_asked_for() {
        let vertex = |x: f32, uv: f32| Vertex { position: [x, 2.0, 0.5], normal: [0.0, 3.0, 4.0], uv: [uv, 1.0 - uv], ..Default::default() };
        let part = |x: f32| {
            let mut world = mao_formats::model::IDENTITY;
            world[12] = x;
            Part { name: String::new(), world, vertices: (0..5).map(|i| vertex(i as f32, i as f32 * 0.1)).collect(), indices: vec![0, 1, 2, 2, 3, 4].into(), material: Default::default() }
        };
        let parts = [part(10.0), part(20.0)];
        let caster = Caster::new(&parts, &mao_formats::model::IDENTITY, false, 1);
        let moved = caster.shifted([0.0, 1.0, 0.0]);
        assert!(!caster.surface.is_made() && !moved.surface.is_made());
        assert!(std::ptr::eq(caster.surface.skin()[0].vertices.as_ptr(), parts[0].vertices.as_ptr()));
        let whole = caster.surface.surface();
        assert_eq!((whole.positions.len(), whole.normals.len(), whole.uvs.len(), whole.indices.len()), (10, 10, 10, 12));
        assert_eq!((whole.positions[3], whole.positions[8]), ([13.0, 2.0, 0.5], [23.0, 2.0, 0.5]));
        assert_eq!((whole.normals[7], whole.uvs[6], &whole.indices[6..9]), ([0.0, 0.6, 0.8], [0.1, 0.9], &[5, 6, 7][..]));
        assert_eq!((moved.surface.surface().positions[8], caster.surface.is_made()), ([23.0, 3.0, 0.5], true));
        // (the shadow's points: every fourth vertex of each part)
        assert_eq!(caster.points, [[10.0, 2.0, 0.5], [14.0, 2.0, 0.5], [20.0, 2.0, 0.5], [24.0, 2.0, 0.5]]);
    }

    fn standing() -> Caster {
        // a box 0.6 wide, 1.8 tall, standing at (10, 20, 5)
        let mut points = Vec::new();
        for z in [0.0, 0.9, 1.8] {
            for (x, y) in [(-0.3, -0.3), (0.3, -0.3), (0.3, 0.3), (-0.3, 0.3)] {
                points.push([10.0 + x, 20.0 + y, 5.0 + z]);
            }
        }
        Caster { translation: [10.0, 20.0, 5.0], points, normals: Vec::new(), surface: Default::default(), own: false, id: 0, size: Size::default(), attractors: Vec::new(), creature: false, body: Body::default() }
    }

    #[test]
    fn a_character_in_the_sun_throws_a_blob_on_the_ground() {
        let light = [-0.4f32, 0.5, -0.8];
        let len = (light[0] * light[0] + light[1] * light[1] + light[2] * light[2]).sqrt();
        let light = light.map(|c| c / len);
        let flat = |_: f32, _: f32| 5.0f32;
        let ground = Ground { point: [10.0, 20.0, 5.0], normal: [0.0, 0.0, 1.0], height: Some(&flat) };
        let blob = blob(&standing(), light, [10.0, 10.0, 8.0], &ground, ALPHA_OUTDOORS);
        assert!(!blob.is_empty());
        // on the ground, a little above it; the solid part dark, the rim clear
        assert!(blob.iter().all(|(p, _)| (p[2] - 5.02).abs() < 1e-4));
        let alphas: std::collections::BTreeSet<u32> = blob.iter().map(|(_, c)| (c[3] * 1000.0) as u32).collect();
        assert_eq!(alphas.len(), 2);
        assert!(alphas.contains(&0));
        // the full alpha: 0x5f scaled by the sun's height, faded to 0.9
        let full = *alphas.iter().max().unwrap() as f32 / 1000.0;
        assert!((full - 95.0 / 255.0 * 0.9).abs() < 0.01, "{full}");
        // the blob lies down-light of the feet
        let mean_x = blob.iter().map(|(p, _)| p[0]).sum::<f32>() / blob.len() as f32;
        let mean_y = blob.iter().map(|(p, _)| p[1]).sum::<f32>() / blob.len() as f32;
        assert!(mean_x < 10.0 && mean_y > 20.0, "{mean_x} {mean_y}");
    }

    #[test]
    fn far_away_or_under_a_low_sun_there_is_none() {
        let flat = |_: f32, _: f32| 5.0f32;
        let ground = Ground { point: [10.0, 20.0, 5.0], normal: [0.0, 0.0, 1.0], height: Some(&flat) };
        assert!(blob(&standing(), [0.0, 0.0, -1.0], [10.0, 90.0, 8.0], &ground, ALPHA_OUTDOORS).is_empty());
        // a grazing light: the dot with the normal is above -0.1
        assert!(blob(&standing(), [0.995, 0.0, -0.05], [10.0, 22.0, 8.0], &ground, ALPHA_OUTDOORS).is_empty());
        // straight down works too (the pole basis)
        assert!(!blob(&standing(), [0.0, 0.0, -1.0], [10.0, 22.0, 8.0], &ground, ALPHA_DUNGEON).is_empty());
    }

    #[test]
    fn the_segment_count_grows_with_the_size_and_shrinks_with_distance() {
        let flat = |_: f32, _: f32| 5.0f32;
        let ground = Ground { point: [10.0, 20.0, 5.0], normal: [0.0, 0.0, 1.0], height: Some(&flat) };
        let near = blob(&standing(), [0.0, 0.0, -1.0], [10.0, 22.0, 8.0], &ground, ALPHA_OUTDOORS).len();
        let far = blob(&standing(), [0.0, 0.0, -1.0], [10.0, 55.0, 8.0], &ground, ALPHA_OUTDOORS).len();
        assert!(near > far, "{near} {far}");
    }
}
