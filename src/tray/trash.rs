//! Watch the home trash directory to keep the tray icon current. Coalesce
//! bursts of filesystem events and enumerate entries on a worker only
//! while the preview is open.
//!
//! A scan can finish after the user closes or refreshes the popup. Apply
//! only the current snapshot so a late result cannot replace newer rows.

mod empty;
mod files;

use super::{empty as empty_state, label, list_in, panel, row, Axis, Row};
use crate::{locale::tr, ui};
pub(crate) use empty::{plan_empty, BinLock};
// Lumen and the small tray preview must agree on the identity, original
// location and freshness of a deleted item before offering Restore.
pub(crate) use files::Entry;
use files::Snapshot;
use gtk::prelude::*;
use std::{
    cell::{Cell, RefCell},
    ffi::OsStr,
    path::PathBuf,
    rc::{Rc, Weak},
    sync::Arc,
    time::Duration,
};

type Indicator = Box<dyn Fn(bool)>;

// Both the tray and Lumen restore through Fedora's KIO utility. Keep the
// executable stable even when application launchers customize PATH.
const KTRASH: &str = "/usr/bin/ktrash6";

// A large bin can take longer than the event debounce interval to scan.
// Keep at most one worker, even across closing and reopening the popup.
#[derive(Default)]
struct Scans {
    running: Cell<bool>,
    again: Cell<bool>,
}

impl Scans {
    fn start(&self) -> bool {
        if self.running.replace(true) {
            self.again.set(true);
            return false;
        }
        true
    }

    fn finish(&self) -> bool {
        self.running.set(false);
        self.again.replace(false)
    }
}

pub(super) struct Bin {
    root: Option<PathBuf>,
    monitor: Option<gio::FileMonitor>,
    indicator: RefCell<Option<Indicator>>,
    last_full: Cell<Option<bool>>,
    view: RefCell<Weak<View>>,
    pending: Cell<bool>,
    scans: Scans,
    // Once confirmed, an operation belongs to the bin. Reopening the popup
    // while it runs must not offer a second restore or empty operation.
    working: Cell<Option<&'static str>>,
    // Keep one unseen warning until the next popup. Nothing goes to disk.
    warning: RefCell<Option<(String, String)>>,
}

impl Bin {
    pub fn new(live: bool) -> Rc<Self> {
        let root = live.then(|| glib::user_data_dir().join("Trash"));
        let monitor = root.as_ref().and_then(|root| {
            gio::File::for_path(root.join("files"))
                .monitor_directory(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE)
                .ok()
        });
        let bin = Rc::new(Self {
            root,
            monitor,
            indicator: RefCell::default(),
            last_full: Cell::new(None),
            view: RefCell::default(),
            pending: Cell::new(false),
            scans: Scans::default(),
            working: Cell::new(None),
            warning: RefCell::default(),
        });
        if let Some(monitor) = &bin.monitor {
            monitor.connect_changed(glib::clone!(@weak bin => move |_, _, _, _| {
                // Moving a group of files can generate hundreds of events.
                if !bin.pending.replace(true) {
                    glib::timeout_add_local_once(Duration::from_millis(180), glib::clone!(@weak bin => move || {
                        bin.pending.set(false);
                        bin.update_icon();
                        let current = bin.view.borrow().upgrade();
                        if let Some(view) = current {
                            view.refresh();
                        }
                    }));
                }
            }));
        }
        bin
    }

    pub fn connect(&self, f: impl Fn(bool) + 'static) {
        self.indicator.replace(Some(Box::new(f)));
        self.last_full.set(None);
        self.update_icon();
    }

    fn update_icon(&self) {
        self.notify(
            self.root
                .as_ref()
                .is_some_and(|root| files::has_items(root)),
        );
    }

    fn notify(&self, full: bool) {
        if self.last_full.replace(Some(full)) != Some(full) {
            if let Some(callback) = self.indicator.borrow().as_ref() {
                callback(full);
            }
        }
    }

