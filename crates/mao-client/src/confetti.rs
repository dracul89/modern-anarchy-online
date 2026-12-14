//! The client's own confetti parades (the "Modern" confetti setting, `Settings::modern_confetti`): on the days of
//! celebration, confetti and ticker tape fall over the cities' streets, as over a ticker-tape parade. The original has
//! nothing of the kind; under the "Original" setting nothing falls (but `/fxscript confetti` still shows it).
//!
//! - **When**: in the cities ([`CITIES`]) on New Year's Day and on the game's anniversary (27 June, the day it opened in
//!   2001), the first five minutes of every hour by the computer's clock, and the first quarter of an hour of New Year's
//!   Day; or whenever `/fxscript confetti` holds it ([`hold`]). Outdoors only, and not under water. It thickens over a
//!   few seconds and thins out the same way. Also for ten minutes in the cities of the side that took a tower base
//!   (`victory.rs`).
//! - **Confetti**: thousands of small pieces of paper in bright colours round the eye, each tumbling about its own
//!   axis as it flutters down, so it flashes light and dark as it turns; some are foil (gold and silver) and glint when
//!   they turn to the sun. Far off they are a glittering haze.
//! - **Ticker tape**: long strips of pale paper (and some coloured streamers) twirling down slowly in loose spirals.
//! - The wind (the weather's entry 7, as the storms read it) carries all of it.
//!
//! Positions are the renderer's (world, Z up).

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use mao_render::glam::{Quat, Vec3};
use mao_render::{Shell, ShellVertex};

use crate::storms::{Layer, Rand, View, light_of, smoothstep};

/// The sprite sheets this module makes, loaded once by the caller ([`sheets`]).
pub const PAPER_SHEET: u16 = 0xb114;
pub const GLINT_SHEET: u16 = 0xb115;

/// The playfields where the parades are: the cities' streets (Old Athen, West Athens, Newland City, Tir, Omni-1's
/// headquarters, Entertainment and Trade, Rome Park, Blue and Green, Borealis).
pub const CITIES: [u32; 11] = [540, 545, 566, 640, 700, 705, 710, 730, 735, 740, 800];

/// The days of celebration (month, day): New Year's Day and the game's anniversary.
const DAYS: [(u8, u8); 2] = [(1, 1), (6, 27)];
/// How many minutes of every hour a parade lasts, and of New Year's Day's first hour.
const PARADE_MINUTES: u8 = 5;
const NEW_YEAR_MINUTES: u8 = 15;

/// The confetti's boxes round the eye (half sides) and their most pieces: near, and far off.
const PIECE_LAYERS: [([f32; 3], usize); 2] = [([10.0, 10.0, 8.0], 4500), ([30.0, 30.0, 16.0], 10000)];
/// The ticker tape's box and its most strips, and how many pieces each strip is drawn in.
const STRIP_BOX: [f32; 3] = [16.0, 16.0, 10.0];
const STRIPS: usize = 380;
const STRIP_SEGMENTS: usize = 8;
/// Seconds to thicken to the full parade, and to thin out.
const RISE: f32 = 4.0;
const FALL: f32 = 6.0;

/// The paper's colours (as shown) and whether it is foil.
const PAPER: [([f32; 3], bool); 10] = [
    ([0.92, 0.14, 0.20], false),
    ([0.98, 0.55, 0.10], false),
    ([0.98, 0.86, 0.16], false),
    ([0.20, 0.76, 0.30], false),
    ([0.15, 0.46, 0.96], false),
    ([0.60, 0.26, 0.86], false),
    ([0.98, 0.45, 0.70], false),
    ([0.95, 0.95, 0.92], false),
    ([0.95, 0.76, 0.32], true),
    ([0.86, 0.88, 0.92], true),
];
/// The ticker tape's pale paper.
const TAPE: [[f32; 3]; 3] = [[0.96, 0.94, 0.86], [0.93, 0.90, 0.80], [0.98, 0.98, 0.96]];

static HELD: AtomicBool = AtomicBool::new(false);

/// `/fxscript confetti` (on) and `/fxscript confetti off`: the parade held, whatever the day and the place, or let go.
pub fn hold(on: bool) {
    HELD.store(on, Ordering::Relaxed);
}

