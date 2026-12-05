//! The particles of the client's own underwater look (`mao_render::Renderer::modern_underwater`): silt held in the water round
//! the eye, and the breath bubbles that rise from the character's head while it is under a water surface. The original has
//! neither: its water is a fog in the water's colour.

use mao_render::glam::Vec3;
use mao_render::Particle;

/// The bubbles' sheet: a ring with a bright rim and a highlight, made here ([`bubble_texture`]).
pub const BUBBLE_SHEET: u16 = 0xb102;

/// How many motes of silt fill the box round the eye, and the box's side (metres): they show within half of it.
const SILT: u32 = 520;
const SILT_BOX: f32 = 20.0;

/// The head above the character's feet, where its breath leaves (metres).
const HEAD: f32 = 1.65;

/// A breath: how many seconds between them, the bubbles in one, and how long one lives at most.
const BREATH_EVERY: f32 = 3.6;
const BREATH_BUBBLES: u32 = 6;
const BUBBLE_LIFE: f32 = 9.0;

/// A small hash of a number and a channel to 0..1 (the motes' and bubbles' own numbers).
fn hash(n: u32, k: u32) -> f32 {
    let mut x = n.wrapping_mul(0x9e37_79b1) ^ k.wrapping_mul(0x85eb_ca77);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2c1b_3c6d);
    x ^= x >> 12;
    x = x.wrapping_mul(0x297a_2d39);
    x ^= x >> 15;
    (x >> 8) as f32 / (1u32 << 24) as f32
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The bubble's sheet, 64 pixels square: clear inside, a thin bright rim, a highlight up on one side (white; the alpha is the
/// shape: the particle adds its colour times it).
pub fn bubble_texture() -> mao_formats::texture::Texture {
    const SIZE: u32 = 64;
    let mut rgba = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let u = (x as f32 + 0.5) / SIZE as f32 * 2.0 - 1.0;
            let v = (y as f32 + 0.5) / SIZE as f32 * 2.0 - 1.0;
            let r = (u * u + v * v).sqrt();
            let rim = smoothstep(0.62, 0.88, r) * (1.0 - smoothstep(0.88, 0.98, r));
            let inside = (1.0 - smoothstep(0.0, 0.9, r)) * 0.12;
            let spot = (1.0 - smoothstep(0.0, 0.2, ((u + 0.35).powi(2) + (v + 0.4).powi(2)).sqrt())) * 0.9;
            let a = (rim * 0.85 + inside + spot).clamp(0.0, 1.0);
            rgba.extend_from_slice(&[255, 255, 255, (a * 255.0).round() as u8]);
        }
    }
    mao_formats::texture::Texture { width: SIZE, height: SIZE, format: mao_formats::texture::Format::Png, rgba, mips: 1, packed: None }
}

struct Bubble {
    at: Vec3,
    /// Its radius when it left (metres); it grows as it rises.
    radius: f32,
    age: f32,
    /// Its own number (the wobble's phase and speed).
    seed: u32,
}

/// The underwater particles' state: the clock the silt drifts by, and the bubbles on their way up.
#[derive(Default)]
pub struct Underwater {
    time: f32,
    since_breath: f32,
    breaths: u32,
    bubbles: Vec<Bubble>,
}

impl Underwater {
    /// A frame of `dt` seconds: the bubbles rise, wobble, grow and burst at the surface over them (or when old); a head
    /// under a water surface breathes out a few more every few seconds.
    pub fn step(&mut self, dt: f32, head: Option<(Vec3, f32)>) {
        let dt = dt.clamp(0.0, 0.25);
        self.time += dt;
        for b in &mut self.bubbles {
            b.age += dt;
            let speed = 0.22 + b.radius * 5.0 + b.age * 0.03;
            let phase = hash(b.seed, 3) * 6.283;
            let rate = 5.0 + hash(b.seed, 4) * 4.0;
            b.at += Vec3::new((b.age * rate + phase).cos(), (b.age * rate * 1.3 + phase).sin(), 0.0) * (0.12 * dt) + Vec3::Z * (speed * dt);
        }
        let surface_over = |p: Vec3| crate::viewer::water_medium(p).map(|m| m.surface);
        self.bubbles.retain(|b| b.age < BUBBLE_LIFE && surface_over(b.at).is_some_and(|s| b.at.z < s - 0.05));
        match head {
            Some((at, _surface)) => {
                self.since_breath += dt;
                if self.since_breath >= BREATH_EVERY {
                    self.since_breath = hash(self.breaths, 9) * 0.8;
                    self.breaths = self.breaths.wrapping_add(1);
                    for k in 0..BREATH_BUBBLES {
                        let seed = self.breaths.wrapping_mul(31).wrapping_add(k);
                        let offset = Vec3::new(hash(seed, 0) - 0.5, hash(seed, 1) - 0.5, hash(seed, 2) * 0.6) * 0.12;
                        // (one or two large, the rest small; they leave one after another)
                        let radius = if k < 2 { 0.035 + hash(seed, 5) * 0.02 } else { 0.012 + hash(seed, 5) * 0.015 };
                        self.bubbles.push(Bubble { at: at + offset, radius, age: -(k as f32) * 0.06, seed });
                    }
                }
            }
            None => self.since_breath = BREATH_EVERY * 0.7,
        }
    }

