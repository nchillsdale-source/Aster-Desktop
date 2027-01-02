//! A session overlay, never an edit to a project or a user's notification
//! settings. The supervisor owns the optional one-bit recovery marker.
//! All content filters consult the same flag, including delayed callbacks.
mod controls;
mod guard;

use super::{Page, Shell};
use crate::{locale::tr, ui::preferences::Observers};
use gtk::prelude::*;
use std::{
    cell::{Cell, RefCell},
    fs, io,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    rc::Rc,
};

const MARKER: &str = "presentation-active";

pub(super) struct State {
    enabled: Cell<bool>,
    marker: Option<PathBuf>,
    warning: Cell<bool>,
    editors: Observers,
    shields: RefCell<Vec<guard::Shield>>,
}

impl Default for State {
    fn default() -> Self {
        // A fresh login always has a new private runtime directory. A
        // supervisor restart of just the shell reuses the original one.
        let marker = crate::session::lock_screen::runtime().map(|dir| dir.join(MARKER));
        Self::new(marker)
    }
}

impl State {
    fn new(marker: Option<PathBuf>) -> Self {
        let enabled = marker.as_deref().is_some_and(|path| {
            // Fail closed on unreadable metadata. No file contents are read.
            !matches!(fs::symlink_metadata(path), Err(e) if e.kind() == io::ErrorKind::NotFound)
        });
        Self {
            enabled: Cell::new(enabled),
            marker,
            warning: Cell::default(),
            editors: Observers::default(),
            shields: RefCell::default(),
        }
    }

    fn mark(path: &Path, enabled: bool) -> io::Result<()> {
        if enabled {
            fs::OpenOptions::new()
                .write(true)
                .mode(0o600)
                .create_new(true)
                .open(path)?;
        } else {
            match fs::remove_file(path) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => (),
                result => result?,
            }
        }
        Ok(())
    }
}

impl Shell {
    pub(crate) fn presenting(&self) -> bool {
        self.presentation.enabled.get()
    }

    pub(super) fn bind_presentation(self: &Rc<Self>) {
        if self.presenting() {
            self.apply_presentation(true);
        }
    }

    pub(crate) fn toggle_presentation_mode(self: &Rc<Self>) {
        self.set_presentation_mode(!self.presenting());
    }

    fn set_presentation_mode(self: &Rc<Self>, enabled: bool) {
        if self.presentation.enabled.replace(enabled) == enabled {
            return;
        }
        // Hide even if storage is unavailable. Do not report recovery as
        // durable when the marker could not be created or removed.
        let failed = self
            .presentation
            .marker
            .as_deref()
            .map_or_else(crate::session::standalone, |path| {
                State::mark(path, enabled).is_err()
            });
        self.presentation.warning.set(failed);
        self.apply_presentation(enabled);
        if let Some(layers) = &self.layers {
            layers.show_hint();
        }
        // Only fixed strings can bypass the ordinary suppression of toasts.
        self.feedback(tr(match (enabled, failed) {
            (true, true) => "Presenting now. Check the mode again if Aster restarts.",
            (false, true) => "Presentation Mode off. Check again if Aster restarts.",
            (true, false) => "Presentation Mode on · Ctrl+Alt+H to end",
            (false, false) => "Presentation Mode off",
        }));
    }

    fn apply_presentation(self: &Rc<Self>, enabled: bool) {
        // Cancel both visible and scheduled one-shot surfaces before they
        // can draw again. A menu snapshot belongs to the previous mode.
        self.hide_hint();
        self.cancel_flight();
        self.end_cycle();
        self.refresh_carousel();
        self.end_transitions();
        self.banner("", "", 0);
        if let Some(toast) = self.toast.upgrade() {
            toast.hide();
        }
        self.notifications.set_presenting(enabled);
        if self.menu_open() {
            self.close();
        }
        if enabled {
            self.bridge.interrupt_reviews();
            self.terminal.hide();
            crate::portals::previews::stop();
        }
        self.board.set_presenting(enabled);
        self.shield_tools(enabled);
        let browser = self.settings_browser.borrow().upgrade();
        if let Some(browser) = browser {
            browser.presentation_changed();
        }
        self.taskbar().set_presenting(enabled);
        self.project_caption(&self.project());
        self.presentation.editors.notify();
    }

    /// Do not create the private tool even for a keyboard shortcut,
    /// desktop action or direct link. Start still opens application search.
    pub(super) fn block_private_tool(self: &Rc<Self>, page: Page) -> bool {
        if !self.presenting() {
            return false;
        }
        if page == Page::Menu {
            self.toggle(Page::Quick);
            return true;
        }
        if page.private_when_presenting() {
            self.show_setting("presentation");
            return true;
        }
        false
    }

    pub(super) fn block_project_access(self: &Rc<Self>) -> bool {
        if self.presenting() {
            self.show_setting("presentation");
            return true;
        }
        false
    }
}

impl Page {
    pub(super) fn private_when_presenting(self) -> bool {
        match self {
            Self::Widgets(_)
            | Self::Canvas
            | Self::Workspaces
            | Self::WorkspaceSettings(..)
            | Self::Handoff
            | Self::Agents
            | Self::Assistant
            | Self::LocalMcp
            | Self::Support(_)
            | Self::Explanation
            | Self::ModelMonitor
            | Self::Clipboard
            | Self::Trash
            | Self::Calendar
            | Self::Status(_) => true,
            Self::Menu
            | Self::Desktop(..)
            | Self::MenuSettings
            | Self::Settings
            | Self::Taskbar
            | Self::Quick
            | Self::Palette
            | Self::Overview
            | Self::Welcome
            | Self::Guide(_)
            | Self::Keys
            | Self::Power
            | Self::Quit => false,
        }
    }
}

#[cfg(test)]
mod tests;