/// Whether `/fxscript confetti` holds the parade.
pub fn held() -> bool {
    HELD.load(Ordering::Relaxed)
}

/// Whether a parade is on in `playfield` at that time of the year (by the computer's clock).
pub fn celebrating(playfield: u32, month: u8, day: u8, hour: u8, minute: u8) -> bool {
    if !CITIES.contains(&playfield) || !DAYS.contains(&(month, day)) {
        return false;
    }
    minute < PARADE_MINUTES || ((month, day) == (1, 1) && hour == 0 && minute < NEW_YEAR_MINUTES)
}

/// [`celebrating`] now, by the computer's clock (its time zone where it can be read, else UTC).
pub fn celebrating_now(playfield: u32) -> bool {
    let utc = time::OffsetDateTime::now_utc();
    let local = time::UtcOffset::local_offset_at(utc).map_or(utc, |o| utc.to_offset(o));
    celebrating(playfield, local.month() as u8, local.day(), local.hour(), local.minute())
}

/// A number 0..1 of a piece, from its seed: the n-th.
fn part(seed: f32, n: u32) -> f32 {
    (seed * [97.13, 413.71, 1731.29, 7919.37, 31.77][n as usize % 5]).fract()
}

/// The confetti and ticker tape round the eye, and how thick the parade is now.
pub struct Confetti {
    pieces: Vec<Layer>,
    strips: Layer,
    /// The boxes' middle the last frame (none before the first, or while nothing falls).
    centre: Option<Vec3>,
    /// 0 (none) to 1 (the full parade).
    strength: f32,
    time: f32,
    last: Option<Instant>,
    /// The calendar, read every few seconds: when, for which playfield, and its answer.
    checked: Option<(Instant, u32, bool)>,
}

impl Default for Confetti {
    fn default() -> Confetti {
        let mut rand = Rand(0x2545_f491);
        let pieces = PIECE_LAYERS.iter().map(|&(half, n)| Layer::new(half, n, &mut rand)).collect();
        let strips = Layer::new(STRIP_BOX, STRIPS, &mut rand);
        Confetti { pieces, strips, centre: None, strength: 0.0, time: 0.0, last: None, checked: None }
    }
}

impl Confetti {
    /// Whether the calendar has a parade in `playfield` now ([`celebrating_now`], read every five seconds).
    pub fn calendar(&mut self, playfield: u32) -> bool {
        let now = Instant::now();
        match self.checked {
            Some((at, pf, on)) if pf == playfield && now.duration_since(at) < Duration::from_secs(5) => on,
            _ => {
                let on = celebrating_now(playfield);
                self.checked = Some((now, playfield, on));
                on
            }
        }
    }

    /// Whether anything is falling (a parade on, or thinning out).
    pub fn active(&self) -> bool {
        self.strength > 0.0
    }

    /// One frame: the parade `on` (or thinning out), seen from `eye` along `forward`, blown by `wind` (world x and y,
    /// metres a second), the sun towards `sun`, in the day's `light` (0 night to 1 noon).
    pub fn frame(&mut self, on: bool, eye: Vec3, forward: Vec3, wind: [f32; 2], sun: Vec3, light: f32) -> Vec<Shell> {
        let now = Instant::now();
        let dt = self.last.replace(now).map_or(1.0 / 60.0, |t| now.duration_since(t).as_secs_f32());
        self.advance(on, eye, forward, wind, sun, light, dt)
    }

