//! Only explicit choices create entries. Store them in Lumen's private
//! profile, never in the browsed directory or in portable settings exports.
//! Looking up a view must not stat a sleeping drive or resolve a symlink.
use super::{Browser, Change, Options};
use crate::config;
use serde::{Deserialize, Serialize};
use std::{
    cell::RefCell,
    io,
    os::unix::ffi::OsStrExt,
    path::Path,
    rc::{Rc, Weak},
};

const KEY: &str = "lumen-folder-views";
const LIMIT: usize = 2048;

#[derive(Clone, Deserialize, Serialize)]
struct Saved {
    folder: String,
    view: Options,
}

// Lumen uses one GApplication for all its windows. Load this file once,
// keep only the most recently customized folders, and update matching
// panes together after the atomic save succeeds.
thread_local! {
    static SAVED: RefCell<Vec<Saved>> = RefCell::new(config::load(KEY));
    static PANES: RefCell<Vec<Weak<Browser>>> = const { RefCell::new(vec![]) };
}

pub(super) fn observe(browser: &Rc<Browser>) {
    PANES.with_borrow_mut(|panes| {
        panes.retain(|b| b.strong_count() != 0);
        panes.push(Rc::downgrade(browser));
    });
}

#[derive(Clone, Eq, PartialEq)]
pub(super) enum Target {
    Defaults,
    Folder(String),
}

impl Target {
    fn folder(path: &Path) -> Self {
        // Include the exact native bytes. Lossy display names can collide,
        // and a list of private folder names needn't go into preferences.
        let key = glib::compute_checksum_for_data(
            glib::ChecksumType::Sha256,
            path.as_os_str().as_bytes(),
        )
        .expect("GLib supports SHA-256");
        Self::Folder(key.into())
    }

    pub(super) fn resolve(&self, defaults: Options) -> Options {
        match self {
            Self::Defaults => defaults,
            Self::Folder(key) => SAVED.with_borrow(|saved| {
                saved
                    .iter()
                    .rev()
                    .find(|s| &s.folder == key)
                    .map_or(defaults, |s| s.view.validated())
            }),
        }
    }

    pub(super) fn load(&self) -> Options {
        self.resolve(Options::load())
    }

    pub(super) fn save(&self, change: Change) -> io::Result<Options> {
        let Self::Folder(key) = self else {
            return Options::save(change);
        };
        let reset = matches!(change, Change::Reset);
        let view = if reset {
            Options::load()
        } else {
            self.load().changed(change)
        };
        SAVED.with_borrow_mut(|saved| -> io::Result<()> {
            let mut next = saved.clone();
            next.retain(|s| &s.folder != key);
            if !reset {
                next.push(Saved {
                    folder: key.clone(),
                    view,
                });
            }
            next.drain(..next.len().saturating_sub(LIMIT));
            config::save(KEY, &next)?;
            *saved = next;
            Ok(())
        })?;
        let panes: Vec<_> = PANES.with_borrow(|all| all.iter().filter_map(Weak::upgrade).collect());
        for pane in panes {
            if !pane.closed.get() && pane.view_target() == *self {
                pane.apply_view(view);
            }
        }
        Ok(view)
    }
}

impl Browser {
    pub(super) fn view_target(&self) -> Target {
        if self.remember_views.get() {
            Target::folder(&self.folder())
        } else {
            Target::Defaults
        }
    }

    pub(in crate::lumen) fn restore_view(self: &Rc<Self>) {
        self.apply_view(self.view_target().load());
    }
}