    fn finished(&self, message: &str, details: &str) {
        self.working.set(None);
        // An interrupted or partially successful operation can also change
        // the directory. Recheck it even if no monitor event was delivered.
        self.update_icon();
        if let Some(view) = self.view.borrow().upgrade().filter(|v| v.rows.is_mapped()) {
            view.resume(message, details);
        } else if self.root.is_some() && !details.is_empty() {
            self.warning.replace(Some((message.into(), details.into())));
        }
    }

    #[cfg(test)]
    pub(super) fn warning_pending(&self) -> bool {
        self.warning.borrow().is_some()
    }

    pub fn popup(self: &Rc<Self>, close: Rc<dyn Fn()>) -> gtk::Widget {
        let (root, head) = panel(tr("Recycle Bin"), "user-trash-symbolic");
        let refresh = ui::icon_button("view-refresh-symbolic", tr("Refresh the Recycle Bin"));
        refresh.set_sensitive(self.root.is_some());
        head.add(&refresh);
        let summary = label(tr("Home Volume"), "tray-detail");
        root.add(&summary);
        // Retain enough room for the in-place confirmation page.
        let (rows, _) = list_in(&root, 216, 216);
        let status = ui::paragraph("", "tray-detail");
        status.set_max_width_chars(32);
        status.set_no_show_all(true);
        if let Some(info) = status.accessible() {
            info.set_role(gtk::atk::Role::Statusbar);
        }
        root.add(&status);
        let footer = Row::new(Axis::Horizontal, 8);
        footer.style_context().add_class("tray-footer");
        let open = action(tr("Open Bin"));
        open.set_tooltip_text(Some(tr("Open the Recycle Bin in Lumen")));
        open.set_sensitive(self.root.is_some());
        let empty = action(tr("Empty Recycle Bin…"));
        empty.style_context().add_class("danger");
        // A non-empty snapshot, never a cached panel icon, enables review.
        empty.set_sensitive(false);
        footer.pack_start(&open, true, true, 0);
        footer.pack_start(&empty, true, true, 0);
        root.add(&footer);

        let view = Rc::new(View {
            bin: self.clone(),
            rows,
            summary,
            status,
            footer,
            open,
            empty,
            refresh,
            checking: RefCell::default(),
            reviewing: Cell::new(false),
            can_restore: self.root.is_some() && glib::find_program_in_path(KTRASH).is_some(),
        });
        self.view.replace(Rc::downgrade(&view));
        view.refresh
            .connect_clicked(glib::clone!(@weak view => move |_| view.refresh()));
        view.empty
            .connect_clicked(glib::clone!(@weak view => move |button| {
                if button.is_mapped() && button.is_sensitive() {
                    view.check_empty();
                }
            }));
        view.open
            .connect_clicked(glib::clone!(@weak view => move |button| {
                if !button.is_mapped() || !button.is_sensitive() {
                    return;
                }
                // launch_view starts a separate process without waiting for its
                // window to close. A running Lumen can handle the new window too.
                if crate::lumen::open_bin().is_ok() {
                    close();
                } else {
                    view.message(tr("Could not open Lumen"), "");
                }
            }));
        root.connect_unmap(glib::clone!(@weak view => move |_| {
            view.dismiss();
        }));
        root.connect_map(move |_| {
            if let Some(message) = view.bin.working.get() {
                view.busy(message);
                return;
            }
            if let Some((message, details)) = view.bin.warning.take() {
                view.message(&message, &details);
            }
            view.refresh();
            glib::idle_add_local_once(glib::clone!(@weak view => move || {
                if view.open.is_mapped() && view.open.is_sensitive() {
                    view.open.grab_focus();
                }
            }));
        });
        root.upcast()
    }
}

/// Let translated labels wrap before they can widen the tray on small screens.
fn action(text: &str) -> gtk::Button {
    let button = gtk::Button::with_label(text);
    button.style_context().add_class("bin-action");
    if let Some(label) = button.child().and_then(|w| w.downcast::<gtk::Label>().ok()) {
        label.set_line_wrap(true);
        label.set_line_wrap_mode(pango::WrapMode::WordChar);
        label.set_justify(gtk::Justification::Center);
    }
    button
}

struct View {
    bin: Rc<Bin>,
    rows: Row,
    summary: gtk::Label,
    status: gtk::Label,
    footer: Row,
    open: gtk::Button,
    empty: gtk::Button,
    refresh: gtk::Button,
    checking: RefCell<Option<gio::Cancellable>>,
    reviewing: Cell<bool>,
    can_restore: bool,
}