    /// [`Confetti::frame`] for a frame that took `dt` seconds.
    #[allow(clippy::too_many_arguments)]
    pub fn advance(&mut self, on: bool, eye: Vec3, forward: Vec3, wind: [f32; 2], sun: Vec3, light: f32, dt: f32) -> Vec<Shell> {
        let dt = dt.clamp(0.0, 0.2);
        self.strength = if on { (self.strength + dt / RISE).min(1.0) } else { (self.strength - dt / FALL).max(0.0) };
        if self.strength <= 0.0 {
            self.centre = None;
            return Vec::new();
        }
        self.time += dt;
        let t = self.time;
        let view = View::new(eye, forward);
        let wind = Vec3::new(wind[0], wind[1], 0.0);
        let sun = sun.normalize_or(Vec3::Z);
        let was = self.centre.unwrap_or(eye);
        self.centre = Some(eye);
        // (paper is lit by the day and a little by the city's lights at night; brighter turned to the sun)
        let day = 0.16 + 0.84 * light;
        let lit = |colour: [f32; 3], normal: Vec3| -> Vec3 { Vec3::from(light_of(colour)) * day * (0.5 + 0.5 * normal.dot(sun).abs()) };
        let (mut paper, mut glints) = (Vec::new(), Vec::new());

        // the confetti: each piece fluttering down, swaying, and tumbling about its own axis
        let flutter = |seed: f32, k: usize| {
            let f = 1.4 + 2.2 * seed;
            let phase = k as f32 * 1.7;
            Vec3::new((t * f + phase).sin() * 0.45, (t * f * 0.8 + phase * 1.3).cos() * 0.45, -(0.55 + 0.6 * seed) + (t * f * 2.0 + phase).sin() * 0.25)
        };
        for layer in self.pieces.iter_mut() {
            layer.step(was, eye, dt, |seed, k| wind * (0.7 + 0.3 * seed) + flutter(seed, k));
            let shown = (layer.motes.len() as f32 * self.strength) as usize;
            for k in 0..shown {
                let seed = layer.seeds[k];
                let at = eye + layer.motes[k];
                if !view.ahead(at) {
                    continue;
                }
                let d = at.distance(eye);
                let edge = 1.0 - smoothstep(0.75, 1.0, (layer.motes[k] / layer.half).abs().max_element());
                let axis = Vec3::new(part(seed, 0) * 2.0 - 1.0, part(seed, 1) * 2.0 - 1.0, part(seed, 2) * 2.0 - 1.0).normalize_or(Vec3::X);
                let spin = (5.0 + 9.0 * part(seed, 3)) * if part(seed, 4) < 0.5 { 1.0 } else { -1.0 };
                let turn = Quat::from_axis_angle(axis, t * spin + seed * 40.0);
                let size = 0.045 + 0.025 * part(seed, 1);
                let (width, kept) = view.widened(at, size);
                let scale = width / size;
                let across = turn * Vec3::X * (size * scale * 0.5);
                let up = turn * Vec3::Y * (size * 0.6 * scale * 0.5);
                let normal = turn * Vec3::Z;
                let (colour, foil) = PAPER[(part(seed, 2) * PAPER.len() as f32) as usize % PAPER.len()];
                let c = lit(colour, normal);
                let alpha = (kept * edge * smoothstep(0.3, 1.2, d)).min(1.0);
                if alpha < 0.01 {
                    continue;
                }
                quad(at, across, up, [c.x, c.y, c.z, alpha], &mut paper);
                // (foil glints as it turns its face to the sun)
                if foil && light > 0.05 {
                    let half = (sun + (eye - at).normalize_or(Vec3::Z)).normalize_or(Vec3::Z);
                    let glint = normal.dot(half).abs().powf(60.0) * light * alpha;
                    if glint > 0.03 {
                        let g = Vec3::from(light_of(colour)).lerp(Vec3::ONE, 0.5) * glint.min(1.0);
                        view.billboard(at, (width * 4.0).max(0.12), 1.0, seed * 6.0, [g.x, g.y, g.z, 1.0], &mut glints);
                    }
                }
            }
        }

        // the ticker tape: strips twirling down slowly in loose spirals, swaying as they go
        let drift = |seed: f32, k: usize| Vec3::new((t * 0.9 + k as f32).sin() * 0.25, (t * 0.7 + k as f32 * 0.6).cos() * 0.25, -(0.45 + 0.3 * seed));
        self.strips.step(was, eye, dt, |seed, k| wind * (0.6 + 0.3 * seed) + drift(seed, k));
        let shown = (STRIPS as f32 * self.strength) as usize;
        for k in 0..shown {
            let seed = self.strips.seeds[k];
            let top = eye + self.strips.motes[k];
            if !view.ahead(top) || top.distance(eye) < 0.8 {
                continue;
            }
            let edge = 1.0 - smoothstep(0.75, 1.0, (self.strips.motes[k] / self.strips.half).abs().max_element());
            let length = 0.5 + 0.6 * part(seed, 0);
            let twist = 6.0 + 8.0 * part(seed, 1);
            let spin = (2.0 + 3.0 * part(seed, 2)) * if part(seed, 3) < 0.5 { 1.0 } else { -1.0 };
            let radius = 0.05 + 0.04 * part(seed, 4);
            let colour = if part(seed, 3) < 0.7 { TAPE[(part(seed, 4) * 3.0) as usize % 3] } else { PAPER[(part(seed, 1) * 8.0) as usize % 8].0 };
            // (the strip hangs below its top, swinging a little)
            let down = Vec3::new(0.15 * (t * 1.1 + seed * 9.0).sin(), 0.15 * (t * 0.9 + seed * 7.0).cos(), -1.0).normalize();
            let e1 = down.cross(Vec3::X).normalize_or(Vec3::Y);
            let e2 = down.cross(e1);
            let (width, kept) = view.widened(top, 0.022);
            let alpha = (kept * edge).min(1.0);
            if alpha < 0.01 {
                continue;
            }
            let point = |i: usize| {
                let s = length * i as f32 / STRIP_SEGMENTS as f32;
                let a = twist * s + spin * t + seed * 20.0;
                let (sin, cos) = a.sin_cos();
                (top + down * s + (e1 * cos + e2 * sin) * radius, e1 * cos + e2 * sin)
            };
            let mut prev = point(0);
            for i in 1..=STRIP_SEGMENTS {
                let next = point(i);
                let normal = (next.0 - prev.0).cross(next.1).normalize_or(Vec3::Z);
                let c = lit(colour, normal);
                let colour = [c.x, c.y, c.z, alpha];
                let (a0, a1) = (prev.0 - prev.1 * width * 0.5, prev.0 + prev.1 * width * 0.5);
                let (b0, b1) = (next.0 - next.1 * width * 0.5, next.0 + next.1 * width * 0.5);
                let v = |p: Vec3, u: f32, w: f32| ShellVertex { position: p.to_array(), uv: [u, w], colour };
                paper.extend([v(a0, 0.0, 0.0), v(a1, 1.0, 0.0), v(b1, 1.0, 1.0), v(a0, 0.0, 0.0), v(b1, 1.0, 1.0), v(b0, 0.0, 1.0)]);
                prev = next;
            }
        }

        let mut shells = vec![Shell { sprite: PAPER_SHEET, additive: false, vertices: paper }, Shell { sprite: GLINT_SHEET, additive: true, vertices: glints }];
        shells.retain(|s| !s.vertices.is_empty());
        shells
    }
}

