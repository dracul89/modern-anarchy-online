//! A mesh object turned into drawable parts: the frame tree flattened, each
//! triangle mesh with its world matrix, vertices, indices and material.
//!
//! The classes (from the original's randy31: `AnarchyReimagined`:
//! `dropin/randy31/src/{refframe,trimesh,mesh,trilist,material}.rs`):
//! * `RRefFrame_t` and its subclasses: `local_pos`, `local_rot` (a
//!   quaternion x, y, z, w), `scale`, an `anim_matrix` and an `anim` (an
//!   object, or -1); `chld` lists the children.
//! * `RTriMesh_t` (a frame): `data` is an `FAFTriMeshData_t` whose `mesh`
//!   values are `SimpleMesh`es.
//! * `SimpleMesh`: a `material`, a `trilist` (`TriList`: `triangles`, 16-bit
//!   indices), `vb_desc` (size 0x10, 0, the vertex format, the count) and
//!   `vertices` (that many vertices of the format).
//! * `FAFMaterial_t`: colours, `opac`ity and a `delta_state` (`RDeltaState`)
//!   whose `tch_text` values are `FAFTexture_t`s; a texture's `creator` is an
//!   `AnarchyTexCreator_t` giving the resource's type and instance.
//!
//! Matrices are Direct3D's: 16 floats, row-major, for row vectors (a point
//! `p` goes to `p * M`, the translation in the last row), so a child's
//! world matrix is `local * parent`. A frame with an animation takes its
//! matrix from `anim_matrix`; one without composes scale, rotation and
//! translation from its fields.
//!
//! Vertices have Direct3D's flexible vertex format: a position (XYZ, 12
//! bytes), then a normal (0x10, 12), diffuse (0x40, 4) and specular (0x80,
//! 4) colours and the texture coordinates (bits 8 to 11 count the pairs).

use std::fmt;

use crate::archive::{kind, Archive, Stream};
use crate::mesh::MeshObject;

pub type Matrix = [f32; 16];

#[derive(Debug)]
pub enum Error {
    /// The archive isn't shaped as a mesh is.
    Shape(&'static str),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Shape(what) => write!(f, "unexpected mesh archive: {what}"),
        }
    }
}

impl std::error::Error for Error {}

/// How a material's pixels go over what is behind them: its delta state's render states, as randy31 applies them
/// (`material.rs`: a material read from an archive is transparent when its delta state sets `ALPHABLENDENABLE`, 27;
/// the device's own blend is `SRCBLEND` 5 source alpha, `DESTBLEND` 6 one less source alpha, `randy.rs`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Blend {
    /// Opaque (or cut out by the texture's alpha).
    #[default]
    None,
    /// Blended by the pixel's alpha.
    Alpha,
    /// Added, weighted by the pixel's alpha (`DESTBLEND` 2, one: glows, beams).
    Add,
}

#[derive(Clone, Debug, Default)]
pub struct Material {
    pub name: String,
    pub diffuse: [f32; 3],
    pub specular: [f32; 3],
    pub ambient: [f32; 3],
    pub emissive: [f32; 3],
    pub opacity: f32,
    /// The resource (type, instance) of each texture, in channel order.
    pub textures: Vec<(u32, u32)>,
    /// Draw the texture opaque: its alpha channel isn't a cut-out mask (the
    /// character meshes' textures).
    pub ignore_alpha: bool,
    /// The texture's alpha channel is baked light, added to the lighting before the colour is multiplied in (the original's
    /// texture stages: stage 0 `COLOROP ADD, COLORARG1 TEXTURE|ALPHAREPLICATE, COLORARG2 DIFFUSE, ALPHAOP DISABLE`, stage 1
    /// `MODULATE TEXTURE, CURRENT`: the "lightedge"/"shadowtech" materials of the city buildings). Implies `ignore_alpha`.
    pub alpha_lights: bool,
    /// Plants (trees, bushes, grass ...), told by the mesh's file name: the renderer cuts their texture out at half alpha
    /// rather than blending it (`mao_render`'s `blend_of`).
    pub foliage: bool,
    /// How the pixels are blended (render state 27, with 19 and 20 for the factors).
    pub blend: Blend,
    /// What the texture's alpha does depends on whether it has any (randy31's `RMaterial_t` alpha modes 0 and 5, FUN_10040645,
    /// which ask the texture): the renderer knows, once it has the texture. With `alpha_lights`, the alpha of a texture that
    /// has any is light and nothing is blended; without, it is blended by that alpha. A texture without alpha is drawn whole.
    pub blend_by_texture: bool,
    /// A character mesh's material that uses its texture's alpha (the CAT material's flag 4, `catmesh::set_texture_alpha`):
    /// blended by it, where any other character material is drawn whole whatever its texture's alpha. Kept when the
    /// texture is swapped for the server's or a worn item's.
    pub texture_alpha: bool,
    /// The material turns depth writes off (`ZWRITEENABLE`, 14, set to 0).
    pub no_z_write: bool,
    /// The material's own alpha test (`ALPHATESTENABLE` 15 with a reference, `ALPHAREF` 24, above 0): pixels under it,
    /// 0 to 1, are not drawn.
    pub alpha_ref: Option<f32>,
    /// Both sides of the material's faces are drawn (`CULLMODE`, 22, set to 1, none: randy31's `RMaterial_t::IsTwoSided`).
    /// Without it the device's own state holds, 3: the faces whose corners run counter-clockwise on the screen, the ones
    /// turned away, are not drawn (`randy.rs`'s defaults).
    pub two_sided: bool,
    /// The mesh's rendering effect, given by its connectors' names ([`crate::attractors::rendering_effect`]): the same
    /// for every part of the mesh.
    pub effect: crate::attractors::RenderingEffect,
}

