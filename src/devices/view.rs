//! One short-lived controller per Settings page. An unmap cancels pending
//! discovery, drops the device list and invalidates old confirmation rows.
use super::{bluetooth, model::*, network};
use crate::{shell::Shell, ui};
use gio::prelude::*;
use glib::clone;
use gtk::prelude::*;
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
    time::Duration,
};

struct View {
    shell: Weak<Shell>,
    screen: Screen,
    content: gtk::Box,
    refresh: gtk::Button,
    hide: gtk::Button,
    spinner: gtk::Spinner,
    notice: gtk::Label,
    seq: Cell<u64>,
    running: RefCell<Option<gio::Cancellable>>,
    session: RefCell<Session>,
    pending: glib::WeakRef<gtk::Box>,
}

pub(super) fn page(shell: &Rc<Shell>, screen: Screen, caption: &str) -> gtk::Widget {
    with_session(Rc::downgrade(shell), screen, caption, Session::default())
}

pub(super) fn with_session(
    shell: Weak<Shell>,
    screen: Screen,
    caption: &str,
    session: Session,
) -> gtk::Widget {
    let body = ui::vbox(14);
    body.style_context().add_class("devices");
    let header = ui::hbox(14);
    let summary = ui::vbox(5);
    summary.add(&ui::paragraph(caption, "pref-help"));
    let status = ui::hbox(7);
    let spinner = gtk::Spinner::new();
    spinner.set_widget_name("devices-busy");
    spinner.set_no_show_all(true);
    status.add(&spinner);
    let notice = ui::paragraph("Reading devices…", "device-status");
    notice.set_widget_name("devices-status");
    status.pack_start(&notice, true, true, 0);
    summary.add(&status);
    header.pack_start(&summary, true, true, 0);
    let hide = ui::button("Hide nearby", "secondary");
    hide.set_widget_name("devices-hide-nearby");
    hide.set_valign(gtk::Align::Start);
    hide.set_no_show_all(true);
    header.add(&hide);
    let refresh = ui::button("Refresh", "secondary");
    let icon = ui::icon("view-refresh-symbolic", 16);
    icon.set_margin_end(6);
    refresh.set_image(Some(&icon));
    refresh.set_always_show_image(true);
    refresh.set_valign(gtk::Align::Start);
    refresh.set_widget_name("devices-refresh");
    header.add(&refresh);
    body.add(&header);
    let content = ui::vbox(14);
    body.add(&content);

    let view = Rc::new(View {
        shell,
        screen,
        content,
        refresh,
        hide,
        spinner,
        notice,
        seq: Cell::default(),
        running: RefCell::default(),
        session: RefCell::new(session),
        pending: glib::WeakRef::new(),
    });
    view.refresh
        .connect_clicked(clone!(@weak view => move |button| {
            if button.is_mapped() && button.is_sensitive() { view.request(None); }
        }));
    view.hide
        .connect_clicked(clone!(@weak view => move |button| {
            if !button.is_mapped() || !button.is_sensitive() { return; }
            // Forget the opt-in list, then read ordinary paired or connected
            // devices. Never stop a scan or remove a pairing owned by another app.
            view.forget_nearby();
            view.request(None);
        }));
    body.connect_map(clone!(@strong view => move |_| view.request(None)));
    body.connect_unmap(move |_| {
        if let Some(shell) = view.shell.upgrade() {
            shell.end_device_change();
        }
        view.seq.set(view.seq.get().wrapping_add(1));
        if let Some(job) = view.running.take() {
            job.cancel();
        }
        view.spinner.stop();
        // A remap gets a new authoritative snapshot. Nearby names and
        // unconfirmed selections never persist across a minimized page.
        view.forget_nearby();
    });
    body.upcast()
}

impl View {
    fn forget_nearby(&self) {
        self.session.borrow_mut().scanned = None;
        // A fresh snapshot may wait on a slow service. Remove names and
        // unconfirmed actions now, while the user is still handling Hide.
        self.clear();
        self.hide.hide();
    }

    fn clear(&self) {
        self.pending.set(None);
        for child in self.content.children() {
            self.content.remove(&child);
        }
    }

    fn status(&self, text: &str, warning: bool) {
        self.notice.set_text(text);
        let css = self.notice.style_context();
        if warning {
            css.add_class("warning");
        } else {
            css.remove_class("warning");
        }
    }

