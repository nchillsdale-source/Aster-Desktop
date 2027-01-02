//! Start and Quick Launcher share the same application catalog and search.
//! Nothing on the desktop is populated with icons. A small, short-lived
//! view is mounted only when the user explicitly opens one of these panels.

pub(crate) mod actions;
mod browser;
mod catalog;
mod folders;
mod index;
mod order;
pub(crate) use order::Shortcut;
mod pins;
pub(crate) use catalog::{fold, score, App, Apps};
pub(crate) use pins::{Change, Observer};
mod settings;
#[cfg(test)]
mod wayland_tests;

use crate::config;
use gtk::prelude::*;
use serde::{Deserialize, Serialize};
use std::{cell::RefCell, collections::BTreeSet, rc::Rc};

type Callback = Rc<dyn Fn()>;
type MenuRoute = Rc<dyn Fn(bool)>;
type LaunchListener = Rc<dyn Fn(&str, i32)>;

/// GIO reports zero when a D-Bus service handles the launch without
/// spawning a new process. The rest of this dictionary stays with GIO.
pub(crate) fn launch_pid(data: &glib::Variant) -> i32 {
    glib::VariantDict::new(Some(data))
        .lookup::<i32>("pid")
        .ok()
        .flatten()
        .unwrap_or_default()
}

#[derive(Copy, Clone)]
enum Panel {
    Menu,
    Settings,
    Embedded,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    group_by: Option<folders::GroupBy>,
    keep_open: bool,
    // Show Power in both new and existing workspaces unless explicitly hidden.
    hide_power: bool,
    // IDs survive display-name/localization changes. Missing apps simply
    // disappear from the list until reinstalled, retaining their stars.
    favorites: BTreeSet<String>,
    // Pins have user-defined order. Favorites stay alphabetized in Start.
    pins: Vec<String>,
    // Built-ins and applications share a strip. Keep the mixed sequence
    // with the workspace that owns the app pins, across both panel styles.
    shortcuts: Vec<Shortcut>,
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
            shortcuts: std::mem::take(&mut self.shortcuts),
            ..Self::default()
        };
    }
}

#[derive(Clone)]
pub struct Launcher {
    catalog: Rc<catalog::Catalog>,
    prefs: Rc<RefCell<Preferences>>,
    changes: Rc<pins::Changes>,
    launched: Rc<RefCell<Option<LaunchListener>>>,
    open_settings: Rc<RefCell<Option<Callback>>>,
    open_files: Rc<RefCell<Option<Callback>>>,
    open_overview: Rc<RefCell<Option<Callback>>>,
    open_palette: Rc<RefCell<Option<Callback>>>,
    open_power: Rc<RefCell<Option<Callback>>>,
    open_menu_page: Rc<RefCell<Option<MenuRoute>>>,
    open_help: Rc<RefCell<Option<MenuRoute>>>,
}

impl Launcher {
    pub fn new() -> Self {
        let changes = Rc::new(pins::Changes::default());
        Self {
            catalog: catalog::Catalog::new(&changes),
            prefs: Rc::new(RefCell::new(Preferences::load(0))),
            changes,
            launched: Rc::default(),
            open_settings: Rc::default(),
            open_files: Rc::default(),
            open_overview: Rc::default(),
            open_palette: Rc::default(),
            open_power: Rc::default(),
            open_menu_page: Rc::default(),
            open_help: Rc::default(),
        }
    }

    /// Only the standalone preview needs launch feedback. A nested or login
    /// desktop already receives the authoritative list of actual windows.
    pub(crate) fn on_launch(&self, listener: Option<LaunchListener>) {
        self.launched.replace(listener);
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
        self.changes.notify(Change::Shortcuts);
    }

    /// Shell registers its navigation callback after construction. The
    /// callback should capture Shell weakly, since it owns this launcher.
    pub fn set_open_settings(&self, callback: Callback) {
        self.open_settings.replace(Some(callback));
    }