impl View {
    fn message(&self, message: &str, details: &str) {
        self.status.set_text(message);
        self.status
            .set_tooltip_text((!details.is_empty()).then_some(details));
        if let Some(info) = self.status.accessible() {
            info.set_description(details);
        }
        self.status.set_visible(!message.is_empty());
    }

    // Keep the original footprint while replacing the list and footer with
    // a centered prompt. It stays anchored to the tray and a second click
    // where the launcher used to be cannot land on confirmation.
    fn hold(&self, reviewing: bool) {
        if self.reviewing.replace(reviewing) != reviewing {
            if let Some(root) = self.footer.parent() {
                root.set_height_request(if reviewing {
                    root.allocated_height()
                } else {
                    -1
                });
            }
            self.footer.set_no_show_all(reviewing);
            self.footer.set_visible(!reviewing);
        }
        self.empty.set_sensitive(false);
        let available = !reviewing && self.bin.root.is_some();
        self.open.set_sensitive(available);
        self.refresh.set_sensitive(available);
        // The preview may show only a dozen items. Its count is misleading
        // next to a confirmation that covers everything on the home drive.
        self.summary.set_text(tr("Home Volume"));
        self.message("", "");
        self.clear();
    }

    fn dismiss(&self) {
        if let Some(check) = self.checking.take() {
            check.cancel();
        }
        // Retire both confirmation buttons synchronously. Even a queued
        // activation must not use a previous review after closing the menu.
        self.hold(false);
    }

    fn resume(self: &Rc<Self>, message: &str, details: &str) {
        self.dismiss();
        self.message(message, details);
        self.open.grab_focus();
        self.refresh();
    }

    fn busy(&self, message: &'static str) {
        self.bin.working.set(Some(message));
        self.hold(true);
        self.message(message, "");
        let spinner = gtk::Spinner::new();
        spinner.set_halign(gtk::Align::Center);
        spinner.set_valign(gtk::Align::Center);
        self.rows.pack_start(&spinner, true, true, 0);
        self.rows.show_all();
        spinner.start();
    }

    fn refresh(self: &Rc<Self>) {
        // Do not erase a confirmation when an unrelated file changes.
        // The restore worker always checks that the entry still matches.
        if self.reviewing.get() {
            return;
        }
        let Some(root) = self.bin.root.clone() else {
            self.render(Snapshot::default());
            return;
        };
        if !self.bin.scans.start() {
            return;
        }
        let weak = Rc::downgrade(&self.bin);
        glib::spawn_future_local(async move {
            let data = gio::spawn_blocking(move || files::snapshot(&root)).await;
            // The user can dismiss the popup or request a newer snapshot
            // while the previous scan is still running.
            let Some(bin) = weak.upgrade() else { return };
            let again = bin.scans.finish();
            let Some(view) = bin.view.borrow().upgrade() else {
                return;
            };
            if view.reviewing.get() || !view.rows.is_mapped() {
                return;
            }
            if again {
                view.refresh();
                return;
            }
            match data {
                Ok(Ok(snapshot)) => view.render(snapshot),
                _ => {
                    view.clear();
                    view.empty.set_sensitive(false);
                    view.summary.set_text(tr("Home Volume"));
                    empty_state(
                        &view.rows,
                        "dialog-warning-symbolic",
                        tr("Preview unavailable"),
                        tr("Open the bin in Lumen."),
                    );
                    view.rows.show_all();
                }
            }
        });
    }

    fn clear(&self) {
        for child in self.rows.children() {
            self.rows.remove(&child);
        }
    }

