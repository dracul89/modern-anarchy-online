//! The planet map: `cd_image/textures/PlanetMap/normal/PlanetMapIndexNormal.txt` names the map (`Name`, `Type Rubika`,
//! `CoordsFile`) and its zoom levels, each `File <bin>`, `TextureSize 128`, `Size w h`, `Tiles cols rows`,
//! `MapRect left top right bottom` and a `FilePos` per tile: a 128×128 PNG at that offset of the file, the tiles laid
//! out column by column (the first `rows` tiles are the leftmost column, top to bottom). `MapCoordinates.xml` gives each playfield's place on it: `<Playfield id x xscale z zscale>`.
//!
//! GUI.dll's `PlanetMapView_c` (FUN_1004d1cf reads the index, FUN_1004c6cb the coordinates) puts a world position on
//! the map as FUN_1004bedd does: the playfield's `x`/`z` plus the position are world coordinates, less the map's
//! origin (31022, 24880, `_DAT_101b1260` / `_DAT_101b1258`), scaled by the level's rectangle over the map's extent
//! (18751 by 24115, `_DAT_101b1250` / `_DAT_101b1248`) and the playfield's scales, from the rectangle's left; the
//! vertical is turned over (north up).
//!
//! A map can be made here too: [`pack`] cuts a picture into a level's tiles and [`PlanetMap::index_text`] writes the
//! index (the `planetmapbuild` example makes a map's folder of pictures, a `.psd`'s flattened one among them).

use std::path::Path;

pub const ORIGIN: (f32, f32) = (31022.0, 24880.0);
pub const EXTENT: (f32, f32) = (18751.0, 24115.0);

#[derive(Clone, Debug)]
pub struct Level {
    pub file: String,
    pub texture_size: u32,
    pub size: (u32, u32),
    pub tiles: (u32, u32),
    /// left, top, right, bottom
    pub rect: [i32; 4],
    pub positions: Vec<u64>,
}

#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub x: f32,
    pub xscale: f32,
    pub z: f32,
    pub zscale: f32,
}

#[derive(Clone, Debug, Default)]
pub struct PlanetMap {
    pub name: String,
    /// `Type`: `Rubika` or `Shadowlands` (FUN_1004cb15 sorts the maps by it: `PlanetMapIndexFile` and
    /// `ShadowlandMapIndexFile`).
    pub kind: String,
    /// `CoordsFile`, from the maps' folder.
    pub coords_file: String,
    pub levels: Vec<Level>,
    pub places: std::collections::HashMap<u32, Place>,
    /// The maps' folder (`textures/PlanetMap/`) the index was read from: the files are named from it.
    pub root: std::path::PathBuf,
}

/// An index file found in a maps' folder: the folder, its path from there (`SaavicksMap/saavicksmap.txt`), its `Name`
/// and `Type`.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub root: std::path::PathBuf,
    pub index: String,
    pub name: String,
    pub kind: String,
}

/// The index files (`*.txt` with a `Type` and a `File`) one folder deep in each maps' folder, in the folders' order; an
/// index path found in an earlier folder hides the same one in a later folder.
pub fn discover(roots: &[std::path::PathBuf]) -> Vec<Found> {
    let mut out: Vec<Found> = Vec::new();
    for root in roots {
        let Ok(dirs) = std::fs::read_dir(root) else { continue };
        let mut dirs: Vec<_> = dirs.flatten().filter(|d| d.path().is_dir()).collect();
        dirs.sort_by_key(|d| d.file_name());
        for dir in dirs {
            let Ok(files) = std::fs::read_dir(dir.path()) else { continue };
            let mut files: Vec<_> = files.flatten().filter(|f| f.path().extension().is_some_and(|e| e.eq_ignore_ascii_case("txt"))).collect();
            files.sort_by_key(|f| f.file_name());
            for f in files {
                let Ok(bytes) = std::fs::read(f.path()) else { continue };
                let text = String::from_utf8_lossy(&bytes);
                if !text.lines().any(|l| l.starts_with("File ")) {
                    continue;
                }
                let map = PlanetMap::parse_index(&text);
                if map.kind.is_empty() {
                    continue;
                }
                let index = format!("{}/{}", dir.file_name().to_string_lossy(), f.file_name().to_string_lossy());
                if out.iter().any(|o| o.index.eq_ignore_ascii_case(&index)) {
                    continue;
                }
                out.push(Found { root: root.clone(), index, name: map.name, kind: map.kind });
            }
        }
    }
    out
}

