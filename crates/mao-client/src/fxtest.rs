//! The client's own words in `/fxscript`, for trying visual effects in the game without waiting for them: a script of
//! the game's `cd_image/twk` folder is run as before (`crate::fxs::command`), and these names, which no script of the
//! game has, are taken here instead.
//!
//! - `/fxscript strike [metres] [count]`: lightning striking that far ahead of the camera (150 by default), one after
//!   another a moment apart, with its thunder (`crate::lightning`).
//! - `/fxscript storm [off]`: the weather held at a thunderstorm (heavy rain, thick clouds, wind, lightning on), or let go.
//! - `/fxscript weather <entry>:<value>,… | off`: the weather table's entries held by hand (`crate::precipitation`), as
//!   `MAO_WEATHER` sets them for a picture, or let go.
//! - `/fxscript confetti [off]`: a confetti parade held round the camera, wherever and whenever (`crate::confetti`), or
//!   let go (the parades' own days and places keep theirs).
//! - `/fxscript victory clan|neutral|omni | off`: the ten minutes of confetti in a side's cities begun now, as after a
//!   tower victory of that side (`crate::victory`), or all of them ended.
//! - `/fxscript test`: these words listed in the chat.
//!
//! Also the queue of strikes to come that the client's own lightning makes ([`queue`]): its second strikes, and these.

use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The weather of `/fxscript storm`: rain (entry 0) and clouds (2) heavy, wind (7), warm enough for rain (8), and the
/// lightning on (9).
pub const STORM: &str = "0:0.9,2:0.9,7:0.6,8:5,9:1";

/// A test word of `/fxscript`.
#[derive(Clone, Debug, PartialEq)]
pub enum Test {
    Strike { metres: f32, count: u32 },
    Weather(Option<[f32; 14]>),
    Confetti(bool),
    /// A side's victory confetti begun (none: every side's ended).
    Victory(Option<crate::victory::Side>),
    List,
}

/// Where a strike to come falls: that far ahead of the camera and to its right (metres), or at a place (Y up, 30 over the
/// ground as the original's are lit).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    Ahead { ahead: f32, right: f32 },
    At([f32; 3]),
}

static QUEUE: Mutex<Vec<(Instant, Place, u32)>> = Mutex::new(Vec::new());

/// A strike to come after `delay` seconds.
pub fn queue(delay: f32, place: Place, seed: u32) {
    QUEUE.lock().unwrap_or_else(|e| e.into_inner()).push((Instant::now() + Duration::from_secs_f32(delay.max(0.0)), place, seed));
}

/// The strikes due now, taken off the queue.
pub fn due() -> Vec<(Place, u32)> {
    let now = Instant::now();
    let mut q = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    let (now_due, later): (Vec<_>, Vec<_>) = q.drain(..).partition(|e| e.0 <= now);
    *q = later;
    now_due.into_iter().map(|(_, place, seed)| (place, seed)).collect()
}

/// The weather table from `<entry>:<value>,…`, if any entry is there.
pub fn weather_table(text: &str) -> Option<[f32; 14]> {
    let mut v = [0.0f32; 14];
    let mut any = false;
    for (k, x) in text.split(',').filter_map(|p| p.split_once(':')).filter_map(|(k, x)| Some((k.trim().parse::<usize>().ok()?, x.trim().parse::<f32>().ok()?))) {
        if k < v.len() {
            v[k] = x;
            any = true;
        }
    }
    any.then_some(v)
}

/// The test word of a `/fxscript` line, if it is one (none: a script of the game's to run).
pub fn parse(line: &str) -> Option<Test> {
    let mut words = line.split_whitespace();
    if words.next()? != "/fxscript" {
        return None;
    }
    let name = words.next()?.to_lowercase();
    let rest: Vec<&str> = words.collect();
    let off = rest.first().is_some_and(|w| w.eq_ignore_ascii_case("off"));
    match name.as_str() {
        "strike" => Some(Test::Strike {
            metres: rest.first().and_then(|w| w.parse().ok()).unwrap_or(150.0f32).clamp(5.0, 5000.0),
            count: rest.get(1).and_then(|w| w.parse().ok()).unwrap_or(1u32).clamp(1, 20),
        }),
        "storm" => Some(Test::Weather(if off { None } else { weather_table(STORM) })),
        "weather" if off => Some(Test::Weather(None)),
        "weather" => weather_table(&rest.join("")).map(|v| Test::Weather(Some(v))),
        "confetti" | "parade" => Some(Test::Confetti(!off)),
        "victory" if off => Some(Test::Victory(None)),
        "victory" => rest.first().and_then(|w| crate::victory::Side::named(w)).map(|side| Test::Victory(Some(side))),
        "test" => Some(Test::List),
        _ => None,
    }
}