/// Whether a mesh's file name is a plant. The name is split into words at
/// anything but a letter, and a word counts when it ends (or, for a few, starts)
/// with a plant: `tropical_palmtree01` and `Nascense_wierdtrees_01` are plants,
/// `street_lights`, `Inferno_trophy` and `corner` are not.
pub fn is_foliage_name(name: &str) -> bool {
    const ENDS: &[&str] = &["tree", "trees", "bush", "bushes", "palm", "plant", "plants", "grass", "flower", "flowers", "shrub", "shrubs", "weed", "weeds", "vine", "vines", "cactus", "cacti", "fern", "ferns", "ivy", "wheat", "pine", "kelp", "seaweed"];
    const STARTS: &[&str] = &["grass", "flower", "shrub", "palm", "cactus", "weed", "bush"];
    let lower = name.to_ascii_lowercase();
    lower.split(|c: char| !c.is_ascii_alphabetic()).filter(|w| w.len() >= 3).any(|w| ENDS.iter().any(|e| w.ends_with(e)) || STARTS.iter().any(|s| w.starts_with(s)))
}

/// Whether a texture is ice, by its file name: a word of it `ice` or `iceberg` (`ice_ground`, `Ice_crack_frozen_river`,
/// `iceberg_side_tile_chunky`, `big_ice_texture_for_roof_in_penubra`, `ice2`). The Shadowlands' frozen ground and bergs;
/// not the creatures' "icy" skins nor the frozen trees.
pub fn is_ice_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let stem = lower.rsplit_once('.').map_or(lower.as_str(), |(s, _)| s);
    stem.split(|c: char| !c.is_ascii_alphabetic()).any(|w| w == "ice" || w == "iceberg")
}

/// Whether a triangle mesh's data is one of the occluder's bodies, by its name: the boxes a level designer put where a wall
/// or a building hides what is behind it. randy31's `RTriMesh_t::Process` (0x10049554) tests the name's first five characters
/// for `[OCC]` the first time it runs, keeps the answer in the mesh (+0x1be), and from then on returns before the mesh is
/// drawn or its frame's children are processed, unless `Debugger_t::m_nDebuggerMode` has bit 2 (the "OcclusionBodies" render
/// debug). The bodies' material is a half see-through magenta without a texture.
pub fn is_occluder_name(name: &str) -> bool {
    name.as_bytes().starts_with(b"[OCC]")
}

/// `MAO_OCCLUDERS=show`: the occluder's bodies are drawn, as the original's "OcclusionBodies" render debug draws them.
fn occluders_shown() -> bool {
    static SHOWN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *SHOWN.get_or_init(|| std::env::var("MAO_OCCLUDERS").is_ok_and(|v| v == "show"))
}

/// Whether a triangle mesh is one the original hides, by its name: a helper a modeller left in the file (the block that
/// stops a walker at a terminal, the anchor of a fire's or a halo's effect, an "invisible" floor), most of them without a
/// texture and with the exporter's default material, which the original gives a random light colour. DisplaySystem's
/// `VisualMesh_t` set-up (FUN_1006d49a) goes over every triangle mesh at or under the mesh's root and, where `strstr(name,
/// "invis")` finds the word, calls `RRefFrame_t::SetVisible(false, false)`: that frame alone, its children stay. The word
/// is looked for anywhere in the name and in lower case only.
pub fn is_hidden_name(name: &str) -> bool {
    name.contains("invis")
}

/// `MAO_HIDDEN_MESHES=show`: the meshes the original hides by their name are drawn.
fn hidden_shown() -> bool {
    static SHOWN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *SHOWN.get_or_init(|| std::env::var("MAO_HIDDEN_MESHES").is_ok_and(|v| v == "show"))
}

#[cfg(test)]
mod foliage_tests {
    use super::{is_foliage_name, is_hidden_name, is_ice_name, is_occluder_name};

    #[test]
    fn ice_is_told_by_a_word_of_the_name() {
        for name in ["ice_ground.png", "Ice_crack_frozen_river.png", "iceberg_side_tile_chunky.png", "big_ice_texture_for_roof_in_penubra.png", "ice2.png", "ice.png", "ice_crack_border_lars.png"] {
            assert!(is_ice_name(name), "{name}");
        }
        for name in ["spider_shadowlands_icy.png", "penumbra_frozen_jungletrees_leaves.png", "office_floor.png", "dice.png", "slice_of_pie.png", "police_car.png"] {
            assert!(!is_ice_name(name), "{name}");
        }
    }

    #[test]
    fn hidden_meshes_are_told_by_the_word_anywhere_in_lower_case() {
        for name in ["invis", "invis07", "invis_object", "invis_colis_stairs", "box_invis", "invisible floor"] {
            assert!(is_hidden_name(name), "{name}");
        }
        for name in ["", "Invis", "INVISIBLE", "in_vis", "Box02", "visible"] {
            assert!(!is_hidden_name(name), "{name}");
        }
    }

    #[test]
    fn occluder_bodies_are_told_by_their_first_five_characters() {
        for name in ["[OCC]", "[OCC]wall", "[OCC]16x16"] {
            assert!(is_occluder_name(name), "{name}");
        }
        for name in ["", "[OCC", "[occ]", " [OCC]", "OCC]", "[1]glass", "wall[OCC]"] {
            assert!(!is_occluder_name(name), "{name}");
        }
    }

