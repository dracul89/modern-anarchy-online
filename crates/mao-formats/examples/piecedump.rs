//! `piecedump <game> <piece>...`: a dungeon piece's tiles (type 0xf695d): each tile's vertices (x, y, z in the cell's -1..1
//! about its centre, then u, v), and the extent of its x and z.
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let db = mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&args[0])).expect("the database");
    for p in &args[1..] {
        let instance: u32 = p.parse().unwrap();
        let Some(piece) = db.get(mao_formats::resource::Id { kind: mao_formats::dungeon::PIECE, instance }).ok().flatten().and_then(|d| mao_formats::dungeon::parse_piece(&d)) else {
            println!("piece {p}: none");
            continue;
        };
        println!("piece {p}: {} tiles", piece.tiles.len());
        for (k, t) in piece.tiles.iter().enumerate() {
            let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
            for v in &t.vertices {
                for c in 0..3 {
                    lo[c] = lo[c].min(v[c]);
                    hi[c] = hi[c].max(v[c]);
                }
            }
            println!("  tile {k}: {} vertices, {} indices, x {:.4}..{:.4} y {:.4}..{:.4} z {:.4}..{:.4}", t.vertices.len(), t.indices.len(), lo[0], hi[0], lo[1], hi[1], lo[2], hi[2]);
            for v in &t.vertices {
                println!("    ({:.4}, {:.4}, {:.4}) n ({:.2}, {:.2}, {:.2}) uv ({:.3}, {:.3})", v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7]);
            }
        }
    }
}
