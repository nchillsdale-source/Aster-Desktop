//! Keep Start, the Dock and the taskbar in sync through an ordered list
//! of desktop IDs. Retain pins for missing apps so a temporary uninstall
//! doesn't erase the user's ordering.
//!
//! Each view owns its subscription. The publisher keeps weak references
//! so reopening Start cannot keep earlier menus or callbacks alive.

use super::{App, Launcher, Preferences, Shortcut};
use std::{
    cell::RefCell,
    collections::HashSet,
    rc::{Rc, Weak},
};

#[derive(Clone, Copy)]
pub(crate) enum Change<'a> {
    Shortcuts,
    // Retain the old snapshot only for the duration of this notification.
    // A subscriber with no visible apps can leave discovery lazy.
    Catalog(&'a [App]),
}

pub(crate) type Observer = dyn Fn(Change<'_>);

#[derive(Default)]
pub(super) struct Changes {
    callbacks: RefCell<Vec<Weak<Observer>>>,
}

impl Changes {
    pub(super) fn notify(&self, change: Change<'_>) {
        // Release the borrow before entering GTK. A callback may replace a
        // view, and that view may subscribe while this notification is live.
        let active: Vec<_> = self
            .callbacks
            .borrow()
            .iter()
            .filter_map(Weak::upgrade)
            .collect();
        for callback in active {
            callback(change);
        }
    }
}

impl Preferences {
    pub(super) fn clean_pins(&mut self) {
        let mut seen = HashSet::new();
        self.pins
            .retain(|id| !id.is_empty() && !id.contains('\0') && seen.insert(id.clone()));
        self.sync_pin_slots();
    }

    /// Start can reorder apps without seeing the built-in tools between
    /// them. Keep each stored app ID in the slot currently shown on the
    /// panel. Otherwise, unpinning an app after a move deletes the *old*
    /// slot, silently moving other apps across the adjacent tools.
    fn sync_pin_slots(&mut self) {
        if self.shortcuts.is_empty() {
            return; // A legacy profile still follows the default tool order.
        }
        let mut available = self.pins.iter().collect::<HashSet<_>>();
        self.shortcuts.retain(|entry| match entry {
            Shortcut::Tool(_) => true,
            Shortcut::App(id) => available.remove(id),
        });
        let mut pins = self.pins.iter();
        for slot in &mut self.shortcuts {
            if let Shortcut::App(id) = slot {
                // Retaining only unique known IDs guarantees enough pins.
                if let Some(pin) = pins.next() {
                    id.clone_from(pin);
                }
            }
        }
        self.shortcuts.extend(pins.cloned().map(Shortcut::App));
    }

    fn change_pin(&mut self, id: &str, pinned: bool) {
        if pinned {
            self.pins.push(id.to_owned());
        } else {
            self.pins.retain(|item| item != id);
        }
        self.sync_pin_slots();
    }

    /// Moving A onto C places A at C's original position. Do not swap the
    /// endpoints, since all the other pins should keep their relative order.
    fn move_pin(&mut self, source: &str, target: &str) {
        let from = self.pins.iter().position(|id| id == source);
        let to = self.pins.iter().position(|id| id == target);
        if let (Some(from), Some(to)) = (from, to) {
            let id = self.pins.remove(from);
            self.pins.insert(to, id);
            self.sync_pin_slots();
        }
    }
}

impl Launcher {
    pub(crate) fn apps(&self) -> Rc<Vec<App>> {
        self.catalog.snapshot()
    }

    pub(crate) fn pins(&self) -> Vec<String> {
        self.prefs.borrow().pins.clone()
    }

    pub(crate) fn pinned(&self, id: &str) -> bool {
        self.prefs.borrow().pins.iter().any(|item| item == id)
    }

    pub(crate) fn watch(&self, callback: impl Fn(Change<'_>) + 'static) -> Rc<Observer> {
        let callback: Rc<Observer> = Rc::new(callback);
        let mut observers = self.changes.callbacks.borrow_mut();
        observers.retain(|weak| weak.strong_count() != 0);
        observers.push(Rc::downgrade(&callback));
        callback
    }

    /// Stale popups may only remove a pin or add a *known* installed app.
    /// In particular a Wayland app ID is never interpreted as an executable.
    pub(crate) fn set_pin(&self, id: &str, pinned: bool) -> bool {
        if pinned == self.pinned(id) {
            return true;
        }
        if pinned && !self.apps().iter().any(|app| app.id == id) {
            return false;
        }
        self.edit(|prefs| prefs.change_pin(id, pinned));
        self.changes.notify(Change::Shortcuts);
        !self.prefs.borrow().unsaved
    }

    pub(crate) fn move_pin(&self, source: &str, target: &str) -> bool {
        if !self.pinned(source) || !self.pinned(target) || source == target {
            return false;
        }
        self.edit(|prefs| prefs.move_pin(source, target));
        self.changes.notify(Change::Shortcuts);
        !self.prefs.borrow().unsaved
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn context_move_then_unpin_removes_visible_slot_and_survives_reload() {
        use Shortcut::{App, Tool};
        let mut prefs = Preferences {
            pins: vec!["one".into(), "two".into()],
            shortcuts: vec![App("one".into()), Tool("files".into()), App("two".into())],
            ..Preferences::default()
        };
        prefs.move_pin("two", "one");
        prefs.change_pin("two", false);
        let disk = serde_json::to_string(&prefs).unwrap();
        let mut reopened: Preferences = serde_json::from_str(&disk).unwrap();
        reopened.clean_pins();
        assert_eq!(
            reopened.shortcuts,
            [Tool("files".into()), App("one".into())]
        );
        reopened.change_pin("two", true);
        assert_eq!(
            reopened.shortcuts,
            [Tool("files".into()), App("one".into()), App("two".into())]
        );
    }

    #[test]
    fn pin_order_survives_reset_and_missing_apps() {
        let mut prefs: Preferences = serde_json::from_str(
            r#"{"pins":["a.desktop","b.desktop","","a.desktop","c.desktop"]}"#,
        )
        .unwrap();
        prefs.clean_pins();
        prefs.move_pin("a.desktop", "c.desktop");
        prefs.move_pin("removed.desktop", "a.desktop");
        prefs.reset();
        let disk = serde_json::to_string(&prefs).unwrap();
        let mut reopened: Preferences = serde_json::from_str(&disk).unwrap();
        assert_eq!(reopened.pins, ["b.desktop", "c.desktop", "a.desktop"]);
        reopened.move_pin("a.desktop", "b.desktop");
        assert_eq!(reopened.pins, ["a.desktop", "b.desktop", "c.desktop"]);
    }
}