    #[test]
    fn plants_are_told_from_lookalikes() {
        for plant in ["tropical_palmtree01.abiff", "Nascense_wierdtrees_01.abiff", "athens_grasspatch1.abiff", "Tir_fern2.abiff", "apt_plant01.abiff", "athens_cactus3.abiff", "hanging_ivy_dense.abiff", "enigma_bush1.abiff", "shadowlands_shrub0_new.abiff"] {
            assert!(is_foliage_name(plant), "{plant}");
        }
        for other in ["adonis_street_lights.abiff", "Inferno_dragon_trophy.abiff", "acg_machinery_corner-in1.abiff", "Alien_breeding_room.abiff", "ai_cloaktower.abiff", "treepinehut.abiff", "weapon_xan_1hedged.abiff"] {
            assert!(!is_foliage_name(other), "{other}");
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    /// A baked colour (a room's light map), RGBA: with alpha 255 it is added to the lighting as the original's emissive
    /// term; [`Vertex::UNBAKED`] (alpha 0) leaves the vertex to the scene's light.
    pub colour: [u8; 4],
}

impl Vertex {
    /// No baked colour: the vertex is lit by the scene alone.
    pub const UNBAKED: [u8; 4] = [255, 255, 255, 0];
}

/// A part's points or indices, shared by its clones: a part put in another model, or kept for the mouse, copies no
/// geometry. Read as a `Vec`; changing one that is shared copies it first, so a clone never sees the change.
#[derive(Clone, Debug, PartialEq)]
pub struct Shared<T>(std::sync::Arc<Vec<T>>);

impl<T> Default for Shared<T> {
    fn default() -> Self {
        Shared(Default::default())
    }
}

impl<T> From<Vec<T>> for Shared<T> {
    fn from(list: Vec<T>) -> Self {
        Shared(std::sync::Arc::new(list))
    }
}

impl<T> FromIterator<T> for Shared<T> {
    fn from_iter<I: IntoIterator<Item = T>>(list: I) -> Self {
        Shared(std::sync::Arc::new(list.into_iter().collect()))
    }
}

impl<T> std::ops::Deref for Shared<T> {
    type Target = Vec<T>;
    fn deref(&self) -> &Vec<T> {
        &self.0
    }
}

impl<T: Clone> std::ops::DerefMut for Shared<T> {
    fn deref_mut(&mut self) -> &mut Vec<T> {
        std::sync::Arc::make_mut(&mut self.0)
    }
}

impl<'a, T> IntoIterator for &'a Shared<T> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a, T: Clone> IntoIterator for &'a mut Shared<T> {
    type Item = &'a mut T;
    type IntoIter = std::slice::IterMut<'a, T>;
    fn into_iter(self) -> Self::IntoIter {
        std::sync::Arc::make_mut(&mut self.0).iter_mut()
    }
}

/// A triangle mesh with its world matrix.
#[derive(Clone, Debug)]
pub struct Part {
    pub name: String,
    pub world: Matrix,
    pub vertices: Shared<Vertex>,
    pub indices: Shared<u16>,
    pub material: Material,
}

#[derive(Clone, Debug, Default)]
pub struct Model {
    pub parts: Vec<Part>,
    /// Extra placements: each `(part index, matrix)` draws that part again with
    /// its world matrix followed by `matrix`. When there are any, the parts are
    /// drawn only through them (so a prop's geometry is stored once).
    pub instances: Vec<(usize, Matrix)>,
    /// A sheet of water over the ground, where the playfield has any.
    pub water: Option<Water>,
    /// The meshes the original's `LODManager` watches (the statels): each a range of the full mesh's parts and, when the
    /// database has its low-detail mesh (type 0xf696a, the same instance), the range of that one's parts, which are drawn
    /// in the full ones' place beyond the manager's distance and never on their own. A statel more than 50 of its radii
    /// from the camera is not drawn at all.
    pub lod_groups: Vec<(std::ops::Range<usize>, Option<std::ops::Range<usize>>)>,
}

/// The water: the playfield's liquid surfaces (world, Z up; `crate::liquid::surfaces` shapes and colours them as the
/// original does) when they are known, else a flat sheet at `level` over the box `min`–`max`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Water {
    pub level: f32,
    pub min: [f32; 2],
    pub max: [f32; 2],
    pub surfaces: Vec<crate::liquid::Surface>,
}

pub const IDENTITY: Matrix = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

/// `a * b` for row vectors: apply `a`, then `b`.
pub fn multiply(a: &Matrix, b: &Matrix) -> Matrix {
    let mut m = [0.0; 16];
    for r in 0..4 {
        for c in 0..4 {
            m[r * 4 + c] = (0..4).map(|k| a[r * 4 + k] * b[k * 4 + c]).sum();
        }
    }
    m
}

fn floats(bytes: &[u8]) -> Vec<f32> {
    bytes.chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect()
}

fn float_field(s: &Stream, name: &str) -> Option<Vec<f32>> {
    Some(floats(s.field("", name)?.values.first()?))
}

fn refs(s: &Stream, name: &str) -> Vec<i32> {
    s.field("0", name)
        .map(|f| f.values.iter().filter(|v| v.len() >= 4).map(|v| i32::from_le_bytes(v[..4].try_into().unwrap())).collect())
        .unwrap_or_default()
}

fn string(s: &Stream, name: &str) -> String {
    s.field("", name).and_then(|f| f.values.first()).map(|v| String::from_utf8_lossy(v).trim_end_matches('\0').to_string()).unwrap_or_default()
}

/// The matrix (for row vectors) that scales by `scale`, rotates by the
/// quaternion (x, y, z, w) and moves by `position`.
pub fn trs_matrix(position: [f32; 3], q: [f32; 4], scale: [f32; 3]) -> Matrix {
    let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
    let r = [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y + z * w), 2.0 * (x * z - y * w)],
        [2.0 * (x * y - z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z + x * w)],
        [2.0 * (x * z + y * w), 2.0 * (y * z - x * w), 1.0 - 2.0 * (x * x + y * y)],
    ];
    let mut m = IDENTITY;
    for i in 0..3 {
        for j in 0..3 {
            m[i * 4 + j] = r[i][j] * scale[i];
        }
    }
    m[12] = position[0];
    m[13] = position[1];
    m[14] = position[2];
    m
}

/// A frame's own matrix, as the original's `UpdateWorldMatrix` makes it: the
/// rotation, scale and position as a matrix, taken through the frame's
/// `anim_matrix` first (`anim_matrix * TRS`; a frame keeps one when it isn't
/// the identity, with or without an animation). A frame with an animation
/// keeps the saved `anim_matrix` too (randy31 `refframe.rs`, the frame's
/// reader: it goes into the animation's holder), until the animation is
/// played; its keys are not read here.
fn local_matrix(_a: &Archive, frame: &Stream) -> Matrix {
    let scale = float_field(frame, "scale").and_then(|v| v.first().copied()).unwrap_or(1.0);
    let q = float_field(frame, "local_rot").filter(|q| q.len() == 4).unwrap_or(vec![0.0, 0.0, 0.0, 1.0]);
    let p = float_field(frame, "local_pos").filter(|p| p.len() == 3).unwrap_or(vec![0.0; 3]);
    let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
    // The rotation as Direct3D's row-vector matrix.
    let r = [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y + z * w), 2.0 * (x * z - y * w)],
        [2.0 * (x * y - z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z + x * w)],
        [2.0 * (x * z + y * w), 2.0 * (y * z - x * w), 1.0 - 2.0 * (x * x + y * y)],
    ];
    let mut m = IDENTITY;
    for i in 0..3 {
        for j in 0..3 {
            m[i * 4 + j] = r[i][j] * scale;
        }
    }
    m[12] = p[0];
    m[13] = p[1];
    m[14] = p[2];
    match float_field(frame, "anim_matrix").filter(|a| a.len() == 16) {
        Some(a) => {
            let a: Matrix = a.try_into().unwrap();
            multiply(&a, &m)
        }
        None => m,
    }
}

