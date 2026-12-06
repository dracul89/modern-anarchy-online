//! The client's own wind in the plants (the "Modern" wind setting, `Settings::modern_wind`): trees, bushes and grass lean
//! along the wind and swing in its gusts, their leaves flutter (`mao_render::Scene::plant_wind`, `mesh.wgsl`'s
//! `plant_sway`). The original has nothing of it: its plants stand still whatever the weather. (It keeps a
//! `UseWindEngine` preference, which DisplaySystem registers a callback for and never reads; its wind goes to the effects,
//! `crate::wind`, and to the effect scripts.)
//!
//! The wind is the original's own (`crate::wind::Wind`): the weather's base wind (entry 7 of the weather table, 0 to 33
//! metres a second, the strongest precipitation × 33 under rain) and a third of its gusts as the smoke feels them, so a
//! calm day stirs the leaves and the weather's wind bends the trees. Under a storm the wind is at least the storm's own
//! (`storms::Weather`'s: rain 2 m/s, a sand storm 12). It is smoothed over most of a second: the plants answer a gust,
//! not every frame's kick of it.

use crate::wind::Wind;

/// How much of the gusts the plants feel.
const GUSTS: f32 = 0.35;
/// How fast the plants' wind follows the wind (seconds).
const FOLLOW: f32 = 0.8;

#[derive(Clone, Debug, Default)]
pub struct Sway {
    wind: Option<[f32; 2]>,
    seconds: f32,
}

impl Sway {
    /// The plants' wind after `dt` more seconds of `wind` under the weather `v` (`None` for a storm's least: indoors, or
    /// without the modern storms).
    pub fn advance(&mut self, wind: &Wind, v: Option<&[f32; 14]>, dt: f32) -> mao_render::PlantWind {
        let dt = dt.clamp(0.0, 0.5);
        let target = plant_wind(wind, v);
        let now = match self.wind {
            None => target,
            Some(was) => {
                let k = 1.0 - (-dt / FOLLOW).exp();
                [was[0] + (target[0] - was[0]) * k, was[1] + (target[1] - was[1]) * k]
            }
        };
        self.wind = Some(now);
        self.seconds += dt;
        // (the clock starts again before the swings lose their precision: an hour, at the gusts' slowest wave a whole number
        // of its turns would not matter, a jump once an hour does not either)
        if self.seconds > 3600.0 {
            self.seconds -= 3600.0;
        }
        mao_render::PlantWind { wind: now, seconds: self.seconds }
    }
}

/// The wind the plants feel now (world x and y, metres a second), unsmoothed: the base wind and a share of the gusts as the
/// smoke feels them, at the least a storm's.
pub fn plant_wind(wind: &Wind, v: Option<&[f32; 14]>) -> [f32; 2] {
    let (_, base) = wind.raw();
    // (the original's frame is Y up: its x and z are the ground's)
    let base = [base[0], base[2]];
    let smooth = wind.smooth();
    let w = [base[0] + GUSTS * (smooth[0] - base[0]), base[1] + GUSTS * (smooth[1] - base[1])];
    let Some(v) = v else { return w };
    let weather = crate::storms::Weather::of(v);
    let least = 2.0 * weather.rain + 12.0 * weather.dust;
    let speed = (w[0] * w[0] + w[1] * w[1]).sqrt();
    if speed >= least {
        return w;
    }
    let way = if speed > 0.01 { [w[0] / speed, w[1] / speed] } else { [0.94, 0.34] };
    [way[0] * least, way[1] * least]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn speed(w: [f32; 2]) -> f32 {
        (w[0] * w[0] + w[1] * w[1]).sqrt()
    }

    #[test]
    fn the_plants_feel_the_weather_s_wind_and_a_storm_s() {
        // a calm day: the gusts alone, a breeze
        let mut calm = Wind::default();
        let mut sway = Sway::default();
        let mut most = 0.0f32;
        for _ in 0..3000 {
            calm.advance(0.0, 1.0 / 30.0);
            most = most.max(speed(sway.advance(&calm, None, 1.0 / 30.0).wind));
        }
        assert!(most > 0.05 && most < 6.0, "{most}");
        // the weather's wind of 20: the plants lean along +x (the base wind's first way) at about that
        let mut strong = Wind::default();
        let mut sway = Sway::default();
        let mut sum = [0.0f32; 2];
        for _ in 0..6000 {
            strong.advance(20.0, 1.0 / 30.0);
            let w = sway.advance(&strong, None, 1.0 / 30.0).wind;
            sum = [sum[0] + w[0], sum[1] + w[1]];
        }
        let mean = sum.map(|c| c / 6000.0);
        assert!((mean[0] - 20.0).abs() < 2.5 && mean[1].abs() < 2.5, "{mean:?}");
        // a sand storm with no wind of its own: 12 m/s at the least
        let mut v = [0.0f32; 14];
        v[3] = 1.0;
        let w = plant_wind(&Wind::default(), Some(&v));
        assert!(speed(w) >= 11.9, "{w:?}");
        // the clock runs on
        let mut sway = Sway::default();
        let a = sway.advance(&Wind::default(), None, 0.1).seconds;
        let b = sway.advance(&Wind::default(), None, 0.1).seconds;
        assert!(b > a);
    }
}
