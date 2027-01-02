//! The dashboard reads only local records. A stored path is opened on a
//! worker only after an explicit review of that particular interruption.
use super::super::{
    failure, history,
    journal::{Record, Scan},
    queue, Preferences,
};
use super::{button, current, heading, notice, refresh_saved};
use crate::{
    locale::tr,
    lumen::{
        model::{basename, display},
        view,
    },
    ui,
};
use gtk::{prelude::*, ResponseType};
use std::cell::{Cell, RefCell};

pub(super) struct Saved {
    generation: Cell<u64>,
    recovery: gtk::Box,
    entries: gtk::Box,
    clear: gtk::Button,
    previous: RefCell<Option<Scan>>,
}

impl Saved {
    pub fn new(page: &gtk::Box) -> Self {
        let recovery = ui::vbox(10);
        recovery.set_widget_name("lumen-transfers-recovery");
        page.add(&recovery);
        let section = ui::vbox(10);
        let head = ui::hbox(8);
        head.pack_start(&heading("File History"), true, true, 0);
        let clear = button("lumen-transfer-clear", "Clear History");
        clear.connect_clicked(|_| {
            if history::clear().is_err() {
                notice(tr("Could not clear file history."));
            }
            refresh_saved();
        });
        head.add(&clear);
        head.connect_size_allocate(|head, allocation| {
            let orientation = if allocation.width() < 450 {
                gtk::Orientation::Vertical
            } else {
                gtk::Orientation::Horizontal
            };
            if head.orientation() != orientation {
                head.set_orientation(orientation);
            }
        });
        section.add(&head);
        let entries = ui::vbox(8);
        entries.set_widget_name("lumen-transfers-history");
        section.add(&entries);
        page.add(&section);
        Self {
            generation: Cell::default(),
            recovery,
            entries,
            clear,
            previous: RefCell::default(),
        }
    }

    pub fn reload(&self) {
        let Some(manager) = current() else { return };
        let generation = self.generation.get().wrapping_add(1);
        self.generation.set(generation);
        let history = Preferences::load().history;
        self.clear.set_sensitive(history);
        let manager = std::rc::Rc::downgrade(&manager);
        glib::spawn_future_local(async move {
            let data = gio::spawn_blocking(move || {
                let scan = Record::scan();
                let entries = history.then(history::read);
                (scan, entries)
            })
            .await;
            let Some(manager) = manager.upgrade() else {
                return;
            };
            let saved = &manager.saved;
            if generation != saved.generation.get() {
                return;
            }
            let Ok((scan, entries)) = data else {
                notice(tr("Could not read saved transfers."));
                return;
            };
            match scan {
                Ok(mut scan) => {
                    let queue = queue();
                    scan.records.retain(|record| {
                        !queue
                            .jobs
                            .borrow()
                            .iter()
                            .any(|job| job.request.recovery.as_ref() == Some(record))
                    });
                    saved.recoveries(scan);
                }
                Err(_) => notice(tr("Could not read interrupted copies.")),
            }
            for child in saved.entries.children() {
                saved.entries.remove(&child);
            }
            match entries {
                None => saved.entries.add(&ui::paragraph(
                    tr("File history is off."),
                    "transfer-detail",
                )),
                Some(Err(_)) => saved.entries.add(&ui::paragraph(
                    tr("Could not read file history."),
                    "warning",
                )),
                Some(Ok(entries)) if entries.is_empty() => {
                    saved.clear.set_sensitive(false);
                    saved.entries.add(&ui::paragraph(
                        tr("No file transfers saved."),
                        "transfer-detail",
                    ));
                }
                Some(Ok(entries)) => {
                    for item in entries {
                        let row = ui::vbox(4);
                        row.style_context().add_class("transfer-history-item");
                        row.add(&ui::paragraph(&item.name, "transfer-name"));
                        let mut detail = vec![item.result.label().to_owned()];
                        if item.bytes > 0 {
                            detail.push(glib::format_size(item.bytes).to_string());
                        }
                        if let Some(time) = glib::DateTime::from_unix_local(item.when)
                            .ok()
                            .and_then(|d| d.format("%x %X").ok())
                        {
                            detail.push(time.to_string());
                        }
                        row.add(&ui::paragraph(&detail.join("  ·  "), "transfer-detail"));
                        saved.entries.add(&row);
                    }
                }
            }
            saved.entries.show_all();
        });
    }

    pub fn has_interruptions(&self) -> bool {
        self.previous
            .borrow()
            .as_ref()
            .is_some_and(|scan| !scan.records.is_empty())
    }

    pub fn resuming(&self, record: &Record) {
        let old = self.previous.take();
        if let Some(mut scan) = old {
            scan.records.retain(|item| item != record);
            self.recoveries(scan);
        }
    }