/// A flat piece at `at` with its two half sides.
fn quad(at: Vec3, across: Vec3, up: Vec3, colour: [f32; 4], out: &mut Vec<ShellVertex>) {
    let v = |p: Vec3, u: f32, w: f32| ShellVertex { position: p.to_array(), uv: [u, w], colour };
    let (a, b, c, d) = (v(at - across - up, 0.0, 1.0), v(at + across - up, 1.0, 1.0), v(at + across + up, 1.0, 0.0), v(at - across + up, 0.0, 0.0));
    out.extend([a, b, c, a, c, d]);
}

/// Paper: solid, its edges a touch soft.
pub fn paper_texture() -> mao_formats::texture::Texture {
    crate::storms::texture(16, 16, |u, v| {
        let edge = u.min(1.0 - u).min(v).min(1.0 - v);
        smoothstep(0.0, 0.12, edge)
    })
}

/// A glint: a bright point with four short rays.
pub fn glint_texture() -> mao_formats::texture::Texture {
    crate::storms::texture(32, 32, |u, v| {
        let (x, y) = (u * 2.0 - 1.0, v * 2.0 - 1.0);
        let core = (-(x * x + y * y) * 30.0).exp();
        let rays = (-(x.abs() * 40.0)).exp() * (1.0 - y.abs()) + (-(y.abs() * 40.0)).exp() * (1.0 - x.abs());
        (core + rays * 0.6).min(1.0)
    })
}