fn rgb(s: &Stream, name: &str) -> [f32; 3] {
    float_field(s, name).filter(|v| v.len() >= 3).map(|v| [v[0], v[1], v[2]]).unwrap_or([1.0; 3])
}

fn material(a: &Archive, index: i32) -> Material {
    let Some(m) = (index >= 0).then(|| a.objects.get(index as usize)).flatten() else { return Material { opacity: 1.0, ..Default::default() } };
    let mut textures = Vec::new();
    let mut alpha_lights = false;
    let (mut blend, mut no_z_write, mut alpha_ref) = (Blend::None, false, None);
    let mut two_sided = false;
    if let Some(state) = m.int("0", "delta_state").and_then(|i| a.objects.get(i as usize)) {
        // The texture stage states of stage 0 (`tstm_count` says how many belong to each stage): an `ALPHAOP` (4) of `DISABLE` (1)
        // leaves the pixel's alpha at the vertex's, so the texture's alpha is not a mask; with `COLORARG1` (2) = `TEXTURE |
        // ALPHAREPLICATE` (0x22) it is light added to the diffuse.
        let ints = |name: &str| -> Vec<i32> { state.field("", name).map(|f| f.values.iter().map(|v| i32::from_le_bytes(v[..4].try_into().unwrap_or([0; 4]))).collect()).unwrap_or_default() };
        let stage0 = ints("tstm_count").first().copied().unwrap_or(0).max(0) as usize;
        let states: Vec<(i32, i32)> = ints("tst_type").into_iter().zip(ints("tst_value")).take(stage0).collect();
        // The render states: alpha blending and its factors, depth writes, the alpha test.
        let render: Vec<(i32, i32)> = ints("rst_type").into_iter().zip(ints("rst_value")).collect();
        let state_of = |s: i32| render.iter().find(|r| r.0 == s).map(|r| r.1);
        if state_of(27) == Some(1) {
            blend = if state_of(20) == Some(2) { Blend::Add } else { Blend::Alpha };
        }
        no_z_write = state_of(14) == Some(0);
        two_sided = state_of(22) == Some(1);
        alpha_ref = (state_of(15) == Some(1)).then(|| state_of(24).unwrap_or(0)).filter(|&r| r > 0).map(|r| (r & 0xff) as f32 / 255.0);
        let alpha_off = states.contains(&(4, 1));
        let replicate = states.iter().any(|&(t, v)| t == 2 && v & 0x20 != 0);
        alpha_lights = alpha_off && replicate;
        for t in refs(state, "tch_text") {
            let creator = a.objects.get(t as usize).and_then(|t| t.int("0", "creator")).and_then(|c| a.objects.get(c as usize));
            if let Some(c) = creator {
                if let (Some(kind), Some(instance)) = (c.int("", "type"), c.int("", "inst")) {
                    textures.push((kind as u32, instance as u32));
                }
            }
        }
    }
    Material {
        name: string(m, "name"),
        diffuse: rgb(m, "diff"),
        specular: rgb(m, "spec"),
        ambient: rgb(m, "ambi"),
        emissive: rgb(m, "emis"),
        opacity: float_field(m, "opac").and_then(|v| v.first().copied()).unwrap_or(1.0),
        textures,
        ignore_alpha: alpha_lights,
        alpha_lights,
        foliage: false,
        // (a texture whose alpha is light is not a blend's alpha)
        blend: if alpha_lights { Blend::None } else { blend },
        blend_by_texture: false,
        texture_alpha: false,
        no_z_write,
        alpha_ref,
        two_sided,
        effect: crate::attractors::RenderingEffect::None,
    }
}

/// The bytes a vertex of the format takes, and where its normal and first
/// texture coordinates are (if it has them).
fn layout(format: u32) -> (usize, Option<usize>, Option<usize>) {
    let mut at = match format & 0xe {
        2 => 12,
        4 => 16,
        6 => 16,
        8 => 20,
        10 => 24,
        12 => 28,
        14 => 32,
        _ => 0,
    };
    let mut normal = None;
    if format & 0x10 != 0 {
        normal = Some(at);
        at += 12;
    }
    if format & 0x40 != 0 {
        at += 4;
    }
    if format & 0x80 != 0 {
        at += 4;
    }
    let textures = (format >> 8) & 0xf;
    let uv = (textures > 0).then_some(at);
    at += textures as usize * 8;
    (at, normal, uv)
}

fn simple_mesh(a: &Archive, s: &Stream, name: &str, world: Matrix, out: &mut Vec<Part>) -> Result<(), Error> {
    let desc = s.field("", "vb_desc").and_then(|f| f.values.first()).ok_or(Error::Shape("a mesh without a vertex description"))?;
    if desc.len() < 16 {
        return Err(Error::Shape("a short vertex description"));
    }
    let format = u32::from_le_bytes(desc[8..12].try_into().unwrap());
    let count = u32::from_le_bytes(desc[12..16].try_into().unwrap()) as usize;
    let data = s.field("", "vertices").and_then(|f| f.values.first()).ok_or(Error::Shape("a mesh without vertices"))?;
    let (stride, normal, uv) = layout(format);
    if stride == 0 || data.len() < stride * count {
        return Err(Error::Shape("vertex data shorter than its description"));
    }
    let f = |at: usize| f32::from_le_bytes(data[at..at + 4].try_into().unwrap());
    let vertices: Vec<Vertex> = (0..count)
        .map(|i| {
            let b = i * stride;
            Vertex {
                position: [f(b), f(b + 4), f(b + 8)],
                normal: normal.map(|n| [f(b + n), f(b + n + 4), f(b + n + 8)]).unwrap_or_default(),
                uv: uv.map(|t| [f(b + t), f(b + t + 4)]).unwrap_or_default(),
                colour: Vertex::UNBAKED,
            }
        })
        .collect();
    let indices: Vec<u16> = s
        .int("0", "trilist")
        .and_then(|i| a.objects.get(i as usize))
        .and_then(|t| t.field("", "triangles"))
        .and_then(|f| f.values.first())
        .map(|b| b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect())
        .unwrap_or_default();
    // MAO_PART_SKIP=<text>: leave out the parts whose material name contains the text (to tell which part is which in a view).
    if let Ok(skip) = std::env::var("MAO_PART_SKIP") {
        if material(a, s.int("0", "material").unwrap_or(-1)).name.contains(&skip) {
            return Ok(());
        }
    }
    // MAO_PART_BOUNDS=1: each part's extent and index range as read, to tell a bad decode from a bad placement.
    if std::env::var_os("MAO_PART_BOUNDS").is_some() {
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for v in &vertices {
            for k in 0..3 {
                lo[k] = lo[k].min(v.position[k]);
                hi[k] = hi[k].max(v.position[k]);
            }
        }
        let top = indices.iter().copied().max().unwrap_or(0);
        let m = material(a, s.int("0", "material").unwrap_or(-1));
        eprintln!("part {name:?}: format {format:#x} stride {stride} {count} vertices, {} indices (max {top}), from {lo:?} to {hi:?}, material {:?} textures {:x?} opacity {} alpha lights {}", indices.len(), m.name, m.textures, m.opacity, m.alpha_lights);
    }
    out.push(Part { name: name.to_string(), world, vertices: vertices.into(), indices: indices.into(), material: material(a, s.int("0", "material").unwrap_or(-1)) });
    Ok(())
}

