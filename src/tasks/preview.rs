//! In a standalone preview, the host compositor owns application windows.
//! Observe only launches initiated here and our own Lumen service. Never
//! enumerate host windows, inspect command lines or pass process handles
//! to the window switcher, workspace assignments or agent tools.
//!
//! An application can accept a launch in another instance. A short-lived
//! launcher is not evidence of a running window. Keep a few such shortcuts
//! without a running indicator, in memory for this preview only.

use super::{button::Focus, model::Item, Tasks};
use glib::{ControlFlow, IOCondition, SourceId};
use gtk::prelude::*;
use std::{
    cell::{Cell, RefCell},
    os::fd::{AsRawFd, FromRawFd, OwnedFd},
    rc::{Rc, Weak},
    time::{Duration, Instant},
};

pub(super) const LUMEN: &str = "io.asterdesktop.Lumen.desktop";
const RECENT_LIMIT: usize = 3;
const HANDOFF_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Status {
    Running,
    Recent,
}

/// A pidfd belongs to one process even if the numeric PID is later reused.
/// GLib owns child reaping, so do not waitpid(), signal or poll the process.
struct Process {
    fd: OwnedFd,
    source: Option<SourceId>,
    opened: Instant,
}

impl Drop for Process {
    fn drop(&mut self) {
        // Unregister the watch before OwnedFd closes, including on opt-out.
        if let Some(source) = self.source.take() {
            source.remove();
        }
    }
}

struct Entry {
    id: String,
    processes: Vec<Process>,
    // A project can activate 12 services in one main-loop turn. Do not
    // evict their shortcuts before the ownership replies have arrived.
    checking: bool,
    service: Option<gio::DBusProxy>,
}

impl Entry {
    fn status(&self) -> Status {
        if !self.processes.is_empty() || self.service.is_some() {
            Status::Running
        } else {
            Status::Recent
        }
    }

    fn recent(&self) -> bool {
        !self.checking && self.status() == Status::Recent
    }
}

pub(super) struct Launches {
    strip: Weak<Tasks>,
    entries: RefCell<Vec<Entry>>,
    // Keep a passive watch for the built-in file manager, including when
    // Open Bin routes to an already running Lumen process over GApplication.
    lumen: RefCell<Option<(gio::DBusProxy, gio::SignalSubscriptionId)>>,
    queued: Cell<bool>,
}

impl Drop for Launches {
    fn drop(&mut self) {
        if let Some((lumen, listener)) = self.lumen.take() {
            lumen.connection().signal_unsubscribe(listener);
        }
    }
}

impl Tasks {
    pub(crate) fn preview_apps(self: &Rc<Self>, enabled: bool) {
        if self.preview.borrow().is_some() == enabled {
            return;
        }
        if !enabled {
            self.launcher.on_launch(None);
            self.preview.take();
            self.render();
            return;
        }
        let state = Rc::new(Launches {
            strip: self.owner.clone(),
            entries: RefCell::default(),
            lumen: RefCell::default(),
            queued: Cell::new(false),
        });
        self.launcher
            .on_launch(Some(Rc::new(glib::clone!(@weak state => move |id, pid| {
                state.launched(id, pid);
            }))));
        state.watch_service(LUMEN);
        self.preview.replace(Some(state));
    }
}

impl Launches {
    pub(super) fn is_empty(&self) -> bool {
        self.entries.borrow().is_empty()
    }

    pub(super) fn append(&self, items: &mut Vec<Item>) {
        for entry in self.entries.borrow().iter() {
            if let Some(pin) = items
                .iter_mut()
                .find(|p| p.desktop_id.as_ref() == Some(&entry.id))
            {
                pin.preview = Some(entry.status());
            } else {
                items.push(Item {
                    desktop_id: Some(entry.id.clone()),
                    pinned_slot: false,
                    windows: Vec::new(),
                    preview: Some(entry.status()),
                });
            }
        }
    }

