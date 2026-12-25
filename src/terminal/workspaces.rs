//! The shell keeps a single drawer widget for positioning, focus and input
//! regions. Only the active workspace contributes pages to its notebook.
//! Inactive workspaces retain their existing VTE widgets and PTYs, without
//! extra notebooks, keyboard handlers, timers or background shell launches.

use super::{Inner, Tab, Terminal};
use gtk::prelude::*;
use std::path::{Path, PathBuf};

pub(super) struct Parked {
    pub(super) tabs: Vec<Tab>,
    selected: usize,
    next_number: u64,
}

fn busy(tabs: &[Tab]) -> bool {
    tabs.iter().any(|tab| tab.shell.has_process())
}

impl Terminal {
    /// Change the starting folder for future tabs without ever changing a
    /// running shell's directory. Workspace zero is always the home folder.
    /// Selecting a project alone must not start a shell or read its files.
    pub fn switch_workspace(&self, id: u64, root: Option<&Path>) {
        let inner = &self.0;
        inner.root.replace(root.map(Path::to_owned));
        if inner.workspace.get() == id {
            return;
        }

        inner.hide();
        inner.park();
        inner.workspace.set(id);
        // Publish the sessions before calling GTK. Its synchronous page-added
        // observers must see the running state even for the first page.
        let saved = inner.parked.borrow_mut().remove(&id);
        if let Some(saved) = saved {
            inner.next_number.set(saved.next_number);
            inner.tabs.replace(saved.tabs);
            for tab in inner.tabs.borrow().iter() {
                inner.attach(tab);
            }
            inner.notebook.set_current_page(Some(saved.selected as u32));
        } else {
            inner.next_number.set(1);
        }
    }

    /// Count shells whose asynchronous spawn is pending as busy, too. A
    /// project must not disappear in the interval before VTE returns a PID.
    pub fn workspace_busy(&self, id: u64) -> bool {
        let inner = &self.0;
        (inner.workspace.get() == id && busy(&inner.tabs.borrow()))
            || inner
                .parked
                .borrow()
                .get(&id)
                .is_some_and(|session| busy(&session.tabs))
    }

    /// The project controller only forgets inactive projects. Guard against
    /// stale UI actions here as well, so removal cannot kill a running PTY.
    pub fn forget_workspace(&self, id: u64) {
        if id != 0 && id != self.0.workspace.get() && !self.workspace_busy(id) {
            self.0.parked.borrow_mut().remove(&id);
        }
    }

    /// Quitting the desktop affects every workspace, including hidden ones.
    pub fn has_running_sessions(&self) -> bool {
        busy(&self.0.tabs.borrow())
            || self
                .0
                .parked
                .borrow()
                .values()
                .any(|session| busy(&session.tabs))
    }
}

impl Inner {
    /// Registered projects use canonical paths. A project may be moved and
    /// replaced by a symlink between switching and opening another tab.
    /// Check at launch so that tab cannot silently follow a new checkout.
    pub(super) fn starting_directory(&self) -> Option<PathBuf> {
        if self.workspace.get() == 0 {
            return Some(glib::home_dir());
        }
        let root = self.root.borrow();
        let project = root.as_ref()?;
        let current = project.canonicalize().ok()?;
        (current == *project).then_some(current)
    }

    fn park(&self) {
        let mut tabs = self.tabs.take();
        if tabs.is_empty() {
            return; // An unopened or completely closed workspace costs nothing.
        }

        // GTK owns drag-and-drop order. Keep strong references to both the
        // page and its label during removal, so VTE and its signal handlers
        // stay alive and can be mounted again without calling spawn().
        let selected = self.notebook.current_page().unwrap_or(0) as usize;
        tabs.sort_by_cached_key(|tab| self.notebook.page_num(&tab.page));
        let count = tabs.len() as u32;
        self.parked.borrow_mut().insert(
            self.workspace.get(),
            Parked {
                tabs,
                selected,
                next_number: self.next_number.get(),
            },
        );
        for index in (0..count).rev() {
            self.notebook.remove_page(Some(index));
        }
    }

    /// The VTE child-exit signal can arrive after a project switch. The
    /// original workspace ID and page identity identify the right tab, even
    /// if its old number is already being used in the visible workspace.
    pub(super) fn remove_parked(&self, id: u64, page: &gtk::Widget) {
        let mut parked = self.parked.borrow_mut();
        let Some(session) = parked.get_mut(&id) else {
            return;
        };
        let Some(index) = session.tabs.iter().position(|tab| tab.page == *page) else {
            return;
        };
        session.tabs.remove(index);
        if session.tabs.is_empty() {
            parked.remove(&id);
        } else {
            // Keep the same selected page if it survived. If it exited,
            // select the next one, or the previous one at the end.
            if index < session.selected {
                session.selected -= 1;
            }
            session.selected = session.selected.min(session.tabs.len() - 1);
        }
    }
}