    pub fn set_open_files(&self, callback: Callback) {
        self.open_files.replace(Some(callback));
    }

    pub fn set_open_overview(&self, callback: Callback) {
        self.open_overview.replace(Some(callback));
    }

    pub fn set_open_help(&self, callback: MenuRoute) {
        self.open_help.replace(Some(callback));
    }

    pub fn set_open_palette(&self, callback: Callback) {
        self.open_palette.replace(Some(callback));
    }

    pub fn set_open_power(&self, callback: Callback) {
        self.open_power.replace(Some(callback));
    }

    /// Start itself is an anchored popup. Its preferences are a movable
    /// window. Ask the shell to change surfaces when crossing that boundary
    /// so the preferences title bar always has working window actions.
    pub fn set_open_menu_page(&self, callback: MenuRoute) {
        self.open_menu_page.replace(Some(callback));
    }

    pub fn quick(&self, close: Callback) -> gtk::Widget {
        browser::build(self, None, close)
    }

    pub fn menu(&self, close: Callback) -> gtk::Widget {
        self.panel(Panel::Menu, close)
    }

    pub fn settings(&self, close: Callback) -> gtk::Widget {
        self.preferences(Some(close))
    }

    /// Aster Settings supplies navigation and scrolling. Only the standalone
    /// editor needs its own frame and a way back to the anchored Start menu.
    pub fn preferences(&self, done: Option<Callback>) -> gtk::Widget {
        match done {
            Some(close) => self.panel(Panel::Settings, close),
            None => self.panel(Panel::Embedded, Rc::new(|| {})),
        }
    }

    fn panel(&self, panel: Panel, close: Callback) -> gtk::Widget {
        let frame = gtk::Box::new(gtk::Orientation::Vertical, 0);
        self.mount(&frame, panel, close);
        frame.upcast()
    }

    /// Reset replaces just this frame's contents, preserving the user's
    /// window geometry. Weakly capture the frame so closing the overlay
    /// frees every child and handler, even during a workspace switch.
    fn mount(&self, frame: &gtk::Box, panel: Panel, close: Callback) {
        let workspace = self.prefs.borrow().workspace.clone();
        let switch = |page| -> Callback {
            Rc::new(glib::clone!(
                @weak workspace as _current, @weak frame, @strong self as launcher, @strong close => move || {
                    let route = launcher.open_menu_page.borrow().clone();
                    if matches!((panel, page), (Panel::Menu, Panel::Settings) | (Panel::Settings, Panel::Menu)) {
                        if let Some(open) = route {
                            if frame.is_mapped() { open(matches!(page, Panel::Settings)); }
                            return;
                        }
                    }
                    launcher.mount(&frame, page, close.clone());
                }
            ))
        };
        // Reset rebuilds the controls. Preserve keyboard focus within this
        // frame without stealing it from the global Settings search field.
        let restore_focus = frame.focus_child().is_some();
        for child in frame.children() {
            frame.remove(&child);
        }
        let content = match panel {
            Panel::Menu => browser::build(self, Some(switch(Panel::Settings)), close),
            Panel::Settings => settings::build(
                self,
                frame,
                Some(switch(Panel::Menu)),
                switch(panel),
                restore_focus,
            ),
            Panel::Embedded => settings::build(self, frame, None, switch(panel), restore_focus),
        };
        frame.pack_start(&content, matches!(panel, Panel::Settings), true, 0);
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
        assert!(prefs.grid && !prefs.keep_open && !prefs.hide_power);
        prefs.hide_power = true;
        prefs.toggle("web.desktop");
        prefs.toggle("web.desktop");
        prefs.reset();
        let saved = serde_json::to_vec(&prefs).unwrap();
        let loaded: Preferences = serde_json::from_slice(&saved).unwrap();
        assert!(!loaded.grid && !loaded.hide_power);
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
