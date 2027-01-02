//! A small notification server for Aster logins and private nested sessions.
//! The Plasma preview never opens a bus connection or takes a service name.
//! Keep history in memory and connect the shell through plain-text callbacks.

mod bus;
pub(crate) use bus::private_address;
#[cfg(test)]
mod integration;
mod model;

use crate::{locale::tr, ui};
use gtk::prelude::*;
use model::{Closed, Inbox, Notice};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::{Rc, Weak},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Status {
    Inactive,
    Starting,
    Ready,
    Occupied,
    Unavailable,
}

type Badge = Box<dyn Fn(usize)>;
type Toast = Box<dyn Fn(&str, &str, u32)>;

pub(crate) struct Notifications {
    status: Cell<Status>,
    server: RefCell<Option<bus::Server>>,
    inbox: RefCell<Inbox>,
    silent: Cell<bool>,
    gaming: Cell<bool>,
    presenting: Cell<bool>,
    badge: RefCell<Option<Badge>>,
    last_count: Cell<usize>,
    toast: RefCell<Option<Toast>>,
    shown: Cell<Option<u32>>,
    pending: Cell<Option<u32>>,
    timer: RefCell<Option<glib::SourceId>>,
    queued: Cell<bool>,
    view: RefCell<Weak<View>>,
}

impl Drop for Notifications {
    fn drop(&mut self) {
        if let Some(timer) = self.timer.take() {
            timer.remove();
        }
    }
}

impl Notifications {
    pub fn new(nested: bool) -> Rc<Self> {
        Self::start(super::private_address(nested))
    }

    fn start(address: Option<String>) -> Rc<Self> {
        let service = Rc::new(Self {
            status: Cell::new(Status::Inactive),
            server: RefCell::default(),
            inbox: RefCell::default(),
            silent: Cell::new(false),
            gaming: Cell::default(),
            presenting: Cell::default(),
            badge: RefCell::default(),
            last_count: Cell::new(0),
            toast: RefCell::default(),
            shown: Cell::new(None),
            pending: Cell::new(None),
            timer: RefCell::default(),
            queued: Cell::new(false),
            view: RefCell::default(),
        });
        if let Some(address) = address {
            service.status.set(Status::Starting);
            let weak = Rc::downgrade(&service);
            glib::spawn_future_local(async move {
                let result = bus::listen(&address, weak.clone()).await;
                let Some(service) = weak.upgrade() else {
                    return;
                };
                match result {
                    Ok(server) => {
                        service.server.replace(Some(server));
                        service.status.set(Status::Ready);
                    }
                    Err(status) => service.status.set(status),
                }
                service.refresh();
            });
        }
        service
    }

    /// The badge is an unread count. Opening the center marks every item
    /// read, including arrivals displayed while the center is open.
    pub fn connect_count(&self, callback: impl Fn(usize) + 'static) {
        let count = self.inbox.borrow().unread();
        self.last_count.set(count);
        callback(count);
        self.badge.replace(Some(Box::new(callback)));
    }

    /// Empty strings and a zero timeout mean dismiss the current banner.
    /// All other calls carry plain text and a positive duration in ms.
    pub fn connect_toast(&self, callback: impl Fn(&str, &str, u32) + 'static) {
        self.toast.replace(Some(Box::new(callback)));
    }

    pub(crate) fn silent(&self) -> bool {
        self.silent.get()
    }

    // Keep Do Not Disturb independently editable while Gaming Mode is
    // active. Leaving a game must respect changes made during the game.
    fn quiet(&self) -> bool {
        self.silent.get() || self.gaming.get() || self.presenting.get()
    }

    /// Invalidate the pending delivery as well as the current banner, so
    /// rapidly starting and ending a presentation cannot replay a message.
    pub(crate) fn set_presenting(&self, enabled: bool) {
        if self.presenting.replace(enabled) != enabled && enabled {
            self.hide_banner();
        }
    }

    pub(crate) fn set_gaming(self: &Rc<Self>, enabled: bool) {
        if self.gaming.replace(enabled) != enabled {
            if enabled {
                self.hide_banner();
            }
            self.refresh();
        }
    }

    /// A reviewed request and the inbox checkbox change the same session
    /// state. Refreshing the checkbox must not queue another render.
    pub(crate) fn set_silent(self: &Rc<Self>, enabled: bool) {
        if self.silent.replace(enabled) == enabled {
            return;
        }
        if enabled {
            self.hide_banner();
        }
        self.refresh();
    }

