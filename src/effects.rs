//! Desktop Effects are profile preferences. Only a resolved snapshot goes to
//! the Aster compositor. The shell also uses that snapshot for its own tools.
//! Changing Reduce Motion must not overwrite the user's preferred styles.
#[path = "../compositor/src/motion.rs"]
mod motion;
pub(crate) use motion::*;

use crate::{accessibility, config, shell};
use std::cell::Cell;

const KEY: &str = "desktop-effects";

thread_local! {
    static SAVED: Cell<Effects> = Cell::new(Effects::default());
    static SYNCED: Cell<bool> = const { Cell::new(true) };
}

pub(crate) fn install() {
    let saved: Effects = config::load(KEY);
    SAVED.set(if saved.valid() {
        saved
    } else {
        Effects::default()
    });
    sync();
}

pub(crate) fn preferences() -> Effects {
    SAVED.get()
}

pub(crate) fn current() -> Effects {
    preferences().effective(accessibility::reduce_motion())
}

/// Never wait for a compositor round trip on the UI thread. A supervised
/// session can still use shell effects if the endpoint is unavailable.
pub(crate) fn sync() {
    SYNCED.set(shell::send_effects(current()));
}

pub(crate) fn synced() -> bool {
    SYNCED.get()
}

pub(crate) fn save(value: Effects) -> bool {
    if !value.valid() || config::save(KEY, &value).is_err() {
        return false;
    }
    SAVED.set(value);
    sync();
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn accessibility_does_not_erase_choices_or_change_transparency() {
        let value = Effects {
            maximize: Maximize::Spring,
            minimize: Minimize::Slide,
            opacity: 83,
            ..Default::default()
        };
        let paused = value.effective(true);
        assert!(!paused.wobble);
        assert_eq!(paused.minimize, Minimize::Off);
        assert_eq!(paused.maximize, Maximize::Off);
        assert_eq!(paused.opacity, 83);
        let off = Effects {
            enabled: false,
            ..value
        }
        .effective(false);
        assert!(!off.wobble);
        assert_eq!(off.opacity, 100);
        assert_eq!(off.minimize, Minimize::Off);
        assert_eq!(off.maximize, Maximize::Off);
        assert_eq!(value.effective(false).maximize, Maximize::Spring);
        assert_eq!(value.effective(false).minimize, Minimize::Slide);
    }

    #[test]
    fn wire_and_file_format_reject_bad_ranges_and_unknown_operations() {
        let prefs: Effects = serde_json::from_str(r#"{"minimize":"fade","wobble":false}"#).unwrap();
        assert_eq!(prefs.minimize, Minimize::Fade);
        assert_eq!(prefs.opacity, 92);
        assert!(prefs.valid());
        assert!(!Effects {
            duration_ms: 0,
            ..prefs
        }
        .valid());
        assert!(!Effects {
            duration_ms: 501,
            ..prefs
        }
        .valid());
        assert!(!Effects {
            opacity: 34,
            ..prefs
        }
        .valid());
        assert!(!Effects {
            opacity: 101,
            ..prefs
        }
        .valid());
        assert!(!Effects {
            strength: 0,
            ..prefs
        }
        .valid());
        assert!(!Effects {
            damping: 101,
            ..prefs
        }
        .valid());
        assert!(serde_json::from_str::<Effects>(r#"{"maximize":"inject"}"#).is_err());
        assert!(serde_json::from_str::<Effects>(r#"{"run":"something"}"#).is_err());
    }

    #[test]
    fn spring_settles_after_reversals_and_stalls_at_every_strength() {
        let start = Instant::now();
        for damping in [1, 42, 100] {
            for strength in [1, 38, 100] {
                let settings = Effects {
                    strength,
                    damping,
                    ..Default::default()
                };
                let mut spring = Spring::default();
                let sample = |frame: u64| start + Duration::from_millis(frame * 10);
                spring.step(start, (0., 0.), settings);
                for i in 1..=30 {
                    let pos = if i % 2 == 0 { 8000. } else { -8000. };
                    let (x, y) = spring.step(sample(i), (pos, pos), settings);
                    assert!(x.hypot(y) <= 48.00001);
                }
                for i in 31..=180 {
                    spring.step(sample(i), (8000., 8000.), settings);
                }
                assert!(!spring.active());
                spring.step(sample(181), (7800., 8000.), settings);
                assert!(spring.active());
                assert_eq!(spring.step(sample(280), (7800., 8000.), settings), (0., 0.));
                assert!(!spring.active());
            }
        }
    }

    #[test]
    fn lag_is_independent_of_refresh_and_resets_when_disabled() {
        let start = Instant::now();
        let lag = |hz: u32| {
            let mut spring = Spring::default();
            let mut value = 0.;
            for frame in 0..=hz {
                let seconds = f64::from(frame) / f64::from(hz);
                value = spring
                    .step(
                        start + Duration::from_secs_f64(seconds),
                        (900. * seconds, 0.),
                        Effects::default(),
                    )
                    .0;
            }
            assert!(value < -8.);
            let end = start + Duration::from_secs(1);
            assert_eq!(
                spring.step(end, (910., 0.), Effects::default().effective(true)),
                (0., 0.)
            );
            assert!(!spring.active());
            value
        };
        for hz in [30, 60, 90, 120, 165] {
            assert!((lag(hz) - lag(240)).abs() < 0.5, "refresh {hz}");
        }
    }

    #[test]
    fn easing_curves_have_bounded_endpoints() {
        for curve in [ease, spring_ease] {
            assert!(curve(-1.).abs() < 1e-12);
            assert!(curve(0.).abs() < 1e-12);
            assert_eq!(curve(1.), 1.);
            assert_eq!(curve(2.), 1.);
        }
        assert!(spring_ease(0.7) > 1.);
        for i in 0..=100 {
            let t = f64::from(i) / 100.;
            assert!((0.0..=1.0).contains(&ease(t)));
            assert!((0.0..=1.031).contains(&spring_ease(t)));
        }
    }
}
