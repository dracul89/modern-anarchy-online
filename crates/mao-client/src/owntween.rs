//! The player's own character between two of the network thread's updates.
//!
//! The network thread poses the characters and tells the window some twenty-five times a second (`Play::pass`: an
//! update is due 33 ms after the last, and a pass waits up to 12 ms for the server); the window draws many more frames
//! than that. The original poses its meshes with every frame it draws. Until 2026-12-20 the window showed each pose as
//! it came, so the limbs of one's own character moved twenty-five times a second however many frames were drawn, and
//! so did its height in a jump: only its way over the ground was carried on between the updates (`App::glide`).
//!
//! So a new pose is not shown at once. Over the time the updates are apart the body is moved from what the window shows
//! to the new pose, point by point ([`Tween`]), and the limbs move with every frame, one update late. The body's place
//! is not late: over the ground it is carried on as before, and its height is carried on the same way ([`carried`],
//! [`Height`]).

use mao_formats::model::{Model, Vertex};
use std::time::Instant;

/// The shortest and the longest time a body is moved to a new pose over, in seconds.
const SPAN: (f32, f32) = (0.015, 0.1);
/// The time taken when the updates do not say how far apart they are.
const USUAL_SPAN: f32 = 0.04;
/// A height more than this from the one shown is not met little by little: the character was set down elsewhere.
const LEAP: f32 = 1.5;
/// The seconds the vertical speed of a character on the ground is evened out over.
const RISE_EVEN: f32 = 0.15;

/// The body as the window shows it, on its way to the newest update's pose.
#[derive(Default)]
pub struct Tween {
    /// What the window shows: the last body [`Tween::frame`] made, or the newest one itself.
    shown: Option<Model>,
    /// When the last frame was drawn.
    drawn: Option<Instant>,
    /// The body moved from (what was shown as the newest came), since when, and over how many seconds. The move begins
    /// with the frame that showed that body, not as the update comes: begun then, the frame that takes the update in
    /// would show the old body once more, and the limbs would stand still for a frame with every update.
    moving: Option<(Model, Instant, f32)>,
    /// The newest update's body and the time it is of.
    newest: Option<(Model, Option<Instant>)>,
}

impl Tween {
    /// An update's body, posed at `of` (the network thread's clock). `fresh`: nothing shown before leads to it (a
    /// playfield entered, the character set down elsewhere). A body that is not laid out as the one shown (something
    /// put on or taken off, a vehicle mounted) is shown at once, as it was before.
    pub fn arrive(&mut self, body: Model, of: Option<Instant>, now: Instant, fresh: bool) {
        let span = match (of, self.newest.as_ref().and_then(|n| n.1)) {
            (Some(new), Some(last)) => new.saturating_duration_since(last).as_secs_f32(),
            _ => USUAL_SPAN,
        };
        let from = self.shown.clone().filter(|shown| !fresh && alike(shown, &body));
        match from {
            Some(from) => self.moving = Some((from, self.drawn.unwrap_or(now), span.clamp(SPAN.0, SPAN.1))),
            None => {
                self.moving = None;
                self.shown = Some(body.clone());
            }
        }
        self.newest = Some((body, of));
    }

    /// The body to show in a frame drawn at `now`; none when it is the one the last frame showed (the newest pose is
    /// reached, or it was shown at once).
    pub fn frame(&mut self, now: Instant) -> Option<&Model> {
        self.drawn = Some(now);
        let (from, began, span) = self.moving.as_ref()?;
        let (to, _) = self.newest.as_ref()?;
        let part = (now.saturating_duration_since(*began).as_secs_f32() / span).min(1.0);
        if part >= 1.0 {
            self.shown = Some(to.clone());
            self.moving = None;
        } else {
            self.shown = Some(blend(from, to, part));
        }
        self.shown.as_ref()
    }

    /// The body the window shows now (what the last [`Tween::frame`] made, or the newest shown at once): what a shell
    /// over the player's own character is made of (`blobshadow::Posed::shown`).
    pub fn shown(&self) -> Option<&Model> {
        self.shown.as_ref()
    }

    /// How much of the way to the newest pose is still to go at `now`: 1 as it came, 0 once it is reached.
    pub fn left(&self, now: Instant) -> f32 {
        self.moving.as_ref().map_or(0.0, |(_, began, span)| 1.0 - (now.saturating_duration_since(*began).as_secs_f32() / span).min(1.0))
    }
}

/// Whether two bodies are laid out alike: the same parts with as many points and triangles, placed as often.
fn alike(a: &Model, b: &Model) -> bool {
    a.parts.len() == b.parts.len()
        && a.instances.len() == b.instances.len()
        && a.instances.iter().zip(&b.instances).all(|(x, y)| x.0 == y.0)
        && a.parts.iter().zip(&b.parts).all(|(x, y)| x.vertices.len() == y.vertices.len() && x.indices.len() == y.indices.len())
}

