//! Watch the home trash directory to keep the tray icon current. Coalesce
//! bursts of filesystem events and enumerate entries on a worker only
//! while the preview is open.
//!
//! A scan can finish after the user closes or refreshes the popup. Apply
//! only the current snapshot so a late result cannot replace newer rows.

mod files;

use super::{empty, label, list_in, panel, preview, row, Axis, Row};
use crate::ui::icon_button;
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

    pub fn popup(self: &Rc<Self>, close: Rc<dyn Fn()>) -> gtk::Widget {
        let (root, head) = panel("Recycle bin", "user-trash-symbolic");
        let refresh = icon_button("view-refresh-symbolic", "Refresh the recycle bin");
        head.add(&refresh);
        let summary = label("Home volume", "tray-detail");
        root.add(&summary);
        let rows = list_in(&root, 242);
        let footer = Row::new(Axis::Horizontal, 8);
        footer.style_context().add_class("tray-footer");
        let status = label("View all in Lumen", "tray-detail");
        footer.pack_start(&status, true, true, 0);
        let open = gtk::Button::with_label("Open bin");
        open.set_tooltip_text(Some("Open the Recycle bin in Lumen"));
        open.set_sensitive(self.root.is_some());
        footer.add(&open);
        root.add(&footer);

        let view = Rc::new(View {
            bin: self.clone(),
            rows,
            summary,
            status,
            reviewing: Cell::new(false),
            can_restore: self.root.is_some() && glib::find_program_in_path("ktrash6").is_some(),
        });
        self.view.replace(Rc::downgrade(&view));
        refresh.connect_clicked(glib::clone!(@weak view => move |_| view.refresh()));
        open.connect_clicked(glib::clone!(@weak view => move |_| {
            if view.bin.root.is_none() {
                return;
            }
            // launch_view starts a separate process without waiting for its
            // window to close. A running Lumen can handle the new window too.
            if crate::lumen::open_bin().is_ok() {
                close();
            } else {
                view.status.set_text("Could not open Lumen");
            }
        }));
        root.connect_map(move |_| {
            view.refresh();
            glib::idle_add_local_once(glib::clone!(@weak open => move || {
                open.grab_focus();
            }));
        });
        root.upcast()
    }
}

struct View {
    bin: Rc<Bin>,
    rows: Row,
    summary: gtk::Label,
    status: gtk::Label,
    reviewing: Cell<bool>,
    can_restore: bool,
}

impl View {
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
                    view.summary.set_text("Home volume");
                    empty(
                        &view.rows,
                        "dialog-warning-symbolic",
                        "Preview unavailable",
                        "Open the bin in Lumen.",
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
        let detail = match total {
            0 => "Home volume".to_string(),
            1 if shown == 1 => "Home volume  ·  1 item".to_string(),
            _ if total == shown => format!("Home volume  ·  {total} items"),
            _ => format!("Home volume  ·  Showing {shown} of {total}"),
        };
        self.summary.set_text(&detail);
        self.bin.notify(total > 0);
        if total == 0 {
            empty(
                &self.rows,
                "user-trash-symbolic",
                "Home bin is empty",
                "Deleted items from this drive appear here.",
            );
        } else if shown == 0 {
            empty(
                &self.rows,
                "folder-symbolic",
                "See these items in Lumen",
                "Open the bin to see these files.",
            );
        }
        for entry in data.items {
            let directory = entry
                .original
                .as_ref()
                .and_then(|p| p.parent())
                .map(|parent| preview(&parent.to_string_lossy()))
                .unwrap_or_else(|| "Original folder unavailable".to_string());
            let glyph = if entry.directory {
                "folder-symbolic"
            } else {
                "text-x-generic-symbolic"
            };
            let line = row(glyph, &preview(&entry.name), &directory);
            line.style_context().add_class("tray-row");
            if self.can_restore && entry.original.is_some() {
                let restore = icon_button("edit-undo-symbolic", "Restore to original folder…");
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

    fn confirm(self: &Rc<Self>, item: &Arc<Entry>) {
        let Some(destination) = &item.original else {
            return;
        };
        self.reviewing.set(true);
        self.clear();
        let prompt = Row::new(Axis::Vertical, 12);
        prompt.set_valign(gtk::Align::Center);
        prompt.add(&label(
            "Restore to the original location?",
            "tray-row-title",
        ));
        let path = label(&destination.to_string_lossy(), "tray-detail");
        path.set_single_line_mode(false);
        path.set_ellipsize(pango::EllipsizeMode::Middle);
        path.set_tooltip_text(Some(&destination.to_string_lossy()));
        prompt.add(&path);
        let actions = Row::new(Axis::Horizontal, 8);
        let cancel = gtk::Button::with_label("Cancel");
        cancel.connect_clicked(glib::clone!(@weak self as view => move |button| {
            if button.is_mapped() && button.is_sensitive() {
                // Invalidate the old Restore button synchronously. A slow
                // home directory must not leave it actionable after Cancel.
                view.clear();
                view.reviewing.set(false);
                view.refresh();
            }
        }));
        let confirm = gtk::Button::with_label("Restore");
        confirm.style_context().add_class("tray-action");
        confirm.connect_clicked(
            glib::clone!(@weak self as view, @strong item => move |button| {
                if !button.is_mapped() || !button.is_sensitive() { return; }
                view.clear();
                view.restore(item.clone());
            }),
        );
        actions.add(&cancel);
        actions.add(&confirm);
        prompt.add(&actions);
        self.rows.pack_start(&prompt, true, true, 0);
        self.rows.show_all();
        cancel.grab_focus();
    }

    fn restore(self: &Rc<Self>, item: Arc<Entry>) {
        let Some(root) = self.bin.root.clone() else {
            return;
        };
        self.status.set_text("Restoring…");
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            // Destination metadata can live on a slow or unmounted volume.
            let checked = gio::spawn_blocking(move || item.restore_url(&root)).await;
            let message = match checked {
                Ok(Ok(url)) if restore(&url).await.is_ok() => "Item restored",
                Ok(Err(message)) => message,
                _ => "Restore failed. Open the bin.",
            };
            if let Some(view) = weak.upgrade() {
                view.reviewing.set(false);
                view.status.set_text(message);
                view.refresh();
            }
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

/// A URL must come from a freshly checked Entry::restore_url call. KIO
/// updates the associated .trashinfo together with the restore.
pub(crate) async fn restore(url: &str) -> Result<(), glib::Error> {
    // Pass the validated URL as one argument, keeping filenames out of
    // shell commands and diagnostic output.
    use gio::SubprocessFlags as Flags;
    let argv = [
        OsStr::new("ktrash6"),
        OsStr::new("--restore"),
        OsStr::new(url),
    ];
    let process = gio::Subprocess::newv(&argv, Flags::STDOUT_SILENCE | Flags::STDERR_SILENCE)?;
    process.wait_check_future().await
}