fn walk(a: &Archive, index: i32, parent: &Matrix, depth: usize, root: Root, out: &mut Vec<Part>, chain: &mut Vec<Step>, anims: &mut Vec<Option<Animated>>, connectors: &mut Vec<(String, Matrix)>) -> Result<(), Error> {
    if depth > 64 {
        return Err(Error::Shape("a frame tree deeper than 64"));
    }
    let Some(frame) = (index >= 0).then(|| a.objects.get(index as usize)).flatten() else { return Ok(()) };
    // A placed mesh (a statel, a door or machine of the playfield) does not get its root frame's position: that is the pivot the
    // exporter stored there (a door mesh keeps `local_pos` (0, 0.96, 3.81) on its root, cancelled on the leaf's frame and added back by
    // the leaf's animation, which hung the leaves 3.8 m from the door's place), while its rotation and scale do apply (signs came out
    // upside down without them). An attached mesh (a head, worn gear) keeps the whole root transform: its position is the neck's.
    // A dynel (a door, a machine) gets none of it: `RRefFrame_t::UpdateWorldMatrix` composes the animation's matrix with the frame's
    // local position and rotation, and the game sets a dynel's root to the object's place, so the exporter's root transform is
    // replaced; the animated frames under it carry the root's inverse in their local transform and their pose in the animation's
    // matrix, which puts them at the object's place (Old Athen's sliding doors, whose root turns a quarter: with the root's rotation
    // kept the leaves stood across the opening). The root's own animation stays: its matrix is not part of the local transform the
    // game overwrites and `UpdateWorldMatrix` still puts it in front (randy31 `refframe.rs`: a frame saved with an `anim_matrix`
    // and no animation keeps the matrix in a holder of its own). Thirteen of the 656 meshes the playfields' built-in things use
    // have one: flat things modelled upright and laid down or turned by it (the 4 m ring that marks a shuttle's door, which also
    // scrolls its texture and stood on its edge without it, posters, wall panels, buttons).
    //
    // 2026-11-15: a statel is the same thing to the original as a dynel here. Its `VisualMesh_t` has a frame of its own
    // that takes the place (N3 FUN_1002435c: `SetPosition`, `SetRotation`, `SetScale`), and the loaded mesh's root is
    // put under it "at the origin, unrotated" (DisplaySystem FUN_1006d7b9, `asyncmesh.rs` `attach`: the root's position
    // and rotation are overwritten, its scale and its saved matrix are not). Until then a statel's root kept its
    // rotation and scale but lost the *matrix's* translation with the position, which is not a pivot to drop: the
    // exporter stores the vertices about their middle and the matrix puts them back. 1,205 of the 7,245 meshes the
    // statels use have such a shift (`--example rootframes`), no root has a rotation or a scale of its own: the org
    // headquarters' lobby stood 4.99 under its floor with only the top half of its tunnel showing, a bar's bottles
    // 1.1 m beside their shelves, the commonest grass tuft (20,018 statels) 2.9 m from its place.
    let world = match root {
        Root::Placed | Root::None if depth == 0 => {
            let scale = root_scale(frame);
            multiply(&saved_anim_matrix(frame).map_or(scale, |m| multiply(&m, &scale)), parent)
        }
        _ => multiply(&local_matrix(a, frame), parent),
    };
    chain.push(match root {
        Root::Placed | Root::None if depth == 0 => Step { trs: root_scale(frame), saved: saved_anim_matrix(frame), keys: keys(a, frame).map(std::sync::Arc::new) },
        _ => Step { trs: trs_of(frame), saved: saved_anim_matrix(frame), keys: keys(a, frame).map(std::sync::Arc::new) },
    });
    // (the frame's connector, an `RRefFrameConnector` with a name: where something is attached, or an effect is made)
    if let Some(c) = frame.int("0", "conn").filter(|c| *c >= 0).and_then(|c| a.objects.get(c as usize)) {
        connectors.push((string(c, "name"), world));
    }
    if a.class(index as usize) == Some("RTriMesh_t") {
        if let Some(data) = frame.int("0", "data").and_then(|d| a.objects.get(d as usize)) {
            let name = string(data, "name");
            // (an occluder's body: neither it nor what hangs under its frame is drawn)
            if is_occluder_name(&name) && !occluders_shown() {
                chain.pop();
                return Ok(());
            }
            // (a mesh the original hides by its name gives no parts; what hangs under its frame is still drawn)
            let hidden = is_hidden_name(&name) && !hidden_shown();
            for m in refs(data, "mesh").into_iter().filter(|_| !hidden) {
                if let Some(s) = a.objects.get(m as usize) {
                    let before = out.len();
                    simple_mesh(a, s, &name, world, out)?;
                    if out.len() > before {
                        anims.push(chain.iter().any(|s| s.keys.is_some()).then(|| Animated { chain: chain.clone() }));
                    }
                }
            }
        }
    }
    for child in refs(frame, "chld") {
        walk(a, child, &world, depth + 1, root, out, chain, anims, connectors)?;
    }
    chain.pop();
    Ok(())
}