    /// The silt round `eye` under a surface at `surface`: motes held in the water (they keep their place as the eye moves,
    /// drifting slowly and sinking), shown only near the eye and faded by the water between; lit by the light that reaches
    /// their depth, a little of the water's own colour. `daylight` 0..1.
    pub fn silt(&self, eye: Vec3, surface: f32, daylight: f32, out: &mut Vec<Particle>) {
        let t = self.time;
        let half = SILT_BOX * 0.5;
        let wrap = |v: f32| (v + half).rem_euclid(SILT_BOX) - half;
        let light = 0.25 + 0.75 * daylight.clamp(0.0, 1.0);
        for i in 0..SILT {
            let (h0, h1, h2) = (hash(i, 0), hash(i, 1), hash(i, 2));
            let drift = Vec3::new(
                (t * 0.11 * (0.5 + h1) + h0 * 6.283).sin() * 0.7 + t * 0.06,
                (t * 0.09 * (0.5 + h2) + h1 * 6.283).cos() * 0.7 + t * 0.03,
                (t * 0.13 * (0.5 + h0) + h2 * 6.283).sin() * 0.35 - t * 0.02 * (0.5 + h0),
            );
            let anchor = Vec3::new(h0, h1, h2) * SILT_BOX + drift;
            let rel = Vec3::new(wrap(anchor.x - eye.x), wrap(anchor.y - eye.y), wrap(anchor.z - eye.z));
            let at = eye + rel;
            if at.z > surface - 0.1 {
                continue;
            }
            let d = rel.length();
            let fade = (1.0 - smoothstep(half * 0.45, half * 0.95, d)) * smoothstep(0.4, 1.5, d);
            if fade <= 0.0 {
                continue;
            }
            let depth = (surface - at.z).max(0.0);
            let lit = light * (-depth * 0.012).exp();
            let size = 0.025 + hash(i, 3) * 0.04;
            let strength = 0.6 * fade * lit;
            out.push(Particle::dot(at.to_array(), size, [0.70, 0.86, 0.82, strength]));
        }
    }

    /// The bubbles as sprites: their rims catch the light, dimmer with their depth and the water between them and the eye.
    pub fn particles(&self, eye: Vec3, daylight: f32, out: &mut Vec<Particle>) {
        let light = 0.35 + 0.65 * daylight.clamp(0.0, 1.0);
        for b in self.bubbles.iter().filter(|b| b.age >= 0.0) {
            let grown = b.radius * (1.0 + b.age * 0.04);
            let far = (-(b.at - eye).length() * 0.04).exp();
            let fade_in = smoothstep(0.0, 0.15, b.age);
            let colour = [0.80, 0.95, 1.0, 0.75 * light * far * fade_in];
            out.push(Particle { position: b.at.to_array(), size: grown * 2.0, colour, sprite: BUBBLE_SHEET, rect: [0.0, 0.0, 1.0, 1.0], ..Particle::dot([0.0; 3], 0.0, [0.0; 4]) });
        }
    }

    /// Whether there is anything to draw (bubbles still rising).
    pub fn has_bubbles(&self) -> bool {
        !self.bubbles.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_spreads_over_unit() {
        let values: Vec<f32> = (0..1000).map(|i| hash(i, 0)).collect();
        assert!(values.iter().all(|v| (0.0..1.0).contains(v)));
        let mean = values.iter().sum::<f32>() / values.len() as f32;
        assert!((mean - 0.5).abs() < 0.05, "mean {mean}");
    }

    #[test]
    fn bubble_texture_is_a_ring() {
        let t = bubble_texture();
        assert_eq!(t.rgba.len(), 64 * 64 * 4);
        let alpha = |x: u32, y: u32| t.rgba[((y * 64 + x) * 4 + 3) as usize];
        // (clear in the middle, bright on the rim, nothing outside the circle)
        assert!(alpha(32, 32) < 40);
        assert!(alpha(32, 3) > 120);
        assert_eq!(alpha(0, 0), 0);
    }
}