    /// Aster reminders go straight to this session's inbox, even in the
    /// Plasma preview. No title, time or note is published on the host bus.
    /// Multiple simultaneous alarms produce just one audible signal.
    pub(crate) fn calendar(self: &Rc<Self>, heading: &str, title: &str, sound: bool) {
        self.receive(
            "",
            0,
            Notice {
                app: crate::locale::tr("Calendar").into(),
                heading: heading.to_owned(),
                body: format!(
                    "{title} · {}",
                    crate::locale::tr("Open the clock to snooze or dismiss.")
                ),
                transient: false,
                urgency: 1,
                requested: 8000,
            },
        );
        if sound && !self.quiet() {
            alarm_sound();
        }
    }

    /// Lumen reports outcomes without any file, URL or directory names.
    /// Use the same inbox and Do Not Disturb controls as other local notices.
    pub(crate) fn transfer(self: &Rc<Self>, success: bool) {
        use crate::locale::tr;
        self.receive(
            "",
            0,
            Notice {
                app: "Lumen".to_owned(),
                heading: tr(if success {
                    "Transfer complete"
                } else {
                    "Transfer needs attention"
                })
                .to_owned(),
                body: tr("Open Transfer Manager with Super+Shift+J.").to_owned(),
                transient: false,
                urgency: 1,
                requested: 4500,
            },
        );
    }

    fn open_view(&self) -> Option<Rc<View>> {
        self.view
            .borrow()
            .upgrade()
            .filter(|view| view.rows.is_mapped())
    }

    fn receive(self: &Rc<Self>, sender: &str, replacement: u32, notice: Notice) -> Option<u32> {
        let unread = self.open_view().is_none();
        let (id, evicted) =
            self.inbox
                .borrow_mut()
                .receive(sender, replacement, notice, unread, Instant::now())?;
        if unread && !self.quiet() {
            self.pending.set(Some(id));
        }
        self.changed(evicted);
        Some(id)
    }

    fn withdraw(self: &Rc<Self>, sender: &str, id: u32) -> Option<()> {
        let closed = self.inbox.borrow_mut().withdraw(sender, id)?;
        self.changed([closed]);
        Some(())
    }

    fn dismiss(self: &Rc<Self>, id: Option<u32>) {
        let closed = self.inbox.borrow_mut().dismiss(id);
        self.changed(closed);
    }

    fn hide_banner(&self) {
        self.pending.set(None);
        if self.shown.take().is_some() {
            if let Some(toast) = self.toast.borrow().as_ref() {
                toast("", "", 0);
            }
        }
    }

    fn changed(self: &Rc<Self>, closed: impl IntoIterator<Item = Closed>) {
        for closed in closed {
            if self.pending.get() == Some(closed.id) {
                self.pending.set(None);
            }
            if self.shown.get() == Some(closed.id) {
                self.shown.set(None);
                if let Some(toast) = self.toast.borrow().as_ref() {
                    toast("", "", 0);
                }
            }
            // Locally created calendar notices have no D-Bus sender.
            if !closed.sender.is_empty() {
                if let Some(server) = self.server.borrow().as_ref() {
                    server.closed(closed);
                }
            }
        }
        // A single one-shot timer follows the earliest active deadline.
        // A replacement can lengthen a timeout or remove it entirely.
        if let Some(timer) = self.timer.take() {
            timer.remove();
        }
        let next = self
            .inbox
            .borrow()
            .entries
            .iter()
            .filter_map(|e| e.expires)
            .min();
        if let Some(next) = next {
            let delay = next
                .saturating_duration_since(Instant::now())
                .max(Duration::from_millis(1));
            let timer = glib::timeout_add_local_once(
                delay,
                glib::clone!(@weak self as service => move || {
                    service.timer.take();
                    let closed = service.inbox.borrow_mut().expire(Instant::now());
                    service.changed(closed);
                }),
            );
            self.timer.replace(Some(timer));
        }
        self.refresh();
    }