/// A level made of a picture: its tiles (`texture_size` a side, the last column's and row's filled out with black)
/// as PNGs one behind the other, the columns in turn and each from its top, and the level that names their places.
/// The level's file and rectangle are left for the caller.
pub fn pack(picture: &image::RgbaImage, texture_size: u32) -> Option<(Vec<u8>, Level)> {
    let (w, h) = picture.dimensions();
    if texture_size == 0 || w == 0 || h == 0 {
        return None;
    }
    let (cols, rows) = (w.div_ceil(texture_size), h.div_ceil(texture_size));
    let mut level = Level { file: String::new(), texture_size, size: (w, h), tiles: (cols, rows), rect: [0, 0, w as i32, h as i32], positions: Vec::new() };
    let mut out = Vec::new();
    for col in 0..cols {
        for row in 0..rows {
            let mut tile = image::RgbImage::new(texture_size, texture_size);
            for y in 0..texture_size.min(h - row * texture_size) {
                for x in 0..texture_size.min(w - col * texture_size) {
                    let p = picture.get_pixel(col * texture_size + x, row * texture_size + y).0;
                    tile.put_pixel(x, y, image::Rgb([p[0], p[1], p[2]]));
                }
            }
            level.positions.push(out.len() as u64);
            let mut png = std::io::Cursor::new(Vec::new());
            tile.write_to(&mut png, image::ImageFormat::Png).ok()?;
            out.extend(png.into_inner());
        }
    }
    Some((out, level))
}

impl PlanetMap {
    /// The index file of this map (its name, type, coordinates file and levels), as [`PlanetMap::parse_index`] and
    /// the original read it.
    pub fn index_text(&self) -> String {
        let mut out = format!("Name \"{}\"\r\nType {}\r\nCoordsFile {}\r\n", self.name, self.kind, self.coords_file);
        for l in &self.levels {
            out += &format!("\r\nFile {}\r\nTextureSize {}\r\n\r\nSize {} {}\r\nTiles {} {}\r\nMapRect {} {} {} {}\r\n", l.file, l.texture_size, l.size.0, l.size.1, l.tiles.0, l.tiles.1, l.rect[0], l.rect[1], l.rect[2], l.rect[3]);
            for p in &l.positions {
                out += &format!("FilePos {p}\r\n");
            }
        }
        out
    }

    /// The default (Rubi-Ka) map's index and coordinates under the game directory.
    pub fn load(game: &Path) -> Option<PlanetMap> {
        PlanetMap::open(&game.join("cd_image").join("textures").join("PlanetMap"), "normal/PlanetMapIndexNormal.txt")
    }

    /// The map of an index (its path from the maps' folder `root`) with its coordinates (`CoordsFile`, else a
    /// `MapCoordinates.xml` beside the index).
    pub fn open(root: &Path, index: &str) -> Option<PlanetMap> {
        let bytes = crate::files::read(root.join(index)).ok()?;
        let mut map = PlanetMap::parse_index(&String::from_utf8_lossy(&bytes));
        map.root = root.to_path_buf();
        let coords = if map.coords_file.is_empty() { Path::new(index).with_file_name("MapCoordinates.xml") } else { std::path::PathBuf::from(&map.coords_file) };
        let coords = crate::files::read(root.join(coords)).ok()?;
        map.places = parse_coordinates(&String::from_utf8_lossy(&coords));
        Some(map)
    }