/// A frame's animation (`FAFAnim_t`, the original's randy31 `RKeyFrameAnimation_t`: `AnarchyReimagined`
/// `dropin/randy31/src/keyanim.rs`): keys at times for the translation (`trans_keys`, 16 bytes: x y z, the time), the
/// rotation (`rot_keys`, 20: a quaternion x y z w, the time), the visibility (`vis_keys`, 8: the time, a flag byte) and the
/// texture transform (`uv_keys`, 24: the u and v scales, the u and v offsets, the time, whether the offsets are blended); its
/// length (`tot_time`) and whether it loops (`loop`).
#[derive(Clone, Debug, Default)]
pub struct Keys {
    pub length: f32,
    pub looped: bool,
    pub translations: Vec<([f32; 3], f32)>,
    pub rotations: Vec<([f32; 4], f32)>,
    pub visibility: Vec<(f32, bool)>,
    pub textures: Vec<([f32; 4], f32, bool)>,
}

impl Keys {
    /// FUN_10028fde: the animation's matrix (the rotation and the translation; the rest the identity's) and visibility at
    /// `time` (past the length: its remainder when looping, else the length; each track no later than its last key), the
    /// translation blended and the rotation slerped between the keys about it.
    pub fn evaluate(&self, time: f32) -> (Matrix, bool) {
        let mut t = time;
        if self.length < t {
            t = if self.looped && self.length > 0.0 { t % self.length } else { self.length };
        }
        // (the key at or before `t` and the share of the way to the next)
        fn around(times: &[f32], t: f32) -> (usize, Option<(usize, f32)>) {
            let last = times.len() - 1;
            let t = t.min(times[last]);
            let k = times.iter().rposition(|&k| k <= t).unwrap_or(0);
            if times[k] == t || k == last {
                (k, None)
            } else {
                (k, Some((k + 1, (t - times[k]) / (times[k + 1] - times[k]))))
            }
        }
        let mut p = [0.0; 3];
        if !self.translations.is_empty() {
            let times: Vec<f32> = self.translations.iter().map(|k| k.1).collect();
            p = match around(&times, t) {
                (k, None) => self.translations[k].0,
                (k, Some((n, f))) => {
                    let (a, b) = (self.translations[k].0, self.translations[n].0);
                    [0, 1, 2].map(|i| a[i] * (1.0 - f) + b[i] * f)
                }
            };
        }
        let mut q = [0.0, 0.0, 0.0, 1.0];
        if !self.rotations.is_empty() {
            let times: Vec<f32> = self.rotations.iter().map(|k| k.1).collect();
            q = match around(&times, t) {
                (k, None) => self.rotations[k].0,
                (k, Some((n, f))) => crate::catanim::slerp(self.rotations[k].0, self.rotations[n].0, f),
            };
        }
        let visible = if self.visibility.is_empty() {
            true
        } else {
            let times: Vec<f32> = self.visibility.iter().map(|k| k.0).collect();
            self.visibility[around(&times, t).0].1
        };
        (trs_matrix(p, q, [1.0; 3]), visible)
    }

    /// The texture transform at `time` (u scale, v scale, u offset, v offset), when there are two keys or more: the
    /// scales blended between the keys about it, the offsets too when the key says so, else the key's (FUN_10028fde's tail).
    pub fn texture(&self, time: f32) -> Option<[f32; 4]> {
        if self.textures.len() < 2 {
            return None;
        }
        let mut t = time;
        if self.length < t {
            t = if self.looped && self.length > 0.0 { t % self.length } else { self.length };
        }
        let last = self.textures.len() - 1;
        let t = t.min(self.textures[last].1);
        let k = self.textures.iter().rposition(|k| k.1 <= t).unwrap_or(0);
        let (v0, t0, blend) = self.textures[k];
        if t0 == t || k == last {
            return Some(v0);
        }
        let (v1, t1, _) = self.textures[k + 1];
        let f = (t - t0) / (t1 - t0);
        let mix = |i: usize| v1[i] * f + v0[i] * (1.0 - f);
        Some(if blend { [mix(0), mix(1), mix(2), mix(3)] } else { [mix(0), mix(1), v0[2], v0[3]] })
    }
}

/// One frame on the way from a mesh's root to a part: its own transform, the `anim_matrix` it was saved with and its
/// animation.
#[derive(Clone, Debug)]
pub struct Step {
    trs: Matrix,
    saved: Option<Matrix>,
    keys: Option<std::sync::Arc<Keys>>,
}

/// A part whose frames (its own or one above it) are animated: its world matrix at a time, as the original's
/// `RRefFrame_t::SetAnimationTime` (each animated frame's matrix evaluated at the time wrapped into its length, its length
/// itself for a whole multiple) and `UpdateWorldMatrix` (`anim * TRS * parent`) make it.
#[derive(Clone, Debug)]
pub struct Animated {
    chain: Vec<Step>,
}

impl Animated {
    /// The part's world matrix at `time` (seconds) and whether its frames are all visible.
    pub fn world_at(&self, time: f32) -> (Matrix, bool) {
        let mut world = IDENTITY;
        let mut visible = true;
        for s in &self.chain {
            let anim = match &s.keys {
                Some(k) => {
                    let mut t = if k.length > 0.0 { time % k.length } else { 0.0 };
                    if t == 0.0 && time > 0.0 {
                        t = k.length;
                    }
                    let (m, v) = k.evaluate(t);
                    visible &= v;
                    Some(m)
                }
                None => s.saved,
            };
            let m = anim.map_or(s.trs, |a| multiply(&a, &s.trs));
            world = multiply(&m, &world);
        }
        (world, visible)
    }

    /// The texture transform of the part's own frame's animation at `time` (visual.rs `rasterize`: stage 0's texture matrix,
    /// `u * a + c`, `v * b + d`).
    pub fn texture_at(&self, time: f32) -> Option<[f32; 4]> {
        let k = self.chain.last()?.keys.as_ref()?;
        let mut t = if k.length > 0.0 { time % k.length } else { 0.0 };
        if t == 0.0 && time > 0.0 {
            t = k.length;
        }
        k.texture(t)
    }

