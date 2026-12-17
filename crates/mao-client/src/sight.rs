//! Which characters the window may show before it is told of them again. The network thread poses, skins and sends every
//! character about some thirty times a second; one that stands outside the view is not skinned, copied or sent (its
//! animations, sounds and attach points go on). A crowd's update takes less than half the time for it: measured
//! 2026-12-16 with `net <game> crowdtime`, 100 players over 40 metres, a third of them in view.
//!
//! The view runs ahead of the updates, so it is taken wider than it is: by a fixed angle, by the angle the camera would
//! turn in the meantime at the pace it turns, and by a few metres all round. What turns faster still is caught by asking
//! for an update at once ([`View::covers`]).

use mao_render::Camera;
use mao_render::glam::Vec3;

/// The angle the view is widened by on every side, standing still.
const SPARE: f32 = 0.35;
/// For how long ahead a turning camera's turn is added.
const AHEAD: f32 = 0.12;
/// How near the eye a character is drawn wherever it stands.
const NEAR: f32 = 6.0;
/// How far the eye may move before the characters are asked for again.
const MOVED: f32 = 1.5;

/// The window's view, as the network thread is told it (world, Z up).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    eye: Vec3,
    ahead: Vec3,
    /// From the middle of the view to its corner.
    half: f32,
    /// How much wider than that it is taken.
    spare: f32,
    /// How fast the camera turns, in radians a second: at once as it begins, let go over some tenths of a second.
    turning: f32,
}

impl View {
    /// The view of a frame `dt` seconds after the one `before`, in a window `aspect` times as wide as high.
    pub fn of(camera: &Camera, aspect: f32, before: Option<View>, dt: f32) -> View {
        let eye = camera.eye();
        let ahead = (camera.target - eye).normalize_or(Vec3::Y);
        // (the window's half height and width at unit distance: `Camera::view_proj`)
        let aspect = aspect.max(0.1);
        let high = camera.half_height.unwrap_or(1.0 / aspect);
        let half = (high * high + (high * aspect) * (high * aspect)).sqrt().atan();
        let turning = before.map_or(0.0, |b| {
            let left = b.turning * (-6.0 * dt).exp();
            (b.ahead.angle_between(ahead) / dt.max(0.002)).max(if left < 0.05 { 0.0 } else { left })
        });
        View { eye, ahead, half, spare: SPARE + turning * AHEAD, turning }
    }

    /// Whether something within `radius` of `at` is in the view, taken wider as the text above says.
    pub fn sees(&self, at: [f32; 3], radius: f32) -> bool {
        let to = Vec3::from(at) - self.eye;
        let distance = to.length();
        if distance <= NEAR + radius {
            return true;
        }
        self.ahead.angle_between(to) <= self.half + self.spare + (radius / distance).asin()
    }

    /// Whether what this view was taken for still holds what `now` shows.
    pub fn covers(&self, now: &View) -> bool {
        self.eye.distance(now.eye) < MOVED && self.ahead.angle_between(now.ahead) + now.half <= self.half + self.spare
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn looking(yaw: f32) -> Camera {
        Camera::looking(Vec3::ZERO, Vec3::new(yaw.cos(), yaw.sin(), 0.0))
    }

    /// Everything that lands on the screen is seen, whatever the window's shape and wherever the camera looks; what stands
    /// behind is not, but for what is near.
    #[test]
    fn all_that_is_on_the_screen_is_seen() {
        for aspect in [0.6, 4.0 / 3.0, 16.0 / 9.0, 3.56] {
            for pitch in [-0.9f32, 0.0, 0.7] {
                let camera = Camera::looking(Vec3::new(5.0, -3.0, 2.0), Vec3::new(5.0 + pitch.cos(), -3.0, 2.0 + pitch.sin()));
                let view = View::of(&camera, aspect, None, 0.0);
                let (mut shown, mut left_out) = (0, 0);
                for k in 0..4000 {
                    let (a, b, r) = (k as f32 * 2.399_963, (k as f32 / 2000.0 - 1.0).asin(), 8.0 + (k % 37) as f32);
                    let at = camera.eye() + Vec3::new(a.cos() * b.cos(), a.sin() * b.cos(), b.sin()) * r;
                    let on_screen = camera.project(at, aspect, 100.0).is_some_and(|s| s.iter().all(|c| (0.0..=1.0).contains(c)));
                    assert!(!on_screen || view.sees(at.into(), 0.0), "{at} on the screen at {aspect}, pitch {pitch}");
                    shown += on_screen as u32;
                    left_out += !view.sees(at.into(), 0.0) as u32;
                }
                assert!(shown > 100 && left_out > 1000, "{shown} shown, {left_out} left out at {aspect}");
            }
        }
        let view = View::of(&looking(0.0), 16.0 / 9.0, None, 0.0);
        assert!(view.sees([-5.0, 0.0, 0.0], 0.0) && !view.sees([-8.0, 0.0, 0.0], 0.0));
        // (a large one reaches in from outside)
        assert!(!view.sees([-1.0, 20.0, 0.0], 1.0) && view.sees([-1.0, 20.0, 0.0], 12.0));
    }

    /// A camera that turns is given the more room the faster it turns, so that nobody comes into the picture before the
    /// next update has them: turning at a steady pace, a view holds all that is shown for the two frames and the update
    /// after it.
    #[test]
    fn a_turning_view_is_taken_wider() {
        let frame = 1.0 / 60.0;
        for pace in [0.5f32, 3.0, 9.0] {
            let mut view = View::of(&looking(0.0), 16.0 / 9.0, None, frame);
            for k in 1..=3 {
                view = View::of(&looking(pace * frame * k as f32), 16.0 / 9.0, Some(view), frame);
            }
            let later = View::of(&looking(pace * (3.0 * frame + 0.07)), 16.0 / 9.0, None, frame);
            assert!(view.covers(&later), "turning at {pace}");
        }
        let still = View::of(&looking(0.0), 16.0 / 9.0, None, frame);
        assert!(still.covers(&View::of(&looking(0.3), 16.0 / 9.0, None, frame)) && !still.covers(&View::of(&looking(0.5), 16.0 / 9.0, None, frame)));
        // (the room goes again when the camera stands)
        let mut view = View::of(&looking(0.2), 16.0 / 9.0, Some(still), frame);
        assert!(view.spare > 1.0);
        for _ in 0..90 {
            view = View::of(&looking(0.2), 16.0 / 9.0, Some(view), frame);
        }
        assert_eq!(view, View::of(&looking(0.2), 16.0 / 9.0, None, frame));
        // (the eye gone elsewhere)
        let camera = Camera::looking(Vec3::new(2.0, 0.0, 0.0), Vec3::new(3.0, 0.0, 0.0));
        assert!(!still.covers(&View::of(&camera, 16.0 / 9.0, None, frame)));
    }
}