/// `to` with its points and its parts' own frames `part` of the way from `from`'s: the pose between the two. Where the
/// body stands and how it is turned (the placements), its pictures and its colours are `to`'s.
fn blend(from: &Model, to: &Model, part: f32) -> Model {
    let mix = |a: [f32; 3], b: [f32; 3]| [a[0] + (b[0] - a[0]) * part, a[1] + (b[1] - a[1]) * part, a[2] + (b[2] - a[2]) * part];
    let mut out = to.clone();
    for (p, f) in out.parts.iter_mut().zip(&from.parts) {
        let mixed: Vec<Vertex> = p.vertices.iter().zip(f.vertices.iter()).map(|(t, f)| Vertex { position: mix(f.position, t.position), normal: mix(f.normal, t.normal), ..*t }).collect();
        p.vertices = mixed.into();
        for (w, f) in p.world.iter_mut().zip(&f.world) {
            *w = f + (*w - f) * part;
        }
    }
    out
}

/// The character's height `ahead` seconds after an update had it at `base`, rising at `speed` a second: carried on as
/// its place over the ground is. `floor` is the ground under a character in the air: a fall is not carried through it.
pub fn carried(base: f32, speed: f32, ahead: f32, floor: Option<f32>) -> f32 {
    let height = base + speed * ahead;
    match floor {
        Some(floor) if speed < 0.0 => height.max(floor.min(base)),
        _ => height,
    }
}

/// How fast the character rises, for the window to carry its height on: `measured` is its rise a second since the last
/// update, `seconds` ago. In the air, flying or swimming (`free`) that is its speed. On the ground the height goes in
/// steps (a stair, a kerb), and a step's speed carried on would lift the character as much again before the next update
/// took it back: there the speed is evened out over [`RISE_EVEN`], which a slope comes through and a step all but does
/// not.
pub fn rise_pace(previous: f32, measured: f32, seconds: f32, free: bool) -> f32 {
    if free { measured } else { previous + (measured - previous) * (seconds / RISE_EVEN).min(1.0) }
}

/// The height the window shows the character at. An update's height for a moment is not quite what the window had
/// carried the last one on to (the character left the ground, landed, took a step up): the difference is let go of
/// over the time the body takes to the update's pose, so the height never jumps.
#[derive(Default)]
pub struct Height {
    shown: Option<f32>,
    off: f32,
}

impl Height {
    /// A new update, which gives `target` for this moment.
    pub fn arrive(&mut self, target: f32, fresh: bool) {
        self.off = match self.shown {
            Some(shown) if !fresh && (shown - target).abs() <= LEAP => shown - target,
            _ => 0.0,
        };
    }