    fn render(self: &Rc<Self>, data: Snapshot) {
        self.clear();
        let total = data.total;
        let shown = data.items.len();
        // A later arrival invalidates an empty-bin success, but a partial
        // failure must remain visible beside the refreshed list.
        if total > 0 && self.status.text() == tr("Recycle Bin emptied.") {
            self.message("", "");
        }
        let detail = match total {
            0 => String::new(),
            1 if shown == 1 => tr("1 item").to_owned(),
            _ if total == shown => tr("{count} items").replace("{count}", &total.to_string()),
            _ => tr("Showing {shown} of {total}")
                .replace("{shown}", &shown.to_string())
                .replace("{total}", &total.to_string()),
        };
        let home = tr("Home Volume");
        if detail.is_empty() {
            self.summary.set_text(home);
        } else {
            self.summary.set_text(&format!("{home}  ·  {detail}"));
        }
        self.bin.notify(total > 0);
        self.empty
            .set_sensitive(total > 0 && self.bin.root.is_some());
        if total == 0 {
            empty_state(
                &self.rows,
                "user-trash-symbolic",
                tr("Home bin is empty"),
                tr("Deleted items from this drive appear here."),
            );
        } else if shown == 0 {
            empty_state(
                &self.rows,
                "folder-symbolic",
                tr("See These Items in Lumen"),
                tr("Open the bin to see these files."),
            );
        }
        for entry in data.items {
            let directory = entry
                .original
                .as_ref()
                .and_then(|p| p.parent())
                .map(|parent| crate::text::clean(&parent.to_string_lossy()))
                .unwrap_or_else(|| tr("Original folder unavailable").to_string());
            let glyph = if entry.directory {
                "folder-symbolic"
            } else {
                "text-x-generic-symbolic"
            };
            let name = crate::text::clean(&entry.name);
            // Keep layout work bounded even with a long trashinfo path.
            let line = row(glyph, &super::preview(&name), &super::preview(&directory));
            line.style_context().add_class("tray-row");
            if self.can_restore && entry.original.is_some() {
                let restore =
                    ui::icon_button("edit-undo-symbolic", tr("Restore to Original Folder…"));
                if let Some(info) = restore.accessible() {
                    info.set_name(&format!("{} {name}", tr("Restore")));
                    info.set_description(&directory);
                }
                let entry = Arc::new(entry);
                restore.connect_clicked(glib::clone!(@weak self as view => move |button| {
                    if button.is_mapped() && button.is_sensitive() { view.confirm(&entry); }
                }));
                line.add(&restore);
            }
            self.rows.add(&line);
        }
        self.rows.show_all();
    }

    /// Restore and Empty share one review area and one safe default. A
    /// lengthy scan shows Cancel before any destructive action exists.
    fn review(
        self: &Rc<Self>,
        title: &str,
        detail: Option<&gtk::Label>,
        confirm: Option<&gtk::Button>,
    ) {
        self.hold(true);
        let prompt = Row::new(Axis::Vertical, 12);
        prompt.set_valign(gtk::Align::Center);
        prompt.add(&ui::paragraph(title, "tray-row-title"));
        if let Some(detail) = detail {
            prompt.add(detail);
        }
        let actions = Row::new(Axis::Horizontal, 8);
        let cancel = action(tr("Cancel"));
        cancel.style_context().add_class("tray-action");
        cancel.connect_clicked(glib::clone!(@weak self as view => move |button| {
            if button.is_mapped() && button.is_sensitive() {
                view.resume("", "");
            }
        }));
        actions.add(&cancel);
        if let Some(confirm) = confirm {
            actions.add(confirm);
        }
        // Focus enters on Cancel, so assistive technology needs to describe
        // the scope and irreversible consequence on that button as well.
        let description =
            detail.map_or_else(|| title.to_owned(), |d| format!("{title} {}", d.text()));
        for button in [Some(&cancel), confirm].into_iter().flatten() {
            if let Some(info) = button.accessible() {
                info.set_description(&description);
            }
        }
        prompt.add(&actions);
        self.rows.pack_start(&prompt, true, true, 0);
        self.rows.show_all();
        cancel.grab_focus();
    }

