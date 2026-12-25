//! Watch the home trash directory to keep the tray icon current. Coalesce
//! bursts of filesystem events and enumerate entries on a worker only
//! while the preview is open.
//!
//! A scan can finish after the user closes or refreshes the popup. Apply
//! only the current snapshot so a late result cannot replace newer rows.

mod files;

use super::{empty, label, list_in, panel, preview, row, Axis, Row};
use crate::ui::icon_button;
use files::{Entry, Snapshot};
use gtk::prelude::*;
use std::{
    cell::{Cell, RefCell},
    ffi::OsStr,
    path::PathBuf,
    rc::{Rc, Weak},
    time::Duration,
};

type Indicator = Box<dyn Fn(bool)>;

pub(super) struct Bin {
    root: Option<PathBuf>,
    monitor: Option<gio::FileMonitor>,
    indicator: RefCell<Option<Indicator>>,
    last_full: Cell<Option<bool>>,
    view: RefCell<Weak<View>>,
    pending: Cell<bool>,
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
        let status = label("All drives in the file manager", "tray-detail");
        footer.pack_start(&status, true, true, 0);
        let open = gtk::Button::with_label("Open bin");
        open.set_tooltip_text(Some("View all drives in the file manager"));
        open.set_sensitive(self.root.is_some());
        footer.add(&open);
        root.add(&footer);

        let view = Rc::new(View {
            bin: self.clone(),
            rows,
            summary,
            status,
            generation: Cell::new(0),
            can_restore: self.root.is_some() && glib::find_program_in_path("ktrash6").is_some(),
        });
        self.view.replace(Rc::downgrade(&view));
        refresh.connect_clicked(glib::clone!(@weak view => move |_| view.refresh()));
        open.connect_clicked(glib::clone!(@weak view => move |button| {
            if view.bin.root.is_none() {
                return;
            }
            button.set_sensitive(false);
            glib::spawn_future_local(glib::clone!(@strong close, @weak view, @weak button => async move {
                let opened = open_bin().await.is_ok();
                // A file manager can take time to initialize. Never close
                // another panel that the user opened while waiting.
                if !button.is_mapped() {
                    return;
                }
                if opened {
                    close();
                } else {
                    button.set_sensitive(true);
                    view.status.set_text("File manager unavailable");
                }
            }));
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
    generation: Cell<u64>,
    can_restore: bool,
}

impl View {
    fn refresh(self: &Rc<Self>) {
        let Some(root) = self.bin.root.clone() else {
            self.render(Snapshot::default());
            return;
        };
        let generation = self.generation.get().wrapping_add(1);
        self.generation.set(generation);
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let data = gio::spawn_blocking(move || files::snapshot(&root)).await;
            // The user can dismiss the popup or request a newer snapshot
            // while the previous scan is still running.
            let Some(view) = weak.upgrade() else { return };
            if view.generation.get() != generation {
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
                        "Open the bin in your file manager.",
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
                "Items need the file manager",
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
                let entry = Rc::new(entry);
                restore.connect_clicked(
                    glib::clone!(@weak self as view => move |_| view.confirm(&entry)),
                );
                line.add(&restore);
            }
            self.rows.add(&line);
        }
        self.rows.show_all();
    }

    fn confirm(self: &Rc<Self>, item: &Rc<Entry>) {
        let Some(destination) = &item.original else {
            return;
        };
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
        cancel.connect_clicked(glib::clone!(@weak self as view => move |_| view.refresh()));
        let confirm = gtk::Button::with_label("Restore");
        confirm.style_context().add_class("tray-action");
        confirm.connect_clicked(
            glib::clone!(@weak self as view, @strong item => move |button| {
                button.set_sensitive(false);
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

    fn restore(self: &Rc<Self>, item: Rc<Entry>) {
        let Some(root) = self.bin.root.as_ref() else {
            return;
        };
        let url = match item.restore_url(root) {
            Ok(url) => url,
            Err(message) => {
                self.status.set_text(message);
                self.refresh();
                return;
            }
        };
        self.status.set_text("Restoring…");
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let result = run(&["ktrash6", "--restore", &url]).await;
            if let Some(view) = weak.upgrade() {
                view.status.set_text(if result.is_ok() {
                    "Item restored"
                } else {
                    "Restore failed. Open the bin."
                });
                view.refresh();
            }
        });
    }
}

/// Use separate arguments and never a shell. Do not forward filenames in
/// helper diagnostics to desktop logs. Neither helper empties the bin.
async fn run(args: &[&str]) -> Result<(), glib::Error> {
    use gio::SubprocessFlags as Flags;
    let argv: Vec<_> = args.iter().map(OsStr::new).collect();
    let process = gio::Subprocess::newv(&argv, Flags::STDOUT_SILENCE | Flags::STDERR_SILENCE)?;
    process.wait_check_future().await
}

async fn open_bin() -> Result<(), glib::Error> {
    if glib::find_program_in_path("kioclient").is_some()
        && run(&["kioclient", "exec", "trash:/"]).await.is_ok()
    {
        return Ok(());
    }
    gio::AppInfo::launch_default_for_uri_future("trash:///", gio::AppLaunchContext::NONE).await
}