/// The sheets this module draws with, for the caller to load: (sprite number, texture).
pub fn sheets() -> [(u16, mao_formats::texture::Texture); 2] {
    [(PAPER_SHEET, paper_texture()), (GLINT_SHEET, glint_texture())]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The parades are in the cities on their days, for the first minutes of each hour (and the first quarter of an hour
    /// of the new year); nowhere else and on no other day.
    #[test]
    fn parades_come_on_their_days_in_the_cities() {
        let omni = 705;
        assert!(celebrating(omni, 1, 1, 0, 0));
        assert!(celebrating(omni, 1, 1, 0, 12));
        assert!(!celebrating(omni, 1, 1, 1, 12));
        assert!(celebrating(omni, 1, 1, 13, 4));
        assert!(!celebrating(omni, 1, 1, 13, 5));
        assert!(celebrating(566, 6, 27, 20, 2));
        assert!(!celebrating(566, 6, 27, 0, 12));
        assert!(!celebrating(omni, 7, 4, 12, 0));
        assert!(!celebrating(omni, 12, 31, 23, 59));
        // (not out in the wilds)
        assert!(!celebrating(551, 1, 1, 0, 0));
    }

    /// The parade thickens over a few seconds and thins out after: pieces of paper and strips of tape are drawn while
    /// it is on, foil glints in the sun, and nothing is drawn once it has gone.
    #[test]
    fn the_parade_thickens_falls_and_thins_out() {
        let mut c = Confetti::default();
        let eye = Vec3::new(100.0, 100.0, 12.0);
        let sun = Vec3::new(0.3, 0.2, 0.9);
        assert!(c.advance(false, eye, Vec3::X, [1.0, 0.0], sun, 1.0, 0.1).is_empty());
        let first = c.advance(true, eye, Vec3::X, [1.0, 0.0], sun, 1.0, 0.2);
        let thin: usize = first.iter().map(|s| s.vertices.len()).sum();
        let mut shells = Vec::new();
        for _ in 0..60 {
            shells = c.advance(true, eye, Vec3::X, [1.0, 0.0], sun, 1.0, 0.1);
        }
        assert!((c.strength - 1.0).abs() < 1e-6);
        let full: usize = shells.iter().map(|s| s.vertices.len()).sum();
        assert!(full > thin * 5, "{thin} {full}");
        let paper = shells.iter().find(|s| s.sprite == PAPER_SHEET).expect("paper");
        assert!(paper.vertices.len() > 6 * 2000);
        assert!(shells.iter().any(|s| s.sprite == GLINT_SHEET && s.additive && !s.vertices.is_empty()));
        // (every corner near the eye's boxes, and the colours bright but not past white)
        for v in &paper.vertices {
            let p = Vec3::from(v.position);
            assert!((p - eye).abs().max_element() < 32.0, "{p:?}");
            assert!(v.colour.iter().all(|x| (0.0..=1.0).contains(x)), "{:?}", v.colour);
        }
        for _ in 0..70 {
            shells = c.advance(false, eye, Vec3::X, [1.0, 0.0], sun, 1.0, 0.1);
        }
        assert!(shells.is_empty() && !c.active());
    }

    /// The pieces fall: after a second, most of the near box's pieces are lower than they were (the box wraps them
    /// round at its floor, so not all).
    #[test]
    fn the_pieces_fall_and_drift_with_the_wind() {
        let mut c = Confetti::default();
        let eye = Vec3::ZERO;
        c.advance(true, eye, Vec3::X, [0.0, 0.0], Vec3::Z, 1.0, 0.1);
        let before = c.pieces[0].motes.clone();
        c.advance(true, eye, Vec3::X, [2.0, 0.0], Vec3::Z, 1.0, 0.1);
        let lower = before.iter().zip(&c.pieces[0].motes).filter(|(a, b)| b.z < a.z).count();
        let downwind = before.iter().zip(&c.pieces[0].motes).filter(|(a, b)| b.x > a.x).count();
        assert!(lower * 10 > before.len() * 7, "{lower} of {}", before.len());
        assert!(downwind * 10 > before.len() * 7, "{downwind} of {}", before.len());
    }
}