    /// Coalesce a burst of progress updates before touching GTK. No markup,
    /// links, images or client actions reach either the banner or the inbox.
    fn refresh(self: &Rc<Self>) {
        if self.queued.replace(true) {
            return;
        }
        glib::idle_add_local_once(glib::clone!(@weak self as service => move || {
            service.queued.set(false);
            if let Some(view) = service.open_view() {
                view.render();
            }
            let count = service.inbox.borrow().unread();
            if service.last_count.replace(count) != count {
                if let Some(badge) = service.badge.borrow().as_ref() {
                    badge(count);
                }
            }
            let Some(id) = service.pending.take() else { return };
            if service.quiet() || service.open_view().is_some() { return; }
            // End the inbox borrow before calling the shell. A banner
            // callback may open the center and mark its contents read.
            let hook = service.toast.borrow();
            if let Some(toast) = hook.as_ref() {
                let banner = service.inbox.borrow().entries.iter()
                    .find(|entry| entry.id == id && entry.active).map(|entry| entry.banner());
                if let Some((heading, body, ms)) = banner {
                    service.shown.set(Some(id));
                    toast(&heading, &body, ms);
                }
            }
        }));
    }

    /// A populated inbox enables Clear All, the first button in layout
    /// order. Opening it from the keyboard should land on a safe action.
    pub(crate) fn focus_close(&self) {
        if let Some(close) = self
            .view
            .borrow()
            .upgrade()
            .and_then(|view| view.close.clone())
        {
            if close.is_mapped() {
                close.grab_focus();
            }
        }
    }

    pub fn center(self: &Rc<Self>, close: Option<&gtk::Button>) -> gtk::Widget {
        let root = ui::vbox(11);
        root.set_width_request(432);
        root.set_vexpand(true);
        root.style_context().add_class("notifications");
        let head = ui::hbox(9);
        head.add(&ui::icon("preferences-system-notifications-symbolic", 20));
        head.pack_start(
            &ui::label(crate::locale::tr("Notifications"), "title"),
            true,
            true,
            0,
        );
        let clear = ui::button(tr("Clear All"), "secondary");
        clear.set_widget_name("notification-clear");
        clear.connect_clicked(glib::clone!(@weak self as service => move |button| {
            if button.is_mapped() { service.dismiss(None); }
        }));
        head.add(&clear);
        if let Some(close) = close {
            head.add(close);
        }
        root.add(&head);

        let silent = gtk::CheckButton::with_label(tr("Do Not Disturb"));
        silent.set_widget_name("notification-dnd");
        silent.set_active(self.silent.get());
        silent.connect_toggled(glib::clone!(@weak self as service => move |check| {
            service.set_silent(check.is_active());
        }));
        root.add(&silent);
        let hint = ui::paragraph("", "caption");
        root.add(&hint);
        let rows = ui::vbox(8);
        let scroll = ui::scroll(&rows);
        scroll.set_widget_name("notification-history");
        if close.is_some() {
            // A short inbox should occupy only the space its rows use.
            // Bound natural growth for long bodies and full histories.
            // A smaller host may allocate less and scroll the rows.
            scroll.set_min_content_height(72);
            scroll.set_max_content_height(392);
            scroll.set_propagate_natural_height(true);
        } else {
            scroll.set_min_content_height(215);
        }
        root.pack_start(&scroll, true, true, 0);

        let view = Rc::new(View {
            service: self.clone(),
            close: close.cloned(),
            clear,
            silent,
            hint,
            rows,
            rendered: Cell::new(None),
            items: RefCell::default(),
        });
        self.view.replace(Rc::downgrade(&view));
        root.connect_map(move |_| {
            view.service.inbox.borrow_mut().seen();
            view.service.hide_banner();
            view.render();
            view.service.refresh();
        });
        root.upcast()
    }
}

/// Reuse the desktop's alarm sound and audio preferences. Pass only a
/// fixed sound ID to a fixed executable, never user data or a shell script.
/// Tests simulate clock advances and must never ring the user's speakers.
#[cfg(not(test))]
fn alarm_sound() {
    let flags = gio::SubprocessFlags::STDOUT_SILENCE | gio::SubprocessFlags::STDERR_SILENCE;
    let process = gio::Subprocess::newv(
        &[
            "/usr/bin/canberra-gtk-play".as_ref(),
            "-i".as_ref(),
            "alarm-clock-elapsed".as_ref(),
        ],
        flags,
    );
    if process.is_err() {
        if let Some(display) = gdk::Display::default() {
            display.beep();
        }
    }
}

#[cfg(test)]
fn alarm_sound() {}

struct View {
    service: Rc<Notifications>,
    close: Option<gtk::Button>,
    clear: gtk::Button,
    silent: gtk::CheckButton,
    hint: gtk::Label,
    rows: gtk::Box,
    rendered: Cell<Option<u64>>,
    items: RefCell<HashMap<u32, Rendered>>,
}

struct Rendered {
    version: u64,
    item: gtk::Box,
    dismiss: gtk::Button,
}