    /// Whether anything about the part changes with time (its place, its visibility or its texture), sampled across its
    /// length.
    pub fn moves(&self) -> bool {
        let length = self.length();
        if length <= 0.0 {
            return false;
        }
        let (w0, v0) = self.world_at(0.0);
        let u0 = self.texture_at(0.0);
        (1..=16).any(|k| {
            let t = length * k as f32 / 16.0;
            let (w, v) = self.world_at(t);
            v != v0 || w.iter().zip(&w0).any(|(a, b)| (a - b).abs() > 1e-4) || self.texture_at(t) != u0
        })
    }

    /// Whether every animation in its chain loops (the keyframe animation's `loop` flag).
    pub fn looped(&self) -> bool {
        self.chain.iter().filter_map(|s| s.keys.as_ref()).all(|k| k.looped)
    }

    /// The longest of its animations (the "animation tree's total time", `GetAnimationTreeTotalTime`).
    pub fn length(&self) -> f32 {
        self.chain.iter().filter_map(|s| s.keys.as_ref().map(|k| k.length)).fold(0.0, f32::max)
    }
}

/// What is left of a placed mesh's root frame's own transform once the game has put it "at the origin, unrotated": its
/// scale.
fn root_scale(frame: &Stream) -> Matrix {
    let scale = float_field(frame, "scale").and_then(|v| v.first().copied()).unwrap_or(1.0);
    trs_matrix([0.0; 3], [0.0, 0.0, 0.0, 1.0], [scale; 3])
}

/// A frame's own transform: its rotation, scale and position.
fn trs_of(frame: &Stream) -> Matrix {
    let scale = float_field(frame, "scale").and_then(|v| v.first().copied()).unwrap_or(1.0);
    let q = float_field(frame, "local_rot").filter(|q| q.len() == 4).unwrap_or(vec![0.0, 0.0, 0.0, 1.0]);
    let p = float_field(frame, "local_pos").filter(|p| p.len() == 3).unwrap_or(vec![0.0; 3]);
    trs_matrix([p[0], p[1], p[2]], [q[0], q[1], q[2], q[3]], [scale; 3])
}

fn saved_anim_matrix(frame: &Stream) -> Option<Matrix> {
    float_field(frame, "anim_matrix").filter(|a| a.len() == 16).map(|a| a.try_into().unwrap())
}

/// A frame's animation's keys, when it has an animation.
fn keys(a: &Archive, frame: &Stream) -> Option<Keys> {
    let anim = a.objects.get(usize::try_from(frame.int("0", "anim")?).ok()?)?;
    let data = |name: &str| anim.field("", name).and_then(|f| f.values.first()).map(|v| floats(v)).unwrap_or_default();
    let translations: Vec<([f32; 3], f32)> = data("trans_keys").chunks_exact(4).map(|k| ([k[0], k[1], k[2]], k[3])).collect();
    let rotations: Vec<([f32; 4], f32)> = data("rot_keys").chunks_exact(5).map(|k| ([k[0], k[1], k[2], k[3]], k[4])).collect();
    let visibility: Vec<(f32, bool)> = anim
        .field("", "vis_keys")
        .and_then(|f| f.values.first())
        .map(|v| v.chunks_exact(8).map(|k| (f32::from_le_bytes(k[..4].try_into().unwrap()), k[4] != 0)).collect())
        .unwrap_or_default();
    let textures: Vec<([f32; 4], f32, bool)> = anim
        .field("", "uv_keys")
        .and_then(|f| f.values.first())
        .map(|v| v.chunks_exact(24).map(|k| { let f = floats(k); ([f[0], f[1], f[2], f[3]], f[4], u32::from_le_bytes(k[20..24].try_into().unwrap()) != 0) }).collect())
        .unwrap_or_default();
    if translations.is_empty() && rotations.is_empty() && visibility.is_empty() && textures.is_empty() {
        return None;
    }
    let length = float_field(anim, "tot_time").and_then(|v| v.first().copied()).unwrap_or(0.0);
    let looped = anim.field("", "loop").and_then(|f| f.values.first()).and_then(|v| v.first()).is_some_and(|&b| b != 0);
    Some(Keys { length, looped, translations, rotations, visibility, textures })
}

/// The drawable parts of a mesh object, as an attached mesh (a head, worn gear): the whole root transform applies.
pub fn build(mesh: &MeshObject) -> Result<Model, Error> {
    build_with(mesh, Root::Full)
}

/// The drawable parts of a mesh object placed in the world (a statel, a door, a machine): the root frame's position is left out
/// (see `walk`).
pub fn build_placed(mesh: &MeshObject) -> Result<Model, Error> {
    build_with(mesh, Root::Placed)
}

/// The drawable parts of a mesh object that is a dynel of the playfield (a door, a machine): the game sets the root frame's
/// local transform to the object's place, so none of the exporter's root transform applies (see `walk`).
pub fn build_dynel(mesh: &MeshObject) -> Result<Model, Error> {
    build_with(mesh, Root::None)
}

/// A mesh's root frame as stored: what the exporter left in its local transform and the matrix it was saved with.
pub struct RootFrame {
    pub position: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: f32,
    pub anim_matrix: Option<Matrix>,
    /// The frame has an animation of its own.
    pub animated: bool,
}

/// The root frames of a mesh (one, as a rule), for surveys of what the placement rules leave out.
pub fn root_frames(mesh: &MeshObject) -> Vec<RootFrame> {
    let a = &mesh.archive;
    refs(&a.root, "obj")
        .into_iter()
        .filter_map(|i| (i >= 0).then(|| a.objects.get(i as usize)).flatten())
        .map(|frame| {
            let p = float_field(frame, "local_pos").filter(|p| p.len() == 3).unwrap_or(vec![0.0; 3]);
            let q = float_field(frame, "local_rot").filter(|q| q.len() == 4).unwrap_or(vec![0.0, 0.0, 0.0, 1.0]);
            RootFrame {
                position: [p[0], p[1], p[2]],
                rotation: [q[0], q[1], q[2], q[3]],
                scale: float_field(frame, "scale").and_then(|v| v.first().copied()).unwrap_or(1.0),
                anim_matrix: saved_anim_matrix(frame),
                animated: keys(a, frame).is_some(),
            }
        })
        .collect()
}