    /// Tile `index` of `level` (its place in the `FilePos` list), decoded; the tiles go down each column in turn.
    pub fn tile(&self, level: usize, index: usize) -> Option<image::RgbaImage> {
        use std::io::{Read, Seek};
        let l = self.levels.get(level)?;
        let at = *l.positions.get(index)?;
        // (a tile runs to the next one's start, or to the file's end)
        let end = l.positions.iter().copied().filter(|&p| p > at).min();
        let mut f = crate::files::open(self.root.join(&l.file)).ok()?;
        f.seek(std::io::SeekFrom::Start(at)).ok()?;
        let mut bytes = Vec::new();
        match end {
            Some(end) => {
                bytes.resize((end - at) as usize, 0);
                f.read_exact(&mut bytes).ok()?;
            }
            None => {
                f.read_to_end(&mut bytes).ok()?;
            }
        }
        image::load_from_memory(&bytes).ok().map(|i| i.to_rgba8())
    }

    /// Where a level's tile `index` goes (its column and row).
    pub fn tile_place(&self, level: usize, index: usize) -> Option<(u32, u32)> {
        let l = self.levels.get(level)?;
        let rows = l.tiles.1.max(1);
        Some((index as u32 / rows, index as u32 % rows))
    }

    /// The world position (server x and z) in `playfield` at a pixel of `level`: [`PlanetMap::pixel`] undone.
    pub fn world(&self, level: usize, playfield: u32, px: f32, py: f32) -> Option<(f32, f32)> {
        let l = self.levels.get(level)?;
        let p = self.places.get(&playfield)?;
        let [left, top, right, bottom] = l.rect.map(|v| v as f32);
        let sx = (right - left) / EXTENT.0;
        let sy = (bottom - top) / EXTENT.1;
        let u = (px - left) / (sx * p.xscale);
        let v = ((bottom - top) - py - top) / (sy * p.zscale);
        Some((u - p.x + ORIGIN.0, v - p.z + ORIGIN.1))
    }

    pub fn parse_index(text: &str) -> PlanetMap {
        let mut map = PlanetMap::default();
        let mut level: Option<Level> = None;
        for line in text.lines() {
            let mut words = line.split_whitespace();
            let Some(key) = words.next() else { continue };
            let rest: Vec<&str> = words.collect();
            let num = |i: usize| rest.get(i).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
            match key {
                "Name" => map.name = line[4..].trim().trim_matches('"').to_string(),
                "Type" => map.kind = rest.first().map_or(String::new(), |s| s.to_string()),
                "CoordsFile" => map.coords_file = rest.join(" "),
                "File" => {
                    if let Some(l) = level.take() {
                        map.levels.push(l);
                    }
                    level = Some(Level { file: rest.first().map_or(String::new(), |s| s.to_string()), texture_size: 128, size: (0, 0), tiles: (0, 0), rect: [0; 4], positions: Vec::new() });
                }
                "TextureSize" => {
                    if let Some(l) = &mut level {
                        l.texture_size = num(0) as u32;
                    }
                }
                "Size" => {
                    if let Some(l) = &mut level {
                        l.size = (num(0) as u32, num(1) as u32);
                    }
                }
                "Tiles" => {
                    if let Some(l) = &mut level {
                        l.tiles = (num(0) as u32, num(1) as u32);
                    }
                }
                "MapRect" => {
                    if let Some(l) = &mut level {
                        l.rect = [num(0) as i32, num(1) as i32, num(2) as i32, num(3) as i32];
                    }
                }
                "FilePos" => {
                    if let Some(l) = &mut level {
                        l.positions.push(num(0) as u64);
                    }
                }
                _ => {}
            }
        }
        if let Some(l) = level {
            map.levels.push(l);
        }
        map
    }

    /// A level's whole picture, its tiles decoded and laid row by row.
    pub fn image(&self, game: &Path, level: usize) -> Option<image::RgbaImage> {
        let l = self.levels.get(level)?;
        let root = if self.root.as_os_str().is_empty() { game.join("cd_image").join("textures").join("PlanetMap") } else { self.root.clone() };
        let data = crate::files::read(root.join(l.file.replace('/', std::path::MAIN_SEPARATOR_STR))).ok()?;
        let mut out = image::RgbaImage::new(l.size.0.max(1), l.size.1.max(1));
        // (the tiles go down each column in turn)
        for (i, &at) in l.positions.iter().enumerate() {
            let (col, row) = (i as u32 / l.tiles.1.max(1), i as u32 % l.tiles.1.max(1));
            let Some(tail) = data.get(at as usize..) else { continue };
            let Ok(tile) = image::load_from_memory(tail) else { continue };
            let tile = tile.to_rgba8();
            image::imageops::replace(&mut out, &tile, (col * l.texture_size) as i64, (row * l.texture_size) as i64);
        }
        Some(out)
    }