    /// Coalesce project launch batches and finish the original click before
    /// GTK replaces buttons. Idle callbacks hold no strong view references.
    fn changed(self: &Rc<Self>, reveal: Option<&str>) {
        if let (Some(strip), Some(id)) = (self.strip.upgrade(), reveal) {
            strip.reveal.replace(Some(Focus::App(id.to_owned())));
        }
        if !self.queued.replace(true) {
            glib::idle_add_local_once(glib::clone!(@weak self as state => move || {
                state.queued.set(false);
                if let Some(strip) = state.strip.upgrade() {
                    strip.render();
                }
            }));
        }
    }

    pub(super) fn dismiss(self: &Rc<Self>, id: &str) {
        self.entries.borrow_mut().retain(|e| e.id != id);
        self.changed(None);
    }

    fn launched(self: &Rc<Self>, id: &str, pid: i32) {
        if id == LUMEN {
            // Lumen's short-lived second invocation only forwards a path.
            return;
        }
        let process = self.watch_process(id, pid);
        let mut entries = self.entries.borrow_mut();
        let index = entries.iter().position(|e| e.id == id);
        let mut entry = index.map(|i| entries.remove(i)).unwrap_or_else(|| Entry {
            id: id.to_owned(),
            processes: Vec::new(),
            checking: false,
            service: None,
        });
        let running = entry.status() == Status::Running;
        if let Some(process) = process {
            entry.processes.push(process);
        } else if pid == 0 && entry.service.is_none() && !entry.checking {
            // D-Bus activation reports zero when there was no direct spawn.
            entry.checking = self.watch_service(id);
        }
        // Keep running apps stationary. Reopening an old shortcut promotes
        // it to the newest slot even if this invocation exits immediately.
        let at = index.filter(|_| running).unwrap_or(entries.len());
        entries.insert(at, entry);
        trim_recent(&mut entries);
        drop(entries);
        if running {
            // A second process adds no new surface in preview mode. Keeping
            // the same GTK button also preserves keyboard and drag state.
            if let Some(strip) = self.strip.upgrade() {
                strip.reveal.replace(Some(Focus::App(id.into())));
                strip.content.queue_allocate();
            }
        } else {
            self.changed(Some(id));
        }
    }

