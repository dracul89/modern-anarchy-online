//! The client's own noise texture for the modern water and vapour (made here, not taken from the game's files): a tileable
//! fractal noise, its height in the alpha channel and the surface it makes as a normal in the colour channels (x and y
//! from 0..1 to −1..1, z up). The water's waves are two of its layers drifting across each other; the smoke's and the
//! steam's puffs are worn away by its height.

/// The texture's side in texels.
pub const SIDE: u32 = 256;

/// A lattice point's gradient angle, from a hash of its place (wrapped to the period, so the noise tiles).
fn gradient(x: i32, y: i32, period: i32, seed: u32) -> (f32, f32) {
    let (x, y) = (x.rem_euclid(period) as u32, y.rem_euclid(period) as u32);
    let mut h = x.wrapping_mul(0x8da6_b343) ^ y.wrapping_mul(0xd816_3841) ^ seed.wrapping_mul(0xcb1a_b31f);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1_e995);
    h ^= h >> 15;
    let a = (h & 0xffff) as f32 / 65536.0 * std::f32::consts::TAU;
    (a.cos(), a.sin())
}

/// Periodic gradient noise at (x, y), the lattice `period` cells a side; about −0.7..0.7.
fn perlin(x: f32, y: f32, period: i32, seed: u32) -> f32 {
    let (x0, y0) = (x.floor() as i32, y.floor() as i32);
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let fade = |t: f32| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let dot = |ix: i32, iy: i32| {
        let (gx, gy) = gradient(ix, iy, period, seed);
        gx * (x - ix as f32) + gy * (y - iy as f32)
    };
    let (u, v) = (fade(fx), fade(fy));
    let a = dot(x0, y0) + (dot(x0 + 1, y0) - dot(x0, y0)) * u;
    let b = dot(x0, y0 + 1) + (dot(x0 + 1, y0 + 1) - dot(x0, y0 + 1)) * u;
    a + (b - a) * v
}

/// The fractal height at texel (x, y): five octaves from 4 cells a side, each twice as fine and half as strong; 0..1.
pub fn height(x: f32, y: f32) -> f32 {
    let mut sum = 0.0;
    let mut weight = 0.5;
    let mut period = 4;
    for octave in 0..5u32 {
        let scale = period as f32 / SIDE as f32;
        sum += perlin(x * scale, y * scale, period, 17 + octave) * weight;
        weight *= 0.5;
        period *= 2;
    }
    (sum * 1.1 + 0.5).clamp(0.0, 1.0)
}

/// The texture's levels, the largest first: RGBA8, the normal in rgb and the height in alpha (each level a box filter of the
/// one above, the normal made again from the filtered heights' slopes at that level's spacing).
pub fn levels() -> Vec<(u32, Vec<u8>)> {
    let side = SIDE as usize;
    let mut heights: Vec<f32> = (0..side * side).map(|i| height((i % side) as f32, (i / side) as f32)).collect();
    let mut out = Vec::new();
    let mut size = side;
    // (how steep the normal map's slopes are: a unit of height over this many texels of the largest level)
    let relief = 6.0;
    loop {
        let at = |x: isize, y: isize| heights[(y.rem_euclid(size as isize) as usize) * size + x.rem_euclid(size as isize) as usize];
        let spacing = side as f32 / size as f32;
        let mut data = Vec::with_capacity(size * size * 4);
        for y in 0..size as isize {
            for x in 0..size as isize {
                let dx = (at(x + 1, y) - at(x - 1, y)) * relief / (2.0 * spacing);
                let dy = (at(x, y + 1) - at(x, y - 1)) * relief / (2.0 * spacing);
                let n = [-dx, -dy, 1.0];
                let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                let byte = |c: f32| ((c * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
                data.extend_from_slice(&[byte(n[0] / l), byte(n[1] / l), byte(n[2] / l), (at(x, y) * 255.0).round() as u8]);
            }
        }
        out.push((size as u32, data));
        if size == 1 {
            break;
        }
        let half = size / 2;
        heights = (0..half * half)
            .map(|i| {
                let (x, y) = (i % half * 2, i / half * 2);
                (heights[y * size + x] + heights[y * size + x + 1] + heights[(y + 1) * size + x] + heights[(y + 1) * size + x + 1]) * 0.25
            })
            .collect();
        size = half;
    }
    out
}

/// The storm noise's cells (`storm_noise` in `globals.wgsl`): a side of `CELLS_SIDE` cells, each a random value 0..255
/// (R8), the same hash as the shaders' `water_hash` of the cell's place. Read with the linear filter at a smoothed place in
/// the cell, a texel gives the smooth value noise the shaders worked out from four hashes, in one read; the noise repeats
/// every `CELLS_SIDE` cells, which its octaves' turns and sizes hide.
pub const CELLS_SIDE: u32 = 256;

pub fn cells() -> Vec<u8> {
    let hash = |x: u32, y: u32| {
        let mut v = [x.wrapping_mul(1664525).wrapping_add(1013904223), y.wrapping_mul(1664525).wrapping_add(1013904223)];
        v[0] = v[0].wrapping_add(v[1].wrapping_mul(1664525));
        v[1] = v[1].wrapping_add(v[0].wrapping_mul(1664525));
        v = [v[0] ^ (v[0] >> 16), v[1] ^ (v[1] >> 16)];
        v[0] = v[0].wrapping_add(v[1].wrapping_mul(1664525));
        v[1] = v[1].wrapping_add(v[0].wrapping_mul(1664525));
        v[0] ^= v[0] >> 16;
        (v[0] >> 8) as f32 / 16777216.0
    };
    (0..CELLS_SIDE * CELLS_SIDE).map(|i| (hash(i % CELLS_SIDE, i / CELLS_SIDE) * 255.0).round() as u8).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The storm noise's cells spread over the whole range, evenly (each quarter of it about a quarter of them).
    #[test]
    fn the_storm_cells_spread_evenly() {
        let cells = cells();
        assert_eq!(cells.len(), (CELLS_SIDE * CELLS_SIDE) as usize);
        for q in 0..4u32 {
            let n = cells.iter().filter(|&&c| c as u32 / 64 == q).count() as f32 / cells.len() as f32;
            assert!((n - 0.25).abs() < 0.01, "quarter {q}: {n}");
        }
    }

    #[test]
    fn the_noise_tiles_and_spans_its_range() {
        // (the edges meet: a texel past the side is the first again)
        for k in 0..16 {
            let y = k as f32 * 13.7;
            assert!((height(0.0, y) - height(SIDE as f32, y)).abs() < 1e-4);
            assert!((height(y, 0.0) - height(y, SIDE as f32)).abs() < 1e-4);
        }
        let all: Vec<f32> = (0..64 * 64).map(|i| height((i % 64) as f32 * 4.0, (i / 64) as f32 * 4.0)).collect();
        let (lo, hi) = all.iter().fold((1.0f32, 0.0f32), |(lo, hi), &h| (lo.min(h), hi.max(h)));
        assert!(lo < 0.25 && hi > 0.75, "{lo}..{hi}");
        let levels = levels();
        assert_eq!(levels.len(), 9);
        assert_eq!(levels[0].1.len(), (SIDE * SIDE * 4) as usize);
        assert_eq!(levels.last().unwrap().0, 1);
    }
}
