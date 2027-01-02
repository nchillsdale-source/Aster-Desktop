//! Gaming Mode is a session override. It does not change a project's
//! wallpaper preference, the user's Do Not Disturb choice or GPU settings.
//! Only the optional fullscreen policy and HUD appearance are persistent.
mod controls;
mod overlay;

use super::Shell;
use crate::{config, locale::tr, ui::preferences::Observers};
use overlay::Overlay;
use serde::{Deserialize, Serialize};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Instant,
};

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Corner {
    #[default]
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
struct Preferences {
    fullscreen: bool,
    corner: Corner,
    compact: bool,
}

/// An explicit Off while an automatic trigger is active must stick until
/// that fullscreen app loses focus. No titles or process inspection needed.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
struct Mode {
    manual: bool,
    focused: Option<u32>,
    suppressed: Option<u32>,
}

impl Mode {
    fn enabled(self) -> bool {
        self.manual || (self.focused.is_some() && self.focused != self.suppressed)
    }

    fn focus(&mut self, window: Option<u32>) {
        if self.focused != window {
            self.suppressed = None;
        }
        self.focused = window;
    }

    fn set(&mut self, enabled: bool) {
        self.manual = enabled;
        self.suppressed = if enabled { None } else { self.focused };
    }
}

#[derive(Default)]
pub(super) struct State {
    prefs: Cell<Preferences>,
    mode: Cell<Mode>,
    visible: Cell<bool>,
    capturing: Cell<bool>,
    overlay: RefCell<Option<Rc<Overlay>>>,
    // Even repeated toggles can't run multiple GPU helpers at once.
    reading: Cell<bool>,
    sampled: Cell<Option<Instant>>,
    editors: Observers,
}

impl Shell {
    pub(super) fn bind_gaming(self: &Rc<Self>) {
        self.gaming.prefs.set(config::load("gaming"));
        let windows = self.taskbar().windows();
        // A fullscreen change can be a geometry-only event. Read just the
        // active fullscreen ID, and only when the user opted into this policy.
        windows.connect_fullscreen_changed(glib::clone!(@weak self as shell => move || {
            if shell.gaming.prefs.get().fullscreen {
                shell.follow_fullscreen();
            }
        }));
        self.follow_fullscreen();
        crate::portals::observe_capture(
            &self.window,
            glib::clone!(@weak self as shell => move |active| {
                shell.gaming_capture(active);
            }),
        );
    }

    pub(super) fn gaming_capture(self: &Rc<Self>, active: bool) {
        if self.gaming.capturing.replace(active) != active && self.gaming.visible.get() {
            self.sync_overlay();
        }
    }

    pub(super) fn gaming_active(&self) -> bool {
        self.gaming.mode.get().enabled()
    }

    fn follow_fullscreen(&self) {
        let mut focus = None;
        if self.gaming.prefs.get().fullscreen {
            let active = self.taskbar().windows().active_id();
            if active.is_some()
                && self.taskbar().windows().covers(None, |task, _| {
                    Some(task.id) == active && task.fullscreen && !task.minimized
                })
            {
                focus = active;
            }
        }
        let mut next = self.gaming.mode.get();
        next.focus(focus);
        self.apply_gaming(next);
    }

    fn apply_gaming(&self, next: Mode) {
        let old = self.gaming.mode.replace(next);
        if old.enabled() != next.enabled() {
            self.board.set_gaming(next.enabled());
            crate::appearance::set_gaming(next.enabled());
            self.notifications.set_gaming(next.enabled());
            self.refresh_carousel();
        }
        if old != next {
            self.gaming.editors.notify();
        }
    }

    fn set_gaming_mode(&self, on: bool) {
        let mut next = self.gaming.mode.get();
        next.set(on);
        self.apply_gaming(next);
    }

    pub(crate) fn toggle_gaming_mode(self: &Rc<Self>) {
        let on = !self.gaming.mode.get().enabled();
        self.set_gaming_mode(on);
        self.shortcut_message(tr(if on {
            "Gaming Mode on"
        } else {
            "Gaming Mode off"
        }));
    }

    pub(super) fn shortcut_message(&self, message: &str) {
        // Keep shortcut feedback above a fullscreen game, even before
        // the first menu has been opened. Never take keyboard focus.
        if self.gaming.capturing.get() {
            return;
        }
        if let Some(layers) = &self.layers {
            layers.show_hint();
        }
        self.message(message);
    }

    pub(crate) fn toggle_performance_overlay(self: &Rc<Self>) {
        self.gaming.visible.set(!self.gaming.visible.get());
        self.sync_overlay();
    }

    pub(crate) fn hide_performance_overlay(&self) {
        self.gaming.overlay.take();
        if self.gaming.visible.replace(false) {
            self.gaming.editors.notify();
        }
    }

    fn sync_overlay(self: &Rc<Self>) {
        let state = &self.gaming;
        if !state.visible.get() || state.capturing.get() {
            state.overlay.take();
        } else {
            let current = state.overlay.borrow().clone();
            if let Some(hud) = current {
                hud.configure(self);
            } else if let Some(hud) = Overlay::show(self) {
                state.overlay.replace(Some(hud));
            } else {
                state.visible.set(false);
                self.message(tr(
                    "The performance overlay is unavailable on this display.",
                ));
            }
        }
        state.editors.notify();
    }

    fn gaming_preference(self: &Rc<Self>, next: Preferences) {
        let previous = self.gaming.prefs.get();
        if next == previous {
            return;
        }
        if config::save("gaming", &next).is_err() {
            self.gaming.editors.notify();
            self.message(tr(
                "Could not save this choice. Check that your profile is writable.",
            ));
            return;
        }
        self.gaming.prefs.set(next);
        self.follow_fullscreen();
        self.sync_overlay();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_choice_survives_changes_in_focus() {
        let mut mode = Mode::default();
        assert!(!mode.enabled());
        mode.focus(Some(11));
        assert!(mode.enabled());
        mode.set(false);
        mode.focus(Some(11));
        assert!(!mode.enabled());
        mode.focus(Some(22));
        assert!(mode.enabled());
        mode.focus(None);
        assert!(!mode.enabled());
        mode.set(true);
        mode.focus(Some(33));
        mode.focus(None);
        assert!(mode.enabled());
        mode.set(false);
        assert!(!mode.enabled());
    }

    #[test]
    fn saved_appearance_cannot_turn_on_manual_session_switches() {
        let prefs: Preferences =
            serde_json::from_str(r#"{"corner":"bottom_right","compact":true}"#).unwrap();
        assert!(!prefs.fullscreen);
        assert_eq!(prefs.corner, Corner::BottomRight);
        for key in ["manual", "overlay", "visible"] {
            assert!(serde_json::from_str::<Preferences>(&format!(r#"{{"{key}":true}}"#)).is_err());
        }
    }
}
