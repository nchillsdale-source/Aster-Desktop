//! Desktop Effects are profile preferences. Only a resolved snapshot goes to
//! the Aster compositor. The shell also uses that snapshot for its own tools.
//! Changing Reduce Motion must not overwrite the user's preferred styles.
#[path = "../compositor/src/motion.rs"]
mod motion;
pub(crate) use motion::*;

use crate::{accessibility, config, shell};
use serde::{Deserialize, Serialize};
use std::cell::Cell;

const KEY: &str = "desktop-effects";
// These two effects run in the shell, independent of compositor rendering.
// Keep the compositor's strict wire format and old preference file unchanged.
const SWITCH_KEY: &str = "switching-effects";
// Keep the switcher choice separate. Older Aster builds strictly reject
// unknown switching-effects fields, including during a rollback.
const ALT_TAB_KEY: &str = "alt-tab";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Switcher {
    /// The preferred view. The shell still has to confirm acceleration.
    pub carousel: bool,
    /// Local preference only. Never authorizes capture and never changes
    /// the independent taskbar hover preference.
    pub live_previews: bool,
}

impl Default for Switcher {
    fn default() -> Self {
        Self {
            carousel: true,
            live_previews: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SwitchStyle {
    Off,
    Fade,
    Slide,
    Zoom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Switching {
    pub workspace: SwitchStyle,
    pub alt_tab: SwitchStyle,
    pub duration_ms: u16,
}

impl Default for Switching {
    fn default() -> Self {
        Self {
            workspace: SwitchStyle::Slide,
            alt_tab: SwitchStyle::Zoom,
            duration_ms: 200,
        }
    }
}

impl Switching {
    pub fn animated(self) -> bool {
        self.workspace != SwitchStyle::Off || self.alt_tab != SwitchStyle::Off
    }

    fn valid(self) -> bool {
        (80..=500).contains(&self.duration_ms)
    }

    fn effective(mut self, enabled: bool) -> Self {
        if !enabled {
            self.workspace = SwitchStyle::Off;
            self.alt_tab = SwitchStyle::Off;
        }
        self
    }
}

thread_local! {
    static SAVED: Cell<Effects> = Cell::new(Effects::default());
    static SWITCHING: Cell<Switching> = Cell::new(Switching::default());
    static SWITCHER: Cell<Switcher> = Cell::new(Switcher::default());
    static SYNCED: Cell<bool> = const { Cell::new(true) };
}

pub(crate) fn install() {
    // An absent file uses the defaults. A damaged or shared file might
    // contain an opt-out, so never infer permission to show live contents.
    SWITCHER.set(
        config::private_profile(0, ALT_TAB_KEY, 4096).unwrap_or(Switcher {
            carousel: false,
            live_previews: false,
        }),
    );
    let saved: Effects = config::load(KEY);
    SAVED.set(if saved.valid() {
        saved
    } else {
        Effects::default()
    });
    let switching: Switching = config::load(SWITCH_KEY);
    SWITCHING.set(if switching.valid() {
        switching
    } else {
        Switching::default()
    });
    sync();
}

pub(crate) fn preferences() -> Effects {
    SAVED.get()
}

pub(crate) fn current() -> Effects {
    preferences().effective(accessibility::reduce_motion())
}

pub(crate) fn switching() -> Switching {
    SWITCHING.get()
}

pub(crate) fn switcher() -> Switcher {
    SWITCHER.get()
}

pub(crate) fn effective_switching(gaming: bool) -> Switching {
    switching().effective(
        preferences().enabled
            && !accessibility::reduce_motion()
            && !gaming
            && !crate::session::recovery(),
    )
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

/// A Reset or a style choice while dragging a slider can change several
/// documents at once. Stage those together before touching the live values.
pub(crate) fn save_choices(value: Effects, next: Switching) -> bool {
    save_all(value, next, switcher())
}

// Time Machine distinguishes a missing preference (Default) from an
// explicit 3D Carousel choice. A local preview edit must preserve both.
fn switcher_document(look: Switcher) -> serde_json::Value {
    if look.carousel
        && switcher().carousel
        && config::private_profile::<serde_json::Value>(0, ALT_TAB_KEY, 4096)
            .is_ok_and(|doc| doc.get("carousel").is_none())
    {
        serde_json::json!({"live_previews": look.live_previews})
    } else {
        serde_json::json!(look)
    }
}

pub(crate) fn save_all(value: Effects, next: Switching, look: Switcher) -> bool {
    if !next.valid() || !value.valid() {
        return false;
    }
    if next == switching() && look == switcher() {
        return value == preferences() || save(value);
    }
    let update_windows = value != preferences();
    if !update_windows && look == switcher() {
        if config::save(SWITCH_KEY, &next).is_err() {
            return false;
        }
    } else if !update_windows && next == switching() {
        if config::save(ALT_TAB_KEY, &switcher_document(look)).is_err() {
            return false;
        }
    } else {
        let mut batch = config::setup::Setup::default();
        if (update_windows && batch.stage(0, KEY, &value).is_err())
            || (next != switching() && batch.stage(0, SWITCH_KEY, &next).is_err())
            || (look != switcher()
                && batch
                    .stage(0, ALT_TAB_KEY, &switcher_document(look))
                    .is_err())
        {
            return false;
        }
        if let Err(failure) = batch.commit() {
            if failure == config::setup::Failure::Partial {
                // A rollback failed. Reflect exactly what the next login
                // will read, while still reporting the save failure.
                install();
            }
            return false;
        }
        if update_windows {
            SAVED.set(value);
            sync();
        }
    }
    SWITCHING.set(next);
    SWITCHER.set(look);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn carousel_preference_is_compatible_with_previous_switching_documents() {
        let defaults = Switcher::default();
        assert!(defaults.carousel && defaults.live_previews);
        assert_eq!(serde_json::from_str::<Switcher>("{}").unwrap(), defaults);
        let classic: Switcher = serde_json::from_str(r#"{"carousel":false}"#).unwrap();
        assert!(!classic.carousel && classic.live_previews);
        let icons: Switcher = serde_json::from_str(r#"{"live_previews":false}"#).unwrap();
        assert!(icons.carousel && !icons.live_previews);
        assert_eq!(
            serde_json::to_value(icons).unwrap(),
            serde_json::json!({"carousel":true,"live_previews":false})
        );
        assert!(serde_json::from_str::<Switcher>(r#"{"live_previews":"off"}"#).is_err());
        assert!(serde_json::from_str::<Switcher>(r#"{"live_previews":null}"#).is_err());
        assert!(serde_json::from_str::<Switcher>(r#"{"carousel":1}"#).is_err());
        assert!(serde_json::from_str::<Switcher>(r#"{"force":true}"#).is_err());
        let legacy = serde_json::to_value(Switching::default()).unwrap();
        assert_eq!(legacy.as_object().unwrap().len(), 3);
        assert!(legacy.get("carousel").is_none());
    }

    #[test]
    fn switching_policy_preserves_choices_and_bounds() {
        let custom: Switching =
            serde_json::from_str(r#"{"workspace":"fade","alt_tab":"slide"}"#).unwrap();
        assert_eq!(custom.duration_ms, 200);
        assert_eq!(custom.workspace, SwitchStyle::Fade);
        assert_eq!(custom.alt_tab, SwitchStyle::Slide);
        assert!(!custom.effective(false).animated());
        assert_eq!(custom.effective(true), custom);
        for duration_ms in [0, 79, 80, 500, 501, u16::MAX] {
            let settings = Switching {
                duration_ms,
                ..custom
            };
            assert_eq!(settings.valid(), matches!(duration_ms, 80 | 500));
        }
        assert!(serde_json::from_str::<Switching>(r#"{"workspace":"script"}"#).is_err());
        assert!(serde_json::from_str::<Switching>(r#"{"command":"run"}"#).is_err());
    }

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
        assert!(spring_ease(0.5) > 1.);
        assert!(spring_ease(0.75) < 1.);
        for i in 0..=100 {
            let t = f64::from(i) / 100.;
            assert!((0.0..=1.0).contains(&ease(t)));
            assert!((0.0..=1.05).contains(&spring_ease(t)));
        }
    }

    #[test]
    fn minimize_and_return_are_independent_for_every_style_pair() {
        for (minimize, hide) in [
            (Minimize::Off, TaskStyle::Off),
            (Minimize::Fade, TaskStyle::Fade),
            (Minimize::Zoom, TaskStyle::Zoom),
            (Minimize::Slide, TaskStyle::Slide),
        ] {
            for (maximize, show) in [
                (Maximize::Off, TaskStyle::Off),
                (Maximize::Fade, TaskStyle::Fade),
                (Maximize::Zoom, TaskStyle::Zoom),
                (Maximize::Spring, TaskStyle::Spring),
            ] {
                let prefs = Effects {
                    minimize,
                    maximize,
                    ..Effects::default()
                };
                assert_eq!(prefs.task_style(false), hide);
                assert_eq!(prefs.task_style(true), show);
                for restoring in [false, true] {
                    assert_eq!(prefs.effective(true).task_style(restoring), TaskStyle::Off);
                    let disabled = Effects {
                        enabled: false,
                        ..prefs
                    };
                    assert_eq!(
                        disabled.effective(false).task_style(restoring),
                        TaskStyle::Off
                    );
                }
            }
        }
    }

    #[test]
    fn spring_returns_at_full_opacity_and_rebounds_inside_the_screen() {
        let icon = (48, 32);
        let snap = (2925, 507);
        let fade = TaskStyle::Fade.sample(0.5);
        assert_eq!((fade.axis(icon, snap), fade.alpha), (snap, 0.5));
        let zoom = TaskStyle::Zoom.sample(0.5);
        assert_eq!((zoom.axis(icon, snap), zoom.alpha), ((1487, 270), 1.));
        let slide = TaskStyle::Slide.sample(0.5);
        assert_eq!(
            (slide.axis((160, 80), (80, 80)), slide.alpha),
            ((120, 80), 0.5)
        );
        let sample = |t| TaskStyle::Spring.sample(ease(t)).axis(icon, snap);
        assert_eq!(sample(0.), icon);
        assert!(sample(0.5).1 > snap.1 + 20);
        assert!(sample(0.67).1 < snap.1 - 10);
        assert_eq!(sample(1.), snap);
        for tick in 0..=100 {
            let t = f64::from(tick) / 100.;
            let frame = TaskStyle::Spring.sample(ease(t));
            let (x, w) = frame.axis(icon, snap);
            assert_eq!(frame.alpha, 1.);
            let center = 2 * x + w;
            let target = 2 * snap.0 + snap.1;
            assert!(center <= target + 1);
            if t >= 0.5 {
                assert!((center - target).abs() <= 1);
            }
            let p = resize_spring(t, (7680, 4320), (180, 600));
            let width = 7680. + (180. - 7680.) * p;
            assert!(width >= 162. - 1e-9);
        }
    }
}