    /// The height to show where the newest update gives `target`, `left` of the way to its pose still to go.
    pub fn at(&mut self, target: f32, left: f32) -> f32 {
        let height = target + self.off * left;
        self.shown = Some(height);
        height
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mao_formats::model::{IDENTITY, Material, Part};
    use std::time::Duration;

    /// A body of one triangle whose first point is `x` along, its part's frame moved `x` up, placed at `place` along.
    fn body(x: f32, place: f32) -> Model {
        let point = |p: [f32; 3]| Vertex { position: p, normal: [0.0, 0.0, 1.0], uv: [0.0, 0.0], colour: Vertex::UNBAKED };
        let mut world = IDENTITY;
        world[14] = x;
        let mut at = IDENTITY;
        at[12] = place;
        Model { parts: vec![Part { name: String::new(), world, vertices: vec![point([x, 0.0, 0.0]), point([0.0, 1.0, 0.0]), point([0.0, 0.0, 1.0])].into(), indices: vec![0, 1, 2].into(), material: Material::default() }], instances: vec![(0, at)], ..Default::default() }
    }

    fn first_x(m: &Model) -> f32 {
        m.parts[0].vertices[0].position[0]
    }

    #[test]
    fn a_new_pose_is_met_frame_by_frame() {
        let start = Instant::now();
        let ms = |n: u64| start + Duration::from_millis(n);
        let mut tween = Tween::default();
        // (the first body is shown as it comes)
        tween.arrive(body(0.0, 10.0), Some(ms(0)), ms(2), false);
        assert!(tween.frame(ms(3)).is_none());
        assert!(tween.frame(ms(40)).is_none());
        // (the next, posed 40 ms later, is met over 40 ms from the last frame, which showed the first)
        tween.arrive(body(4.0, 11.0), Some(ms(40)), ms(42), false);
        assert!((tween.left(ms(40)) - 1.0).abs() < 1e-6);
        // (the frame that takes it in is already on its way: 4 ms of 40)
        let shown = tween.frame(ms(44)).expect("a body for the frame");
        assert!((first_x(shown) - 0.4).abs() < 1e-3, "{}", first_x(shown));
        // (where it stands is the newest's at once: the place is not late)
        assert_eq!(shown.instances[0].1[12], 11.0);
        let shown = tween.frame(ms(50)).unwrap();
        assert!((first_x(shown) - 1.0).abs() < 1e-3, "{}", first_x(shown));
        // (the part's own frame goes with its points, the other points stay)
        assert!((shown.parts[0].world[14] - 1.0).abs() < 1e-3);
        assert_eq!(shown.parts[0].vertices[1].position, [0.0, 1.0, 0.0]);
        let shown = tween.frame(ms(60)).unwrap();
        assert!((first_x(shown) - 2.0).abs() < 1e-3);
        assert!((tween.left(ms(60)) - 0.5).abs() < 1e-3);
        // (reached: the newest itself, and after that nothing new to show)
        assert_eq!(first_x(tween.frame(ms(80)).unwrap()), 4.0);
        assert!(tween.frame(ms(90)).is_none());
        assert_eq!(tween.left(ms(90)), 0.0);
    }

    /// The fault as it was reported (2026-12-20): one's own running, jumping and shooting went at some fifteen frames a
    /// second while the picture went at many more. Updates 42 ms apart and a frame every 7 ms, for a second, the limb
    /// swinging on: the body shown moves with all but a few of the frames, and by little each time.
    #[test]
    fn the_body_moves_with_every_frame_between_the_updates() {
        let start = Instant::now();
        let ms = |n: u64| start + Duration::from_millis(n);
        let mut tween = Tween::default();
        let (mut shown, mut moved, mut frames, mut widest) = (0.0f32, 0, 0, 0.0f32);
        for t in (0..1000u64).step_by(7) {
            // (an update is due every 42 ms and is seen by the frame after it; the limb goes 10 a second)
            if t % 42 < 7 {
                let of = t - t % 42;
                tween.arrive(body(of as f32 * 0.01, 0.0), Some(ms(of)), ms(t), false);
            }
            if let Some(body) = tween.frame(ms(t)) {
                let x = first_x(body);
                if t > 100 {
                    frames += 1;
                    moved += (x != shown) as u32;
                    widest = widest.max((x - shown).abs());
                }
                shown = x;
            } else if t > 100 {
                frames += 1;
            }
        }
        // (the updates alone would move it 24 times in that second, 0.42 at a time)
        assert!(frames > 120 && moved as f32 > frames as f32 * 0.9, "{moved} of {frames} frames");
        assert!(widest < 0.15, "{widest}");
    }

    #[test]
    fn a_pose_that_comes_early_is_met_from_what_is_shown() {
        let start = Instant::now();
        let ms = |n: u64| start + Duration::from_millis(n);
        let mut tween = Tween::default();
        tween.arrive(body(0.0, 0.0), Some(ms(0)), ms(0), false);
        tween.arrive(body(4.0, 0.0), Some(ms(40)), ms(40), false);
        assert!((first_x(tween.frame(ms(60)).unwrap()) - 2.0).abs() < 1e-3);
        // (the next comes with the body half-way: it goes on from there, with no jump)
        tween.arrive(body(8.0, 0.0), Some(ms(80)), ms(61), false);
        assert!((first_x(tween.frame(ms(61)).unwrap()) - 2.15).abs() < 1e-3);
        assert!((first_x(tween.frame(ms(80)).unwrap()) - 5.0).abs() < 1e-3);
        assert_eq!(first_x(tween.frame(ms(100)).unwrap()), 8.0);
    }

    #[test]
    fn another_body_is_shown_at_once() {
        let start = Instant::now();
        let ms = |n: u64| start + Duration::from_millis(n);
        let mut tween = Tween::default();
        tween.arrive(body(0.0, 0.0), Some(ms(0)), ms(0), false);
        // (something put on: a part more)
        let mut dressed = body(4.0, 0.0);
        dressed.parts.push(dressed.parts[0].clone());
        tween.arrive(dressed, Some(ms(40)), ms(40), false);
        assert!(tween.frame(ms(45)).is_none());
        assert_eq!(tween.left(ms(45)), 0.0);
        // (a playfield entered: the same body, but nothing leads to it)
        let mut tween = Tween::default();
        tween.arrive(body(0.0, 0.0), Some(ms(0)), ms(0), false);
        tween.arrive(body(4.0, 500.0), Some(ms(40)), ms(40), true);
        assert!(tween.frame(ms(45)).is_none());
        assert!(tween.frame(ms(80)).is_none());
        // (and the one after it is met from it)
        tween.arrive(body(8.0, 500.0), Some(ms(80)), ms(81), false);
        assert!((first_x(tween.frame(ms(100)).unwrap()) - 6.0).abs() < 1e-3);
    }

    #[test]
    fn the_time_to_a_pose_is_the_time_the_updates_are_apart() {
        let start = Instant::now();
        let ms = |n: u64| start + Duration::from_millis(n);
        let mut tween = Tween::default();
        tween.arrive(body(0.0, 0.0), Some(ms(0)), ms(0), false);
        // (50 ms apart: half-way after 25)
        tween.arrive(body(4.0, 0.0), Some(ms(50)), ms(50), false);
        assert!((first_x(tween.frame(ms(75)).unwrap()) - 2.0).abs() < 1e-3);
        assert_eq!(first_x(tween.frame(ms(100)).unwrap()), 4.0);
        assert!(tween.frame(ms(1050)).is_none());
        // (a second apart, after a stall: no more than a tenth of a second is taken)
        tween.arrive(body(8.0, 0.0), Some(ms(1050)), ms(1051), false);
        assert!((first_x(tween.frame(ms(1100)).unwrap()) - 6.0).abs() < 1e-3);
        assert_eq!(first_x(tween.frame(ms(1150)).unwrap()), 8.0);
        assert!(tween.frame(ms(2000)).is_none());
        // (updates that give no time: the usual 40 ms)
        tween.arrive(body(0.0, 0.0), None, ms(2001), false);
        assert!((first_x(tween.frame(ms(2020)).unwrap()) - 4.0).abs() < 1e-3);
        // (the window not drawn for a while, an update come meanwhile: its pose at the next frame)
        tween.arrive(body(2.0, 0.0), Some(ms(5000)), ms(5000), false);
        assert_eq!(first_x(tween.frame(ms(5010)).unwrap()), 2.0);
    }

    #[test]
    fn the_height_is_carried_on_but_not_through_the_ground() {
        // (rising 5 a second, 20 ms on)
        assert!((carried(10.0, 5.0, 0.02, None) - 10.1).abs() < 1e-5);
        assert!((carried(10.0, 5.0, 0.02, Some(9.0)) - 10.1).abs() < 1e-5);
        // (falling 10 a second from 0.1 over the ground: held at the ground)
        assert!((carried(10.0, -10.0, 0.005, Some(9.9)) - 9.95).abs() < 1e-5);
        assert_eq!(carried(10.0, -10.0, 0.04, Some(9.9)), 9.9);
        // (walking down a slope there is no such floor)
        assert!((carried(10.0, -2.0, 0.04, None) - 9.92).abs() < 1e-5);
        // (a floor above the character does not lift it)
        assert!((carried(10.0, -10.0, 0.02, Some(11.0)) - 10.0).abs() < 1e-5);
        assert_eq!(carried(10.0, 0.0, 0.1, Some(9.0)), 10.0);
    }

    #[test]
    fn the_rise_is_the_slopes_and_not_a_steps() {
        // (in the air the speed is what was measured)
        assert_eq!(rise_pace(0.0, 6.0, 0.04, true), 6.0);
        // (up a slope at 3 a second: nearly all of it within half a second)
        let mut pace = 0.0;
        for _ in 0..12 {
            pace = rise_pace(pace, 3.0, 0.04, false);
        }
        assert!(pace > 2.9 && pace <= 3.0, "{pace}");
        // (a step of 0.2 in one update, 5 a second for 40 ms: carried on it lifts the character 5 cm, not 20)
        let step = rise_pace(0.0, 5.0, 0.04, false);
        assert!(step * 0.04 < 0.06, "{step}");
        // (and it is gone again as the ground stays level)
        let mut after = step;
        for _ in 0..12 {
            after = rise_pace(after, 0.0, 0.04, false);
        }
        assert!(after.abs() < 0.05, "{after}");
        // (a long stall counts in full)
        assert_eq!(rise_pace(1.0, 4.0, 0.5, false), 4.0);
    }

    #[test]
    fn a_height_that_differs_from_the_one_shown_is_met_little_by_little() {
        let mut height = Height::default();
        // (the first is shown as it is)
        height.arrive(10.0, false);
        assert_eq!(height.at(10.0, 1.0), 10.0);
        assert_eq!(height.at(10.2, 0.0), 10.2);
        // (the update says 10.5 for the moment the window shows 10.2: it starts from 10.2 and the difference goes)
        height.arrive(10.5, false);
        assert!((height.at(10.5, 1.0) - 10.2).abs() < 1e-5);
        assert!((height.at(10.6, 0.5) - 10.45).abs() < 1e-5);
        assert!((height.at(10.7, 0.0) - 10.7).abs() < 1e-5);
        // (set down elsewhere: at once, whether the update says so or the height does)
        height.arrive(40.0, false);
        assert_eq!(height.at(40.0, 1.0), 40.0);
        height.arrive(40.5, true);
        assert_eq!(height.at(40.5, 1.0), 40.5);
    }
}
