//! Reports and troubleshooting share one local evidence editor. Opening it
//! never reads the journal, starts a model, or contacts the issue tracker.
//! Only plain, reviewed text crosses either handoff boundary.
mod evidence;
mod field;
mod image;
mod logs;
mod prefs;
mod review;
mod scrub;
mod source;
#[cfg(test)]
mod tests;

pub(crate) use field::{copy_text, protect};
pub(crate) use prefs::preferences;
pub(crate) use scrub::{reviewable, visible};

use crate::{locale::tr, ui};
use field::{action, check, note, row, Field};
use gtk::prelude::*;
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub(crate) enum Mode {
    Bug,
    Explain,
}

impl Mode {
    fn title(self) -> &'static str {
        tr(match self {
            Self::Bug => "Report a Bug",
            Self::Explain => "Troubleshoot with Assistant",
        })
    }
}

type Draft = Box<dyn Fn(String) -> Result<(), &'static str>>;

struct Desk {
    shell: Option<Weak<crate::shell::Shell>>,
    mode: Mode,
    body: gtk::Box,
    ask: Draft,
    codex: Draft,
    active: Cell<bool>,
    pending: RefCell<Option<Arc<AtomicBool>>>,
    child: RefCell<Option<gtk::Window>>,
    png: RefCell<Option<glib::Bytes>>,
    decoding: RefCell<Option<crate::lumen::decoder::Cancel>>,
}

thread_local! {
    static WINDOWS: RefCell<Vec<Weak<Desk>>> = const { RefCell::new(Vec::new()) };
}

/// Lock, sign-out and project changes invalidate snapshots and worker replies
/// even if GTK keeps the containing tool mapped or minimized.
pub(crate) fn revoke() {
    let open = WINDOWS.with(|w| {
        w.borrow()
            .iter()
            .filter_map(Weak::upgrade)
            .collect::<Vec<_>>()
    });
    for desk in open {
        if desk.active.get() {
            desk.reset();
        }
    }
}

pub(crate) fn panel(
    shell: &Rc<crate::shell::Shell>,
    mode: Mode,
    ask_assistant: impl Fn(String) -> Result<(), &'static str> + 'static,
    draft_codex: impl Fn(String) -> Result<(), &'static str> + 'static,
) -> gtk::Widget {
    inner(
        Some(Rc::downgrade(shell)),
        mode,
        Box::new(ask_assistant),
        Box::new(draft_codex),
    )
}

fn inner(
    shell: Option<Weak<crate::shell::Shell>>,
    mode: Mode,
    ask: Draft,
    codex: Draft,
) -> gtk::Widget {
    let desk = Rc::new(Desk {
        shell,
        mode,
        body: ui::vbox(10),
        ask,
        codex,
        active: Cell::new(true),
        pending: RefCell::default(),
        child: RefCell::default(),
        png: RefCell::default(),
        decoding: RefCell::default(),
    });
    let (name, icon) = match mode {
        Mode::Bug => ("support-bug", "aster-checklist"),
        Mode::Explain => ("support-explain", "aster-troubleshoot"),
    };
    let header = ui::window::header(mode.title(), icon, tr("Close"));
    let frame = ui::window::wrap(&header, &desk.body);
    frame.set_widget_name(name);
    WINDOWS.with(|open| {
        let mut open = open.borrow_mut();
        open.retain(|d| d.strong_count() > 0);
        open.push(Rc::downgrade(&desk));
    });
    desk.reset();
    frame.connect_destroy(move |_| desk.cancel());
    frame.upcast()
}

impl Desk {
    /// Ignore queued signals from controls belonging to a parked, closed
    /// or replaced page. The handoff owner also checks workspace identity.
    fn ready(&self, control: &impl IsA<gtk::Widget>) -> bool {
        let w = control.as_ref();
        if !self.active.get()
            || !w.is_mapped()
            || !w.is_sensitive()
            || !w.is_ancestor(&self.body)
            || self.child.borrow().is_some()
        {
            return false;
        }
        match &self.shell {
            Some(shell) => shell
                .upgrade()
                .is_some_and(|shell| shell.sensitive_action(w)),
            // Only isolated guest test windows are outside the shell.
            None => cfg!(test),
        }
    }

    fn wipe(&self) {
        // Empty detached text buffers as well. A delayed paste or externally
        // held widget must not resurrect a report after a lock.
        fn clear(item: &gtk::Widget) {
            if item.widget_name() == "support-image" {
                if let Some(image) = item.downcast_ref::<gtk::Image>() {
                    image.clear();
                }
            } else if matches!(
                item.widget_name().as_str(),
                "support-description" | "support-review"
            ) {
                if let Some(buffer) = item
                    .downcast_ref::<gtk::TextView>()
                    .and_then(|v| v.buffer())
                {
                    buffer.set_text("");
                }
            } else if item.widget_name() == "support-process" {
                if let Some(entry) = item.downcast_ref::<gtk::Entry>() {
                    entry.set_text("");
                }
            }
            if let Some(parent) = item.downcast_ref::<gtk::Container>() {
                for child in parent.children() {
                    clear(&child);
                }
            }
        }
        self.png.take();
        clear(self.body.upcast_ref());
    }

    fn pending(&self) -> Arc<AtomicBool> {
        let token = Arc::new(AtomicBool::new(false));
        if let Some(old) = self.pending.replace(Some(token.clone())) {
            old.store(true, Ordering::Release);
        }
        token
    }

    fn finish(&self, token: &Arc<AtomicBool>) -> bool {
        if !self.active.get()
            || token.load(Ordering::Acquire)
            || !self
                .pending
                .borrow()
                .as_ref()
                .is_some_and(|old| Arc::ptr_eq(old, token))
        {
            return false;
        }
        self.pending.take();
        true
    }

    fn cancel(&self) {
        self.active.set(false);
        self.wipe();
        if let Some(cancel) = self.pending.take() {
            cancel.store(true, Ordering::Release);
        }
        if let Some(token) = self.decoding.take() {
            token.stop();
        }
        if let Some(child) = self.child.take() {
            // SAFETY: we just invalidated the attachment callback. This
            // transient can never veto a privacy revocation via a dialog.
            // Retire once, outside of its own destroy handler.
            unsafe {
                child.destroy();
            }
        }
    }

    fn reset(self: &Rc<Self>) {
        self.cancel();
        for w in self.body.children() {
            self.body.remove(&w);
        }
        self.active.set(true);
        self.choose();
        self.body.show_all();
    }
}