    fn watch_process(self: &Rc<Self>, id: &str, pid: i32) -> Option<Process> {
        if pid <= 0 {
            return None;
        }
        // SAFETY: pidfd_open takes two integers. On success this call
        // returns a fresh, close-on-exec descriptor owned by this watcher.
        let raw = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0u32) };
        if raw < 0 {
            return None;
        }
        let fd = unsafe { OwnedFd::from_raw_fd(raw as i32) };
        let id = id.to_owned();
        let weak = Rc::downgrade(self);
        let source = glib::source::unix_fd_add_local(
            fd.as_raw_fd(),
            IOCondition::IN | IOCondition::ERR | IOCondition::HUP,
            move |raw, _| {
                if let Some(state) = weak.upgrade() {
                    state.exited(&id, raw);
                }
                ControlFlow::Break
            },
        );
        Some(Process {
            fd,
            source: Some(source),
            opened: Instant::now(),
        })
    }

    fn exited(self: &Rc<Self>, id: &str, raw: i32) {
        let mut entries = self.entries.borrow_mut();
        let Some(index) = entries.iter().position(|e| e.id == id) else {
            return;
        };
        let entry = &mut entries[index];
        let Some(pos) = entry.processes.iter().position(|p| p.fd.as_raw_fd() == raw) else {
            return;
        };
        let mut process = entry.processes.swap_remove(pos);
        process.source.take(); // This callback itself returns ControlFlow::Break.
        if entry.status() == Status::Running {
            return; // A second browser invocation left the original running.
        }
        if process.opened.elapsed() >= HANDOFF_INTERVAL && !entry.checking {
            entries.remove(index);
        } else {
            trim_recent(&mut entries);
        }
        drop(entries);
        self.changed(None);
    }

    fn watch_service(self: &Rc<Self>, id: &str) -> bool {
        let Some(name) = id
            .strip_suffix(".desktop")
            .filter(|n| gio::Application::id_is_valid(n))
        else {
            return false;
        };
        // Observe name ownership only. Never start the service, call a
        // method on it or request its properties to check whether it exists.
        let watch = gio::DBusProxy::for_bus_future(
            gio::BusType::Session,
            gio::DBusProxyFlags::DO_NOT_AUTO_START
                | gio::DBusProxyFlags::DO_NOT_LOAD_PROPERTIES
                | gio::DBusProxyFlags::DO_NOT_CONNECT_SIGNALS,
            None,
            name,
            "/",
            "org.freedesktop.Application",
        );
        let weak = Rc::downgrade(self);
        let id = id.to_owned();
        glib::MainContext::default().spawn_local(async move {
            let result = watch.await;
            let Some(state) = weak.upgrade() else { return };
            if id != LUMEN {
                let mut entries = state.entries.borrow_mut();
                let Some(entry) = entries.iter_mut().find(|e| e.id == id && e.checking) else {
                    return;
                };
                entry.checking = false;
                if !result
                    .as_ref()
                    .is_ok_and(|proxy| proxy.name_owner().is_some())
                {
                    if trim_recent(&mut entries) {
                        state.changed(None);
                    }
                    return;
                }
            }
            let Ok(proxy) = result else { return };
            if id == LUMEN {
                state.listen_to_lumen(&proxy);
            }
            proxy.connect_notify_local(
                Some("g-name-owner"),
                glib::clone!(@weak state, @strong id => move |proxy, _| {
                    state.owner_changed(&id, proxy);
                }),
            );
            state.owner_changed(&id, &proxy);
        });
        true
    }

    fn listen_to_lumen(self: &Rc<Self>, proxy: &gio::DBusProxy) {
        use crate::lumen::{APP_ID, APP_PATH, HANDLER_LAUNCHED};
        // NO_MATCH_RULE receives only the message addressed to our process.
        // Check the current unique owner and catalog before accepting a
        // shortcut. A reported ID never becomes a command or file path.
        let listener = proxy.connection().signal_subscribe(
            None,
            Some(APP_ID),
            Some(HANDLER_LAUNCHED),
            Some(APP_PATH),
            None,
            gio::DBusSignalFlags::NO_MATCH_RULE,
            glib::clone!(@weak self as state, @weak proxy => move |_, sender, _, _, _, data| {
                if proxy.name_owner().as_deref() != Some(sender) {
                    return;
                }
                let Some((id, pid)) = data.get::<(String, i32)>() else { return };
                if pid >= 0 && state.strip.upgrade().is_some_and(|strip| {
                    strip.launcher.apps().iter().any(|app| app.id == id)
                }) {
                    state.launched(&id, pid);
                }
            }),
        );
        self.lumen.replace(Some((proxy.clone(), listener)));
    }

    fn owner_changed(self: &Rc<Self>, id: &str, proxy: &gio::DBusProxy) {
        let mut entries = self.entries.borrow_mut();
        let index = entries.iter().position(|e| e.id == id);
        let running = proxy.name_owner().is_some();
        match (index, running) {
            (None, true) if id == LUMEN => entries.push(Entry {
                id: id.into(),
                processes: Vec::new(),
                checking: false,
                service: Some(proxy.clone()),
            }),
            (Some(i), true) => entries[i].service = Some(proxy.clone()),
            (Some(i), false) if entries[i].service.as_ref() == Some(proxy) => {
                entries[i].service = None;
                if entries[i].processes.is_empty() {
                    entries.remove(i);
                }
            }
            _ => return,
        }
        drop(entries);
        // A delayed service reply must not scroll back past a newer launch.
        self.changed((running && id == LUMEN).then_some(id));
    }
}

fn trim_recent(entries: &mut Vec<Entry>) -> bool {
    let mut count = entries.iter().filter(|e| e.recent()).count();
    if count <= RECENT_LIMIT {
        return false;
    }
    entries.retain(|e| {
        if count > RECENT_LIMIT && e.recent() {
            count -= 1;
            return false;
        }
        true
    });
    true
}
