//! Start and Quick Launch share the same application catalog and search.
//! Nothing on the desktop is populated with icons. A small, short-lived
//! view is mounted only when the user explicitly opens one of these panels.

pub(crate) mod actions;
mod browser;
mod catalog;
mod pins;
pub(crate) use catalog::App;
mod settings;
#[cfg(test)]
mod wayland_tests;

use crate::config;
use gtk::prelude::*;
use serde::{Deserialize, Serialize};
use std::{cell::RefCell, collections::BTreeSet, rc::Rc};

type Close = Rc<dyn Fn()>;
type SwitchPanel = Rc<dyn Fn(Panel)>;

#[derive(Copy, Clone)]
enum Panel {
    Menu,
    Settings,
}

#[derive(Debug, Default, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Accent {
    #[default]
    Apricot,
    Sky,
    Mint,
    Lilac,
}

impl Accent {
    fn class(self) -> &'static str {
        match self {
            Self::Apricot => "launch-apricot",
            Self::Sky => "launch-sky",
            Self::Mint => "launch-mint",
            Self::Lilac => "launch-lilac",
        }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Preferences {
    // A fresh allocation on each switch identifies *this visit* to the
    // workspace. Old menu callbacks hold only a Weak reference, so even a
    // quick Home → project → Home round trip cannot reactivate them.
    #[serde(skip)]
    workspace: Rc<u64>,
    grid: bool,
    compact: bool,
    accent: Accent,
    search_bottom: bool,
    open_favorites: bool,
    keep_open: bool,
    // IDs survive display-name/localization changes. Missing apps simply
    // disappear from the list until reinstalled, retaining their stars.
    favorites: BTreeSet<String>,
    // Pins have user-defined order. Favorites stay alphabetized in Start.
    pins: Vec<String>,
    // Show a write failure until a subsequent edit saves the entire document.
    // This flag belongs only to the current session.
    #[serde(skip)]
    unsaved: bool,
}

impl Preferences {
    fn load(id: u64) -> Self {
        let mut prefs: Self = config::load_for(id, "launcher");
        prefs.workspace = Rc::new(id);
        prefs.clean_pins();
        prefs
    }

    fn flush(&mut self) -> std::io::Result<()> {
        if self.unsaved {
            config::save_for(*self.workspace, "launcher", self)?;
            self.unsaved = false;
        }
        Ok(())
    }

    fn toggle(&mut self, id: &str) {
        if !self.favorites.remove(id) {
            self.favorites.insert(id.to_string());
        }
    }

    fn reset(&mut self) {
        *self = Self {
            workspace: self.workspace.clone(),
            favorites: std::mem::take(&mut self.favorites),
            pins: std::mem::take(&mut self.pins),
            ..Self::default()
        };
    }
}

#[derive(Clone)]
pub struct Launcher {
    catalog: Rc<catalog::Catalog>,
    prefs: Rc<RefCell<Preferences>>,
    changes: Rc<pins::Changes>,
}

impl Launcher {
    pub fn new() -> Self {
        let changes = Rc::new(pins::Changes::default());
        Self {
            catalog: catalog::Catalog::new(&changes),
            prefs: Rc::new(RefCell::new(Preferences::load(0))),
            changes,
        }
    }

    /// Normally edits are already on disk. Retry a failed save before the
    /// shell commits to another project, preserving pin order on I/O errors.
    pub fn flush_for_switch(&self) -> std::io::Result<()> {
        self.prefs.borrow_mut().flush()
    }

    /// All launcher clones, including the task strip, see the new pins
    /// together. The application catalog remains valid across projects.
    pub fn switch_workspace(&self, id: u64) {
        if *self.prefs.borrow().workspace == id {
            return;
        }
        if self.flush_for_switch().is_err() {
            return;
        }
        self.prefs.replace(Preferences::load(id));
        // Notify only after dropping the borrow. Observers read pins while
        // synchronously rebuilding their GTK buttons.
        self.changes.notify();
    }

    pub fn quick(&self, close: Close) -> gtk::Widget {
        browser::build(self, None, close)
    }

    pub fn menu(&self, close: Close) -> gtk::Widget {
        self.panel(Panel::Menu, close)
    }

    pub fn settings(&self, close: Close) -> gtk::Widget {
        self.panel(Panel::Settings, close)
    }

    fn panel(&self, panel: Panel, close: Close) -> gtk::Widget {
        let frame = gtk::Box::new(gtk::Orientation::Vertical, 0);
        self.mount(&frame, panel, close);
        frame.upcast()
    }

    /// Replacing one child keeps the whole panel anchored at the Start button.
    /// Weakly capture the frame so closing the overlay frees every child and
    /// handler. Unopened settings never allocate any controls.
    fn mount(&self, frame: &gtk::Box, panel: Panel, close: Close) {
        let workspace = self.prefs.borrow().workspace.clone();
        let switch: SwitchPanel = Rc::new(glib::clone!(
            @weak workspace as _current, @weak frame, @strong self as launcher, @strong close => move |panel| {
                launcher.mount(&frame, panel, close.clone());
            }
        ));
        for child in frame.children() {
            frame.remove(&child);
        }
        let content = match panel {
            Panel::Menu => browser::build(self, Some(switch), close),
            Panel::Settings => settings::build(self, switch),
        };
        frame.add(&content);
        frame.show_all();
    }

    /// Persist immediately so Escape, outside clicks and Done all behave the
    /// same. On a read-only filesystem the in-memory change is still useful.
    fn edit(&self, update: impl FnOnce(&mut Preferences)) {
        let mut preferences = self.prefs.borrow_mut();
        update(&mut preferences);
        preferences.unsaved = true;
        // Each editing control displays the retained unsaved flag if this
        // attempt fails. The next edit or workspace switch retries it.
        let _ = preferences.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn older_settings_keep_stars_across_reset_and_reopen() {
        let mut prefs: Preferences =
            serde_json::from_str(r#"{"grid":true,"favorites":["dev.desktop"]}"#).unwrap();
        assert!(prefs.grid && !prefs.keep_open);
        prefs.toggle("web.desktop");
        prefs.toggle("web.desktop");
        prefs.reset();
        let saved = serde_json::to_vec(&prefs).unwrap();
        let loaded: Preferences = serde_json::from_slice(&saved).unwrap();
        assert!(!loaded.grid);
        assert_eq!(
            loaded.favorites.into_iter().collect::<Vec<_>>(),
            ["dev.desktop"]
        );
    }

    #[test]
    fn reset_keeps_the_current_binding_but_disk_cannot_select_a_project() {
        let mut prefs = Preferences {
            workspace: Rc::new(73),
            ..Preferences::default()
        };
        let token = Rc::downgrade(&prefs.workspace);
        prefs.reset();
        assert_eq!(*token.upgrade().unwrap(), 73);
        let document = serde_json::to_value(&prefs).unwrap();
        assert!(document.get("workspace").is_none());
        let loaded: Preferences = serde_json::from_str(r#"{"workspace":12}"#).unwrap();
        assert_eq!(*loaded.workspace, 0);
    }
}