/// What the chat says of a test word.
pub fn describe(test: &Test) -> String {
    match test {
        Test::Strike { metres, count: 1 } => format!("Lightning strikes {metres:.0} m ahead."),
        Test::Strike { metres, count } => format!("Lightning strikes {metres:.0} m ahead, {count} times."),
        Test::Weather(Some(v)) => format!("The weather is held at {}. (/fxscript weather off lets it go.)", v.iter().enumerate().filter(|e| *e.1 != 0.0).map(|(k, x)| format!("{k}:{x}")).collect::<Vec<_>>().join(",")),
        Test::Weather(None) => "The weather is the game's again.".to_string(),
        Test::Confetti(true) => "Confetti falls. (/fxscript confetti off stops it.)".to_string(),
        Test::Confetti(false) => "The confetti stops.".to_string(),
        Test::Victory(Some(side)) => format!("Confetti falls in the {} cities for ten minutes, as after a tower victory. (/fxscript victory off stops it.)", side.name()),
        Test::Victory(None) => "The victory confetti stops.".to_string(),
        Test::List => "The client's test words of /fxscript: strike [metres] [count] (lightning ahead of the camera), storm [off] (a thunderstorm held), weather <entry>:<value>,... | off (the weather table held), confetti [off] (a confetti parade), victory clan|neutral|omni | off (ten minutes of confetti in that side's cities), test (this). Anything else is a script of the game's cd_image/twk folder.".to_string(),
    }
}

/// A strike's thunder, as the original plays it (`SM_Sandy_Env_NearLightning` through `PlayEnvSound`): fainter and later
/// the farther it is (`d` metres; the original's `1 − d / S × 0.5`, its cell `S` here taken as 1500, and `d / 100`
/// seconds).
pub fn thunder(d: f32) {
    let id = mao_formats::sound::sound_id("SM_Sandy_Env_NearLightning");
    let volume = (1.0 - d / 1500.0 * 0.5).clamp(0.4, 1.0);
    crate::audio::with(|m| m.play_env_sound(id, [0.0; 3], 0.0, volume, 0, d / 100.0, 100));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_words_are_read_and_scripts_are_left_alone() {
        assert_eq!(parse("/fxscript strike"), Some(Test::Strike { metres: 150.0, count: 1 }));
        assert_eq!(parse("/fxscript strike 400 3"), Some(Test::Strike { metres: 400.0, count: 3 }));
        assert_eq!(parse("/fxscript Strike 1"), Some(Test::Strike { metres: 5.0, count: 1 }));
        let storm = parse("/fxscript storm").unwrap();
        assert!(matches!(storm, Test::Weather(Some(v)) if v[9] == 1.0 && v[2] >= 0.4 && v[0] > 0.0));
        assert_eq!(parse("/fxscript storm off"), Some(Test::Weather(None)));
        assert!(matches!(parse("/fxscript weather 0:0.9, 8:-2"), Some(Test::Weather(Some(v))) if v[0] == 0.9 && v[8] == -2.0));
        assert_eq!(parse("/fxscript weather off"), Some(Test::Weather(None)));
        assert_eq!(parse("/fxscript weather"), None);
        assert_eq!(parse("/fxscript test"), Some(Test::List));
        assert_eq!(parse("/fxscript confetti"), Some(Test::Confetti(true)));
        assert_eq!(parse("/fxscript confetti OFF"), Some(Test::Confetti(false)));
        assert_eq!(parse("/fxscript victory Omni"), Some(Test::Victory(Some(crate::victory::Side::Omni))));
        assert_eq!(parse("/fxscript victory off"), Some(Test::Victory(None)));
        // (a side has to be named: anything else is taken for a script's name)
        assert_eq!(parse("/fxscript victory"), None);
        assert_eq!(describe(&Test::Victory(Some(crate::victory::Side::Clan))), "Confetti falls in the Clan cities for ten minutes, as after a tower victory. (/fxscript victory off stops it.)");
        // (a script's name goes to the scripts' engine as before)
        assert_eq!(parse("/fxscript EP03_Orbital_Attack"), None);
        assert_eq!(parse("/fxscript Alien_Event_Flyby_01 Float LifeTime 30.0 #"), None);
    }

    #[test]
    fn queued_strikes_come_when_due() {
        queue(0.0, Place::Ahead { ahead: 100.0, right: 0.0 }, 7);
        queue(30.0, Place::At([1.0, 2.0, 3.0]), 8);
        let now = due();
        assert!(now.contains(&(Place::Ahead { ahead: 100.0, right: 0.0 }, 7)));
        assert!(!now.iter().any(|e| e.1 == 8));
        QUEUE.lock().unwrap().clear();
    }
}