impl View {
    fn render(&self) {
        let state = self.service.status.get();
        self.silent.set_active(self.service.silent.get());
        self.hint.set_text(tr(match state {
            _ if self.service.gaming.get() => "Gaming Mode pauses banners and calendar sounds. Your Do Not Disturb choice still applies after the game.",
            _ if self.service.silent.get() => "Banners and calendar sounds are paused. New messages still appear here.",
            Status::Inactive => "Calendar reminders appear here. Plasma handles other application notifications in this preview.",
            Status::Starting => "Connecting to the private session…",
            Status::Occupied => "Another service handles this session’s notifications.",
            Status::Unavailable => "Calendar reminders are available. The app notification service is offline.",

            Status::Ready => "Up to 32 recent messages, kept only for this session.",
        }));
        // DND and ordinary expiry change no visible row. Keep text
        // selection and scroll position intact in those cases.
        let inbox = self.service.inbox.borrow();
        if self.rendered.replace(Some(inbox.revision)) == Some(inbox.revision) {
            return;
        }
        // A progress update must not rebuild 31 unrelated notifications.
        // Unchanged rows stay in the same relative order and keep their
        // keyboard focus and text selection. A replacement gets a new
        // version even though its public ID stays the same.
        let mut items = self.items.borrow_mut();
        let mut refocus = None;
        items.retain(|id, row| {
            let keep = inbox
                .entries
                .iter()
                .any(|e| e.id == *id && e.version == row.version);
            if !keep {
                if row.item.focus_child().is_some() {
                    refocus = Some(*id);
                }
                self.rows.remove(&row.item);
            }
            keep
        });
        if items.is_empty() {
            // The empty-state illustration has no associated notification.
            for child in self.rows.children() {
                self.rows.remove(&child);
            }
        }
        let clearing = self.clear.is_focus() && inbox.entries.is_empty();
        self.clear.set_sensitive(!inbox.entries.is_empty());
        if clearing {
            if let Some(close) = &self.close {
                close.grab_focus();
            } else {
                self.silent.grab_focus();
            }
        }
        if inbox.entries.is_empty() {
            let empty = ui::vbox(10);
            empty.set_valign(gtk::Align::Center);
            empty.set_halign(gtk::Align::Center);
            empty.add(&ui::icon("notifications-disabled-symbolic", 26));
            empty.add(&ui::label(tr("No Notifications"), "muted"));
            self.rows.pack_start(&empty, true, true, 0);
            empty.show_all();
        }
        for (position, entry) in inbox.entries.iter().enumerate() {
            let std::collections::hash_map::Entry::Vacant(slot) = items.entry(entry.id) else {
                continue;
            };
            let item = ui::vbox(4);
            item.style_context().add_class("notification-item");
            if entry.notice.urgency == 2 {
                item.style_context().add_class("urgent");
            }
            let line = ui::hbox(8);
            line.pack_start(
                &ui::short(&entry.notice.app, "notification-header", 36),
                true,
                true,
                0,
            );
            if let Some(when) = &entry.received {
                line.add(&ui::label(&crate::locale::timestamp(when), "caption"));
            }
            let dismiss = ui::icon_button("window-close-symbolic", tr("Dismiss Notification"));
            if let Some(accessible) = dismiss.accessible() {
                accessible
                    .set_description(&format!("{} · {}", entry.notice.app, entry.notice.heading));
            }
            let id = entry.id;
            dismiss.set_widget_name(&format!("notification-dismiss-{id}"));
            dismiss.connect_clicked(
                glib::clone!(@weak self.service as service => move |button| {
                    if button.is_mapped() { service.dismiss(Some(id)); }
                }),
            );
            line.add(&dismiss);
            item.add(&line);
            item.add(&ui::paragraph(
                &entry.notice.heading,
                "notification-heading",
            ));
            if !entry.notice.body.is_empty() {
                let body = ui::paragraph(&entry.notice.body, "notification-body");
                body.set_selectable(true);
                item.add(&body);
            }
            self.rows.add(&item);
            self.rows.reorder_child(&item, position as i32);
            item.show_all();
            slot.insert(Rendered {
                version: entry.version,
                item,
                dismiss,
            });
        }
        if let Some(id) = refocus {
            if let Some(row) = items.get(&id) {
                row.dismiss.grab_focus();
            } else {
                // The selected notification went away. Avoid landing
                // on another message's dismiss button or Clear all.
                self.silent.grab_focus();
            }
        }
    }
}