/// A mesh's triangle meshes in the order the original hands a statel's colours to them (DisplaySystem
/// `VisualMesh_t::SetVertexColours`, `dropin/displaysystem/src/visualmesh.rs`: randy31's frame walk, each frame before its
/// children and the children in the reverse of the file's order, as `RRefFrame_t::AddChild` puts each new one first), each
/// with its simple meshes' vertex counts (their `vb_desc`): one colour per vertex, simple mesh after simple mesh.
pub fn colour_order(mesh: &MeshObject) -> Vec<Vec<usize>> {
    fn visit(a: &Archive, index: i32, depth: usize, out: &mut Vec<Vec<usize>>) {
        let Some(frame) = (index >= 0 && depth <= 64).then(|| a.objects.get(index as usize)).flatten() else { return };
        if a.class(index as usize) == Some("RTriMesh_t") {
            if let Some(data) = frame.int("0", "data").and_then(|d| a.objects.get(d as usize)) {
                let counts = refs(data, "mesh")
                    .into_iter()
                    .filter_map(|m| a.objects.get(m as usize))
                    .map(|s| s.field("", "vb_desc").and_then(|f| f.values.first()).filter(|d| d.len() >= 16).map_or(0, |d| u32::from_le_bytes(d[12..16].try_into().unwrap()) as usize))
                    .collect();
                out.push(counts);
            }
        }
        for child in refs(frame, "chld").into_iter().rev() {
            visit(a, child, depth + 1, out);
        }
    }
    let mut out = Vec::new();
    for root in refs(&mesh.archive.root, "obj") {
        visit(&mesh.archive, root, 0, &mut out);
    }
    out
}

/// How much of a mesh's root frame transform applies.
#[derive(Clone, Copy, PartialEq)]
enum Root {
    /// All of it (attached meshes).
    Full,
    /// Its scale and its saved matrix, not its position or rotation (statels: see `walk`).
    Placed,
    /// The same (dynels: the game overwrites the root's position and rotation with the object's place).
    None,
}

fn build_with(mesh: &MeshObject, root: Root) -> Result<Model, Error> {
    let a = &mesh.archive;
    let _ = a;
    Ok(build_animated(mesh, root)?.0)
}

/// The parts and, for each, its animation (when a frame on its way from the root has one).
fn build_animated(mesh: &MeshObject, root: Root) -> Result<(Model, Vec<Option<Animated>>), Error> {
    let a = &mesh.archive;
    let (mut parts, mut anims, mut chain, mut connectors) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for root_frame in refs(&a.root, "obj") {
        walk(a, root_frame, &IDENTITY, 0, root, &mut parts, &mut chain, &mut anims, &mut connectors)?;
    }
    let effect = crate::attractors::rendering_effect(connectors.iter().map(|(name, _)| name.as_str()));
    for part in &mut parts {
        with_effect(&mut part.material, effect);
    }
    let _ = kind::OBJECT;
    Ok((Model { parts, instances: Vec::new(), water: None, lod_groups: Vec::new() }, anims))
}

/// A material of a mesh under a rendering effect. The space effect's draw (DisplaySystem FUN_1006c005, effect 2) does not
/// apply the materials' own states: only its `SpaceDeltaState` (FUN_1006c61d: lighting on, depth writes on, fog off;
/// stage 0 the texture times the diffuse colour) over the device's, which draws opaque, whole and one-sided; the
/// texture is the material's own (`RMaterial_t::GetTexture(0)`). The hologram's and the clear's are not drawn by this
/// client: no mesh of the game's names either, and the hologram's textures (0x28022, 0x28023) are not in its database.
fn with_effect(material: &mut Material, effect: crate::attractors::RenderingEffect) {
    material.effect = effect;
    if effect == crate::attractors::RenderingEffect::Space {
        material.blend = Blend::None;
        material.blend_by_texture = false;
        material.alpha_lights = false;
        material.ignore_alpha = true;
        material.alpha_ref = None;
        material.no_z_write = false;
        material.two_sided = false;
    }
}

/// The connectors of a mesh placed in the world (a statel): each one's name and the matrix of the frame it is on, in the
/// mesh's own space as [`build_placed`] has the parts (at rest: a frame's animation is not run).
pub fn connectors_placed(mesh: &MeshObject) -> Result<Vec<(String, Matrix)>, Error> {
    let a = &mesh.archive;
    let (mut parts, mut anims, mut chain, mut connectors) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for root_frame in refs(&a.root, "obj") {
        walk(a, root_frame, &IDENTITY, 0, Root::Placed, &mut parts, &mut chain, &mut anims, &mut connectors)?;
    }
    Ok(connectors)
}

/// The connectors of a mesh as [`build`] has its parts (the whole root transform applies): each one's name and the
/// matrix of the frame it is on, at rest. The character creation's meshes name the places its figures stand on this
/// way (`breed_0` to `breed_6`, `character_0` ...: GUI.dll's `CCCharacter_t::MoveToConnector`).
pub fn connectors(mesh: &MeshObject) -> Result<Vec<(String, Matrix)>, Error> {
    let a = &mesh.archive;
    let (mut parts, mut anims, mut chain, mut connectors) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for root_frame in refs(&a.root, "obj") {
        walk(a, root_frame, &IDENTITY, 0, Root::Full, &mut parts, &mut chain, &mut anims, &mut connectors)?;
    }
    Ok(connectors)
}

/// [`build_dynel`]'s parts with their animations (a door's leaves, a Whom-Pah's creature), one per part.
pub fn build_dynel_animated(mesh: &MeshObject) -> Result<(Model, Vec<Option<Animated>>), Error> {
    build_animated(mesh, Root::None)
}

/// [`build_placed`]'s parts with their animations, one per part.
pub fn build_placed_animated(mesh: &MeshObject) -> Result<(Model, Vec<Option<Animated>>), Error> {
    build_animated(mesh, Root::Placed)
}

/// [`build`]'s parts with their animations, one per part (the character creation's suns, stars and shuttle).
pub fn build_full_animated(mesh: &MeshObject) -> Result<(Model, Vec<Option<Animated>>), Error> {
    build_animated(mesh, Root::Full)
}