    /// Where a world position (server x and z) in `playfield` lands on `level`, in pixels of its picture (FUN_1004bedd);
    /// none for a playfield that is not on the map.
    pub fn pixel(&self, level: usize, playfield: u32, x: f32, z: f32) -> Option<(f32, f32)> {
        let l = self.levels.get(level)?;
        let p = self.places.get(&playfield)?;
        let [left, top, right, bottom] = l.rect.map(|v| v as f32);
        let u = p.x + x - ORIGIN.0;
        let v = p.z + z - ORIGIN.1;
        let sx = (right - left) / EXTENT.0;
        let sy = (bottom - top) / EXTENT.1;
        let px = left + u * sx * p.xscale;
        let py = top + v * sy * p.zscale;
        Some((px, (bottom - top) - py))
    }
}

fn parse_coordinates(text: &str) -> std::collections::HashMap<u32, Place> {
    let mut out = std::collections::HashMap::new();
    for tag in text.split("<Playfield").skip(1) {
        let attr = |name: &str| -> Option<&str> {
            let key = format!("{name}=\"");
            let start = tag.find(&key)? + key.len();
            let end = tag[start..].find('"')? + start;
            Some(&tag[start..end])
        };
        let (Some(id), Some(x), Some(z)) = (attr("id"), attr("x"), attr("z")) else { continue };
        let (Ok(id), Ok(x), Ok(z)) = (id.parse::<u32>(), x.parse::<f32>(), z.parse::<f32>()) else { continue };
        let xscale = attr("xscale").and_then(|v| v.parse().ok()).unwrap_or(1.0);
        let zscale = attr("zscale").and_then(|v| v.parse().ok()).unwrap_or(1.0);
        out.insert(id, Place { x, xscale, z, zscale });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_index_and_coordinates_are_read() {
        let index = "Name \"Default planet map\"\nType Rubika\nCoordsFile normal/MapCoordinates.xml\n\nFile normal/PlanetMapGfxNormal.bin\nTextureSize 128\n\nSize 384 640\nTiles 3 5\nMapRect 22 0 378 458\nFilePos 8192\nFilePos 28654\n\nFile normal/PlanetMapGfxNormal.bin\nTextureSize 128\n\nSize 1024 1536\nTiles 8 12\nMapRect 55 0 945 1145\nFilePos 1\n";
        let mut map = PlanetMap::parse_index(index);
        assert_eq!(map.name, "Default planet map");
        assert_eq!(map.levels.len(), 2);
        assert_eq!(map.levels[0].size, (384, 640));
        assert_eq!(map.levels[0].positions, vec![8192, 28654]);
        assert_eq!(map.levels[1].rect, [55, 0, 945, 1145]);
        map.places = parse_coordinates(r#"<root><Playfield id="540" name="Old Athen" x="39521" xscale="1.00000" z="40670" zscale="1.00000"/></root>"#);
        // Old Athen's origin on the big level: 8499 east of the map's origin over 18751 across 890 pixels from 55, and
        // 15790 north over 24115 across 1145 pixels, turned over
        let (px, py) = map.pixel(1, 540, 0.0, 0.0).unwrap();
        assert!((px - (55.0 + 8499.0 / 18751.0 * 890.0)).abs() < 0.01, "{px}");
        assert!((py - (1145.0 - 15790.0 / 24115.0 * 1145.0)).abs() < 0.01, "{py}");
        assert!(map.pixel(1, 999, 0.0, 0.0).is_none());
        // (and back)
        let (wx, wz) = map.world(1, 540, px, py).unwrap();
        assert!(wx.abs() < 0.05 && wz.abs() < 0.05, "{wx} {wz}");
        let (px, py) = map.pixel(1, 540, 300.0, 200.0).unwrap();
        let (wx, wz) = map.world(1, 540, px, py).unwrap();
        assert!((wx - 300.0).abs() < 0.05 && (wz - 200.0).abs() < 0.05, "{wx} {wz}");
    }

    /// A picture made a level and read again: the tiles go down each column in turn, the last column's and row's
    /// are filled out, the index names every tile's place, and a rectangle whose top is not the picture's top (the
    /// Atlas of Rubi-Ka's two small levels) places a position as much lower.
    #[test]
    fn a_picture_is_packed_and_read_again() {
        let picture = image::RgbaImage::from_fn(200, 300, |x, y| image::Rgba([x as u8, y as u8, (x / 128 + 10 * (y / 128)) as u8, 255]));
        let (bin, mut level) = pack(&picture, 128).unwrap();
        assert_eq!((level.size, level.tiles, level.positions.len()), ((200, 300), (2, 3), 6));
        level.file = "made/made1.bin".into();
        level.rect = [10, 3, 190, 290];
        let root = std::env::temp_dir().join(format!("mao-planetmap-pack-{}", std::process::id()));
        std::fs::create_dir_all(root.join("made")).unwrap();
        std::fs::write(root.join("made").join("made1.bin"), &bin).unwrap();
        let map = PlanetMap { name: "A made map".into(), kind: "Rubika".into(), coords_file: "made/made.xml".into(), levels: vec![level.clone()], root: root.clone(), ..Default::default() };
        let text = map.index_text();
        std::fs::write(root.join("made").join("made.txt"), &text).unwrap();
        std::fs::write(root.join("made").join("made.xml"), r#"<root><Playfield id="540" x="31022" xscale="1.0" z="24880" zscale="1.0"/></root>"#).unwrap();

        let read = PlanetMap::parse_index(&text);
        assert_eq!((read.name.as_str(), read.kind.as_str(), read.coords_file.as_str()), ("A made map", "Rubika", "made/made.xml"));
        assert_eq!(read.levels.len(), 1);
        let l = &read.levels[0];
        assert_eq!((l.file.as_str(), l.texture_size, l.size, l.tiles, l.rect, &l.positions), ("made/made1.bin", 128, (200, 300), (2, 3), [10, 3, 190, 290], &level.positions));

        // (tile 4 is the second column's second: the picture from 128, 128; tile 5 its third, 44 rows of picture)
        let tile = map.tile(0, 4).unwrap();
        assert_eq!(tile.dimensions(), (128, 128));
        assert_eq!(tile.get_pixel(0, 0).0, [128, 128, 11, 255]);
        assert_eq!(tile.get_pixel(71, 5).0, [199, 133, 11, 255]);
        assert_eq!(tile.get_pixel(72, 5).0, [0, 0, 0, 255]);
        let tile = map.tile(0, 5).unwrap();
        assert_eq!(tile.get_pixel(3, 43).0, [131, 43, 21, 255]);
        assert_eq!(tile.get_pixel(3, 44).0, [0, 0, 0, 255]);
        assert_eq!(map.tile_place(0, 5), Some((1, 2)));
        assert!(map.tile(0, 6).is_none());

        // (found in its folder, and opened with its coordinates)
        let found = discover(std::slice::from_ref(&root));
        assert_eq!(found, vec![Found { root: root.clone(), index: "made/made.txt".into(), name: "A made map".into(), kind: "Rubika".into() }]);
        let opened = PlanetMap::open(&root, "made/made.txt").unwrap();
        // (the map's origin: the rectangle's left, and its bottom less the top once more)
        let (px, py) = opened.pixel(0, 540, 0.0, 0.0).unwrap();
        assert!((px - 10.0).abs() < 0.01 && (py - (287.0 - 3.0)).abs() < 0.01, "{px} {py}");
        let _ = std::fs::remove_dir_all(&root);
    }
}