    fn request(self: &Rc<Self>, action: Option<Action>) {
        if self.running.borrow().is_some() {
            return;
        }
        // Remember only whether this page held keyboard focus. Never take
        // it away from search or another page after an asynchronous read.
        let window = self
            .content
            .toplevel()
            .and_then(|w| w.downcast::<gtk::Window>().ok());
        let owned_focus = window
            .as_ref()
            .and_then(|w| w.focused_widget())
            .is_some_and(|w| {
                w.is_ancestor(&self.content) || self.hide.is_focus() || self.refresh.is_focus()
            });
        if let Some(previous) = self.pending.upgrade() {
            previous.hide();
        }
        self.pending.set(None);
        let caption = match action.as_ref() {
            None => "Reading devices…",
            Some(Action::Network(network::Command::Join(..))) => {
                "Connecting… Check for a network or authorization prompt."
            }
            Some(Action::Network(network::Command::Scan(_))) => {
                "Scanning for nearby Wi-Fi networks…"
            }
            Some(Action::Bluetooth(bluetooth::Command::Scan(_))) => {
                "Scanning for Bluetooth devices for five seconds…"
            }
            Some(Action::Bluetooth(bluetooth::Command::Peer(peer))) => peer.progress(),
            Some(Action::Network(network::Command::Wireless(false)))
            | Some(Action::Bluetooth(bluetooth::Command::Power(_, false))) => {
                self.forget_nearby();
                "Requesting change…"
            }
            _ => "Requesting change…",
        };
        // Only system-bus changes can involve a separate authorization
        // agent. A local mixer command must never yield to a new window.
        let may_prompt = !matches!(
            action.as_ref(),
            None | Some(Action::Audio(_))
                | Some(Action::Network(network::Command::Scan(_)))
                | Some(Action::Bluetooth(bluetooth::Command::Scan(_)))
        );
        if may_prompt {
            if let Some(shell) = self.shell.upgrade() {
                shell.begin_device_change();
            }
        }
        self.status(caption, false);
        self.spinner.show();
        self.spinner.start();
        if action.is_some() {
            reveal(&self.notice);
        }
        self.content.set_sensitive(false);
        self.refresh.set_sensitive(false);
        self.hide.set_sensitive(false);
        let cancel = gio::Cancellable::new();
        self.running.replace(Some(cancel.clone()));
        let seq = self.seq.get().wrapping_add(1);
        self.seq.set(seq);
        let job = Job::new(cancel.clone(), self.session.borrow().clone());
        let screen = self.screen;
        let weak = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            // The per-method timeouts start once D-Bus connects. Also bound
            // connection setup if the system bus is temporarily unavailable.
            let guard =
                glib::timeout_add_local_once(Duration::from_secs(50), move || cancel.cancel());
            let result = gio::spawn_blocking(move || job.run(screen, action)).await;
            // Removing a source which already fired produces a GLib warning.
            if glib::MainContext::default()
                .find_source_by_id(&guard)
                .is_some()
            {
                guard.remove();
            }
            let Some(view) = weak.upgrade().filter(|view| view.seq.get() == seq) else {
                return;
            };
            if may_prompt {
                if let Some(shell) = view.shell.upgrade() {
                    shell
                        .device_reply(result.as_ref().is_ok_and(|reply| reply.awaiting_activation));
                }
            }
            view.running.take();
            view.spinner.stop();
            view.spinner.hide();
            view.clear();
            view.content.set_sensitive(true);
            view.refresh.set_sensitive(true);
            view.hide.set_sensitive(true);
            // A rebuilt list may have reordered or lost the old device.
            // Give keyboard users a stable, non-mutating place to resume.
            if owned_focus
                && view.refresh.is_mapped()
                && view
                    .refresh
                    .toplevel()
                    .and_then(|w| w.downcast::<gtk::Window>().ok())
                    .is_some_and(|w| w.focused_widget().is_none())
            {
                view.refresh.grab_focus();
            }
            let Ok(reply) = result else {
                view.forget_nearby();
                view.status("Could not read devices. Try Refresh.", true);
                return;
            };
            view.hide.set_visible(reply.session.scanned.is_some());
            view.session.replace(reply.session);
            match reply.notice {
                Some(Err(message)) => {
                    view.status(message, true);
                    reveal(&view.notice);
                }
                Some(Ok(message)) => view.status(message, false),
                None => {
                    let snapshot = glib::DateTime::now_local()
                        .map(|dt| format!("Last checked at {}", crate::locale::timestamp(&dt)))
                        .unwrap_or_else(|_| "Current snapshot".into());
                    view.status(&snapshot, false);
                }
            }
            for card in reply.cards {
                view.card(card);
            }
            view.content.show_all();
        });
    }

    fn card(self: &Rc<Self>, card: Card) {
        let block = ui::preferences::group("");
        block.set_spacing(11);
        let heading = ui::hbox(9);
        heading.add(&ui::icon(card.icon, 22));
        heading.pack_start(&ui::paragraph(&card.title, "pref-title"), true, true, 0);
        block.add(&heading);
        if let Some(note) = card.note {
            block.add(&ui::paragraph(note, "pref-help"));
        }
        if let Some((percent, state)) = card.charge {
            // Keep charge and estimate readable as text without adding
            // another device row above the brightness controls.
            let charge = ui::paragraph(&format!("{state} · {percent}%"), "pref-value");
            charge.set_xalign(1.);
            heading.add(&charge);
            let gauge = gtk::LevelBar::for_interval(0., 100.);
            gauge.add_offset_value("low", 15.);
            gauge.add_offset_value("high", 75.);
            gauge.add_offset_value("full", 100.);
            gauge.set_value(percent.into());
            gauge.set_widget_name("devices-battery");
            accessible(&gauge, "Battery charge");
            block.add(&gauge);
        }
        // Radios can return long lists. Keep active devices and the first
        // alternatives visible. The rest expand inline on explicit request.
        let mut rows = card.rows.into_iter();
        let visible = if rows.len() > 6 { 5 } else { rows.len() };
        self.rows(&block, &card.title, rows.by_ref().take(visible));
        if rows.len() != 0 {
            let count = rows.len();
            let expander = gtk::Expander::new(Some(&format!("{count} more options")));
            expander.set_widget_name("devices-more");
            let extra = ui::vbox(11);
            extra.set_margin_top(9);
            self.rows(&extra, &card.title, rows);
            expander.add(&extra);
            block.add(&expander);
        }
        self.content.add(&block);
    }

    fn rows(self: &Rc<Self>, block: &gtk::Box, card: &str, rows: impl Iterator<Item = Row>) {
        for (index, row) in rows.enumerate() {
            if index > 0 {
                block.add(&gtk::Separator::new(gtk::Orientation::Horizontal));
            }
            self.row(block, card, row);
        }
    }

    fn row(self: &Rc<Self>, block: &gtk::Box, card: &str, row: Row) {
        let line = ui::hbox(8);
        let details = ui::vbox(3);
        let title = ui::paragraph(
            &row.title,
            if row.active {
                "pref-value"
            } else {
                "device-name"
            },
        );
        if row.active {
            let active = ui::hbox(6);
            active.add(&ui::icon("object-select-symbolic", 16));
            active.pack_start(&title, true, true, 0);
            details.add(&active);
        } else {
            details.add(&title);
        }
        if !row.detail.is_empty() {
            details.add(&ui::paragraph(&row.detail, "pref-help"));
        }
        line.pack_start(&details, true, true, 0);
        block.add(&line);
        let confirmation = ui::vbox(7);
        confirmation.set_no_show_all(true);
        confirmation.style_context().add_class("device-confirm");
        // Identical names can advertise different security or refer to
        // different adapters. Keep the full context in the confirmation.
        let summary = format!("{card} · {}\n{}", row.title, row.detail);
        for control in row.controls {
            if let Some((current, min)) = control.level {
                self.slider(block, &row.title, current, min, control.action);
                continue;
            }
            let button = ui::button(control.label, "device-action");
            button.set_valign(gtk::Align::Center);
            if matches!(control.label, "Disconnect" | "Turn off") {
                button.style_context().add_class("device-off");
            }
            accessible(&button, &format!("{} · {}", control.label, row.title));
            let name = summary.clone();
            let verb = match (control.label, card) {
                ("Use", "Microphone") => "Use microphone",
                ("Use", "Output") => "Use output",
                ("Use", "Power profile") => "Use profile",
                _ => control.label,
            };
            button.connect_clicked(clone!(@weak self as view, @weak confirmation => move |button| {
                if !button.is_mapped() || !button.is_sensitive() { return; }
                if let Some(reason) = control.confirm {
                    view.confirm(&confirmation, button, &name, reason, verb, control.action.clone());
                } else {
                    view.request(Some(control.action.clone()));
                }
            }));
            line.add(&button);
        }
        block.add(&confirmation);
    }

    fn confirm(
        self: &Rc<Self>,
        area: &gtk::Box,
        origin: &gtk::Button,
        name: &str,
        reason: &str,
        label: &str,
        action: Action,
    ) {
        if let Some(previous) = self.pending.upgrade() {
            previous.hide();
        }
        self.pending.set(Some(area));
        for child in area.children() {
            area.remove(&child);
        }
        let text = ui::vbox(5);
        text.add(&ui::paragraph(name, "pref-title"));
        text.add(&ui::paragraph(reason, "pref-help"));
        let buttons = ui::hbox(8);
        let cancel = ui::button("Cancel", "secondary");
        cancel.set_widget_name("device-cancel");
        cancel.connect_clicked(clone!(@weak area, @weak origin => move |button| {
            if button.is_mapped() {
                area.hide();
                if origin.is_mapped() { origin.grab_focus(); }
            }
        }));
        // Scope Escape to this inline review, just like Aster’s existing
        // file pickers. An old row must not unset a newer picker action.
        let group = gio::SimpleActionGroup::new();
        let back = gio::SimpleAction::new("cancel", None);
        back.connect_activate(clone!(@weak cancel => move |_, _| cancel.clicked()));
        group.add_action(&back);
        cancel.connect_map(clone!(@strong group => move |button| {
            if let Some(window) = button.toplevel() {
                window.insert_action_group("aster-picker", Some(&group));
            }
        }));
        cancel.connect_unmap(move |button| {
            if let Some(window) = button.toplevel() {
                if window.action_group("aster-picker").as_ref() == Some(group.upcast_ref()) {
                    window.insert_action_group("aster-picker", gio::ActionGroup::NONE);
                }
            }
        });
        let apply = ui::button(label, "primary");
        apply.set_widget_name("device-confirm");
        accessible(&apply, &format!("Confirm {label} · {name}"));
        apply.connect_clicked(clone!(@weak self as view, @weak area => move |button| {
            if button.is_mapped() && button.is_sensitive() && view.pending.upgrade().as_ref()==Some(&area) {
                view.request(Some(action.clone()));
            }
        }));
        buttons.set_halign(gtk::Align::End);
        buttons.add(&cancel);
        buttons.add(&apply);
        area.add(&text);
        area.add(&buttons);
        text.show_all();
        buttons.show_all();
        area.show();
        cancel.grab_focus();
        reveal(area);
    }

    fn slider(
        self: &Rc<Self>,
        block: &gtk::Box,
        title: &str,
        current: u16,
        min: u8,
        action: Action,
    ) {
        let line = ui::hbox(10);
        let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, min.into(), 100., 1.);
        scale.set_draw_value(false);
        let initial = current.clamp(u16::from(min), 100);
        scale.set_value(initial.into());
        accessible(&scale, &format!("{title} · percent"));
        let stage = ui::label(
            if current == initial {
                "Current"
            } else {
                "Draft"
            },
            "pref-help",
        );
        stage.set_width_chars(7);
        stage.set_xalign(1.);
        let reset = ui::icon_button("edit-undo-symbolic", "Reset draft level");
        accessible(&reset, &format!("Reset level · {title}"));
        reset.set_sensitive(false);
        reset.connect_clicked(clone!(@weak scale => move |_| scale.set_value(initial.into())));
        let level_label = move |percent: u16| {
            if percent == current {
                format!("{percent}%")
            } else {
                format!("Set {percent}%")
            }
        };
        let set = ui::button(&level_label(initial), "device-action");
        set.set_width_request(92);
        set.set_sensitive(initial != current);
        scale.connect_value_changed(clone!(@weak set, @weak reset, @weak stage => move |scale| {
            let percent = scale.value().round() as u8;
            let changed = u16::from(percent) != current;
            stage.set_text(if changed { "Draft" } else { "Current" });
            reset.set_sensitive(u16::from(percent) != initial);
            set.set_label(&level_label(u16::from(percent)));
            set.set_sensitive(changed);
        }));
        set.connect_clicked(clone!(@weak self as view,@weak scale => move |button| {
            if !button.is_mapped() || !button.is_sensitive() { return; }
            let mut command = action.clone();
            command.level(scale.value().round() as u8);
            view.request(Some(command));
        }));
        line.pack_start(&scale, true, true, 0);
        line.add(&stage);
        line.add(&reset);
        line.add(&set);
        block.add(&line);
    }
}

/// A confirmation expands after the pointer click, so GTK's initial focus
/// scroll can still use its old 1-pixel allocation. After layout, expose the
/// entire question and both options even at the smallest Settings size.
fn reveal(widget: &impl IsA<gtk::Widget>) {
    let target: &gtk::Widget = widget.as_ref();
    let weak = target.downgrade();
    glib::timeout_add_local_once(Duration::from_millis(45), move || {
        let Some(target) = weak.upgrade().filter(|w| w.is_mapped()) else {
            return;
        };
        let Some(scroll) = target
            .ancestor(gtk::ScrolledWindow::static_type())
            .and_then(|w| w.downcast::<gtk::ScrolledWindow>().ok())
        else {
            return;
        };
        let Some((_, y)) = target.translate_coordinates(&scroll, 0, 0) else {
            return;
        };
        let adjustment = scroll.vadjustment();
        let top = adjustment.value() + f64::from(y);
        adjustment.clamp_page(top - 10., top + f64::from(target.allocated_height()) + 10.);
    });
}

fn accessible(widget: &impl IsA<gtk::Widget>, name: &str) {
    if let Some(accessible) = widget.accessible() {
        accessible.set_name(name);
    }
}