    fn check_empty(self: &Rc<Self>) {
        if self.reviewing.get() || self.bin.root.is_none() || self.bin.working.get().is_some() {
            return;
        }
        let check = gio::Cancellable::new();
        self.checking.replace(Some(check.clone()));
        self.review(tr("Checking Recycle Bin…"), None, None);
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let result = plan_empty(&check).await;
            // A new review can start before this worker notices cancellation.
            // Only the original, still-mapped popup owns this result.
            let Some(view) = weak.upgrade() else { return };
            if check.is_cancelled() || !view.rows.is_mapped() {
                return;
            }
            view.checking.take();
            match result {
                Err(message) => view.resume(message, ""),
                // Let the fresh list show the empty state. A separate
                // status message could linger after another item arrives.
                Ok(plan) if plan.count() == 0 => view.resume("", ""),
                Ok(plan) => view.confirm_empty(plan),
            }
        });
    }

    fn confirm_empty(self: &Rc<Self>, plan: empty::EmptyPlan) {
        let warning = ui::paragraph(&plan.question(), "tray-detail");
        warning.set_max_width_chars(32);
        let confirm = action(tr("Empty Recycle Bin"));
        confirm.style_context().add_class("danger");
        // Transfer the reviewed identities exactly once. Do not enumerate a
        // new set in response to a delayed button press or key repeat.
        let plan = Cell::new(Some(plan));
        confirm.connect_clicked(glib::clone!(@weak self as view => move |button| {
            if !button.is_mapped() || !button.is_sensitive() || view.bin.working.get().is_some() {
                return;
            }
            let Some(plan) = plan.take() else { return };
            view.busy(tr("Emptying Recycle Bin…"));
            let bin = view.bin.clone();
            glib::spawn_future_local(async move {
                let report = plan.empty(&gio::Cancellable::new()).await;
                bin.finished(&report.message, &report.details);
            });
        }));
        self.review(tr("Empty Recycle Bin?"), Some(&warning), Some(&confirm));
    }

    fn confirm(self: &Rc<Self>, item: &Arc<Entry>) {
        let Some(destination) = &item.original else {
            return;
        };
        let display = crate::text::clean(&destination.to_string_lossy());
        let path = label(&display, "tray-detail");
        path.set_single_line_mode(false);
        path.set_ellipsize(pango::EllipsizeMode::Middle);
        path.set_tooltip_text(Some(&display));
        let confirm = action(tr("Restore"));
        confirm.style_context().add_class("tray-action");
        confirm.connect_clicked(
            glib::clone!(@weak self as view, @strong item => move |button| {
                if !button.is_mapped() || !button.is_sensitive() { return; }
                view.restore(item.clone());
            }),
        );
        self.review(
            tr("Restore to the original location?"),
            Some(&path),
            Some(&confirm),
        );
    }

    fn restore(self: &Rc<Self>, item: Arc<Entry>) {
        let Some(root) = self.bin.root.clone() else {
            return;
        };
        self.busy(tr("Restoring…"));
        let bin = self.bin.clone();
        glib::spawn_future_local(async move {
            let lock = match BinLock::acquire().await {
                Ok(lock) => lock,
                Err(message) => {
                    bin.finished(message, "");
                    return;
                }
            };
            // Destination metadata can live on a slow or unmounted volume.
            let checked = gio::spawn_blocking(move || item.restore_url(&root)).await;
            let message = match checked {
                Ok(Ok(url)) if lock.restore(&url).await.is_ok() => "Item restored",
                Ok(Err(message)) => message,
                _ => "Restore failed. Open the bin.",
            };
            bin.finished(tr(message), "");
        });
    }
}

#[test]
fn file_event_bursts_share_one_scan_and_one_follow_up() {
    let scans = Scans::default();
    assert!(scans.start());
    for _ in 0..100 {
        assert!(!scans.start());
    }
    assert!(scans.finish());
    assert!(scans.start());
    assert!(!scans.finish());
}

impl BinLock {
    /// The URL must come from a freshly checked Entry::restore_url call.
    /// Borrow the guard through completion so Aster cannot empty a folder
    /// while KIO restores its contents and updates the associated record.
    pub(crate) async fn restore(&self, url: &str) -> Result<(), glib::Error> {
        // Pass the validated URL as one argument, keeping filenames out of
        // shell commands and diagnostic output.
        use gio::SubprocessFlags as Flags;
        let argv = [OsStr::new(KTRASH), OsStr::new("--restore"), OsStr::new(url)];
        let process = gio::Subprocess::newv(&argv, Flags::STDOUT_SILENCE | Flags::STDERR_SILENCE)?;
        process.wait_check_future().await
    }
}