    fn recoveries(&self, scan: Scan) {
        if self.previous.borrow().as_ref() == Some(&scan) {
            return;
        }
        for child in self.recovery.children() {
            self.recovery.remove(&child);
        }
        if !scan.records.is_empty() {
            self.recovery.add(&heading("Interrupted Copies"));
            self.recovery.add(&ui::paragraph(tr("Reconnect any missing drives. Lumen checks the partial file first and always keeps the source."),"transfer-detail"));
        }
        for record in &scan.records {
            let card = ui::vbox(6);
            card.style_context().add_class("transfer-card");
            let name = basename(&record.source);
            card.add(&ui::paragraph(&name, "transfer-name"));
            let detail = format!(
                "{}  ·  {}",
                glib::format_size(record.size),
                display(&record.target)
            );
            card.add(&ui::paragraph(&detail, "transfer-detail"));
            let review = button("lumen-recovery-review", "Review Interrupted Copy…");
            ui::accessible_name(
                &review,
                &format!("{} · {name}", tr("Review Interrupted Copy…")),
            );
            let record = record.clone();
            review.connect_clicked(move |_| {
                glib::spawn_future_local(review_copy(record.clone()));
            });
            card.add(&review);
            self.recovery.add(&card);
        }
        if scan.invalid {
            self.recovery.add(&ui::paragraph(
                tr("A damaged or shared recovery record was ignored."),
                "warning",
            ));
        }
        if scan.more {
            self.recovery.add(&ui::paragraph(
                tr("More copies may be available after reviewing these."),
                "transfer-detail",
            ));
        }
        self.recovery.show_all();
        self.recovery
            .set_visible(!self.recovery.children().is_empty());
        self.previous.replace(Some(scan));
        super::refresh();
    }
}

async fn ask(dialog: &gtk::Dialog) -> ResponseType {
    dialog.set_default_response(ResponseType::Cancel);
    if let Some(cancel) = dialog.widget_for_response(ResponseType::Cancel) {
        // GtkButtonBox measures wrapped labels at their narrowest width.
        // Keep the short labels intact and stack them when a matching pair
        // would exceed the minimum dialog width, including its margins.
        if let Some(footer) = cancel.parent().and_downcast::<gtk::ButtonBox>() {
            let mut widest = 0;
            for button in footer.children() {
                button.set_height_request(44);
                button.show_all();
                widest = widest.max(button.preferred_width().1);
            }
            if widest * 2 + 32 > dialog.width_request() {
                footer.set_orientation(gtk::Orientation::Vertical);
            }
        }
        cancel.grab_focus();
    }
    let answer = view::dialog_response(dialog).await;
    if !matches!(answer, ResponseType::None | ResponseType::DeleteEvent) {
        dialog.hide();
        dialog.close();
    }
    answer
}

async fn review_copy(record: Record) {
    let Some(manager) = current() else { return };
    let width = manager
        .window
        .child()
        .map_or(460, |body| body.allocated_width().clamp(320, 460));
    let dialog = view::dialog(
        &manager.window,
        tr("Review Interrupted Copy"),
        "folder-download-symbolic",
        (width, 484),
        &[
            (tr("Cancel"), ResponseType::Cancel),
            (tr("Resume Copy"), ResponseType::Accept),
        ],
    );
    dialog.set_widget_name("lumen-transfer-review");
    let body = ui::vbox(10);
    body.set_border_width(8);
    for (label, path) in [("Source", &record.source), ("Destination", &record.target)] {
        body.add(&heading(label));
        let value = ui::paragraph(&display(path), "transfer-path");
        value.set_selectable(true);
        body.add(&value);
    }
    body.add(&ui::paragraph(tr("Resume checks the saved bytes and verifies the finished copy. The source stays in place and existing files are never replaced."),"transfer-detail"));
    let discard = button("lumen-recovery-discard", "Discard Partial File…");
    discard.connect_clicked(
        glib::clone!(@weak dialog=>move |_|dialog.response(ResponseType::Other(1))),
    );
    body.add(&discard);
    let forget = button("lumen-recovery-forget", "Forget Record Only");
    forget.connect_clicked(
        glib::clone!(@weak dialog=>move |_|dialog.response(ResponseType::Other(2))),
    );
    body.add(&forget);
    body.add(&ui::paragraph(tr("Forgetting removes this record even when a drive is offline. It leaves the hidden partial file on that drive."),"transfer-detail"));
    dialog
        .content_area()
        .pack_start(&ui::scroll(&body), true, true, 0);
    let discard = match ask(&dialog).await {
        ResponseType::Accept => return queue().resume(record),
        ResponseType::Other(1) => {
            let confirm = view::dialog(
                &manager.window,
                tr("Discard Partial File?"),
                "dialog-warning-symbolic",
                (420, -1),
                &[
                    (tr("Cancel"), ResponseType::Cancel),
                    (tr("Discard"), ResponseType::Accept),
                ],
            );
            confirm.set_widget_name("lumen-transfer-discard-confirm");
            confirm.content_area().add(&ui::paragraph(tr("Delete only the unfinished copy and its recovery record. This cannot be undone."),"transfer-detail"));
            if ask(&confirm).await != ResponseType::Accept {
                return;
            }
            true
        }
        ResponseType::Other(2) => false,
        _ => return,
    };
    let _hold = gio::Application::default()
        .filter(|a| a.is_registered())
        .map(|a| a.hold());
    let request = record.clone();
    match gio::spawn_blocking(move || request.forget(discard)).await {
        Ok(Ok(())) => {
            queue().space_warning.set(false);
            manager.clear_recovery_warning(&record);
        }
        Ok(Err(error)) => failure(error, Some(&record)),
        Err(_) => notice(tr("Could not update the recovery record.")),
    }
    refresh_saved();
}
