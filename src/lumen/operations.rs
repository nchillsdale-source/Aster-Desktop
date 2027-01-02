//! Window-owned file actions. Each gesture captures absolute paths at the
//! time of the gesture. Navigating elsewhere cannot retarget a pending
//! confirmation, an asynchronous paste or an in-flight copy.
//!
//! Transfers share one scheduler across all windows. A separate operation
//! context keeps each batch's review, cancellation and clipboard ownership
//! independent. Destructive and non-transfer actions still run exclusively.

mod clipboard;
mod copy_tree;
mod dialogs;
mod engine;
#[cfg(test)]
mod integration;
mod manifest;
mod ports;
#[cfg(test)]
mod tests;
pub(crate) mod transfers;

use super::model::{clean, display};
use crate::{locale::tr, tray::trash::BinLock, ui};
pub(super) use clipboard::{drop_paths, Cut};
use dialogs::Choice;
pub(super) use engine::{name_error, rename_exclusive, Stamp};
use engine::{Action, Error, Item, Output, Result};
use gtk::prelude::*;
use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::{Rc, Weak},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    time::Duration,
};
use transfers::{conflict::Resolution, Job};

/// The owner decides whether to refresh and select outputs. Outputs are
/// absolute paths so a different open tab will never select a namesake.
#[derive(Default)]
pub struct Report {
    pub created: Vec<PathBuf>,
    pub changed: bool,
}

/// Files and folders captured by Lumen before an asynchronous operation.
/// A clipboard paste knows its destination before it knows the sources.
struct Captured {
    sources: Option<Cut>,
    destination: Option<(PathBuf, Stamp)>,
}

fn changed_source<'a>(plans: &'a [engine::Planned], sources: &Cut) -> Option<&'a Path> {
    plans.iter().find_map(|plan| {
        let item = plan.item.as_ref().ok()?;
        let matches = item.source == plan.input
            && sources
                .get(&plan.input)
                .is_some_and(|stamp| item.matches_name_prompt(*stamp));
        (!matches).then_some(plan.input.as_path())
    })
}

pub fn trash_root() -> PathBuf {
    glib::user_data_dir().join("Trash/files")
}

/// Include the metadata next to Trash/files and both volume Trash layouts.
/// This part of the check needs no filesystem access on the GTK thread.
pub(super) fn in_bin(path: &Path, files: &Path) -> bool {
    files.parent().is_some_and(|root| path.starts_with(root))
        || path.iter().any(|part| {
            part == ".Trash"
                || part
                    .as_encoded_bytes()
                    .strip_prefix(b".Trash-")
                    .is_some_and(|uid| !uid.is_empty() && uid.iter().all(u8::is_ascii_digit))
        })
}

/// Physical scans and transfers resolve the parent folder before acting on
/// an entry. Match that address as well as KIO's configured Trash address.
/// Only workers may construct this snapshot. Resolve the XDG directory
/// once per request, never a selected file or the target of a deleted link.
pub(crate) struct TrashPaths {
    pub configured: PathBuf,
    pub physical: PathBuf,
}

impl TrashPaths {
    pub fn load() -> Self {
        let data = glib::user_data_dir();
        Self {
            configured: trash_root(),
            physical: data.canonicalize().unwrap_or(data).join("Trash/files"),
        }
    }

    pub fn contains(&self, path: &Path) -> bool {
        path.starts_with(&self.configured) || path.starts_with(&self.physical)
    }

    pub fn reserved(&self, path: &Path) -> bool {
        in_bin(path, &self.configured)
            || self
                .physical
                .parent()
                .is_some_and(|root| path.starts_with(root))
    }
}

fn trash_entry(path: &Path) -> Option<crate::tray::trash::Entry> {
    let home = trash_root();
    if path.parent()? != home {
        return None;
    }
    crate::tray::trash::Entry::read(home.parent()?, path.file_name()?.to_str()?)
}

/// Use only on the directory loader's worker. The original location comes
/// from bounded metadata. Lumen never needs to open the deleted file here.
pub fn trash_name(path: &Path) -> Option<(String, Option<PathBuf>)> {
    trash_entry(path).map(|entry| (entry.name, entry.original))
}

type Completion = Box<dyn Fn(Report)>;

pub struct Operations {
    parent: glib::WeakRef<gtk::Window>,
    host: RefCell<Weak<Operations>>,
    siblings: RefCell<Vec<Rc<Operations>>>,
    pending_transfer: Cell<bool>,
    managed: RefCell<Weak<Job>>,
    reports: RefCell<Vec<String>>,
    subject: RefCell<Option<String>>,
    manager: gtk::Button,
    row: gtk::Box,
    spinner: gtk::Spinner,
    status: gtk::Label,
    volume: gtk::Label,
    stop: gtk::Button,
    more: gtk::Button,
    dismiss: gtk::Button,
    details: RefCell<String>,
    prompt: RefCell<Option<gtk::Dialog>>,
    active: RefCell<Option<gio::Cancellable>>,
    // Track the paths only while a file transfer can write to them. A
    // disconnected device cancels its batch, leaving unrelated jobs alone.
    affected: RefCell<Vec<PathBuf>>,
    // Clipboard and drag replies can arrive after a mount disappeared.
    // Keep only departures during this job, until the worker resolves both
    // sides of a transfer, including paths supplied by other applications.
    departed: RefCell<Vec<PathBuf>>,
    reading: Cell<bool>,
    clipboard: clipboard::Files,
    completed: RefCell<Option<Completion>>,
}

impl Operations {
    pub fn new(parent: &impl IsA<gtk::Window>) -> Rc<Self> {
        Self::new_context(parent, true)
    }

    fn new_context(parent: &impl IsA<gtk::Window>, root: bool) -> Rc<Self> {
        let row = ui::hbox(8);
        row.set_widget_name("lumen-operations");
        let spinner = gtk::Spinner::new();
        let status = ui::label("", "muted");
        status.set_widget_name("lumen-operation-status");
        status.set_ellipsize(pango::EllipsizeMode::Middle);
        status.set_single_line_mode(true);
        let volume = ui::label("", "caption");
        let stop = ui::button(tr("Cancel"), "secondary");
        stop.set_widget_name("lumen-operation-cancel");
        let manager = ui::icon_button("folder-download-symbolic", tr("Transfer Manager"));
        manager.set_widget_name("lumen-operations-transfers");
        let more = ui::button("Details", "secondary");
        more.set_widget_name("lumen-operation-details");
        let dismiss = ui::icon_button("window-close-symbolic", "Dismiss Report");
        row.add(&spinner);
        row.pack_start(&status, true, true, 0);
        row.add(&volume);
        row.add(&manager);
        row.add(&more);
        row.add(&stop);
        row.add(&dismiss);
        row.show_all();
        row.set_no_show_all(true);
        row.hide();
        let actions = Rc::new(Self {
            parent: parent.as_ref().downgrade(),
            host: RefCell::default(),
            siblings: RefCell::default(),
            pending_transfer: Cell::default(),
            managed: RefCell::default(),
            reports: RefCell::default(),
            subject: RefCell::default(),
            manager,
            row,
            spinner,
            status,
            volume,
            stop,
            more,
            dismiss,
            details: RefCell::default(),
            prompt: RefCell::default(),
            active: RefCell::default(),
            affected: RefCell::default(),
            departed: RefCell::default(),
            reading: Cell::new(false),
            clipboard: clipboard::Files::new(),
            completed: RefCell::default(),
        });
        actions
            .manager
            .connect_clicked(glib::clone!(@weak actions=>move |_|actions.show_transfers()));
        actions
            .stop
            .connect_clicked(glib::clone!(@weak actions => move |_| actions.cancel()));
        actions
            .dismiss
            .connect_clicked(glib::clone!(@weak actions => move |_| actions.row.hide()));
        actions
            .more
            .connect_clicked(glib::clone!(@weak actions => move |_| {
                glib::spawn_future_local(async move { actions.report_dialog().await });
            }));
        if root {
            parent
                .as_ref()
                .connect_destroy(glib::clone!(@weak actions => move |_| actions.cancel()));
        }
        actions
    }

    pub fn widget(&self) -> gtk::Widget {
        self.row.clone().upcast()
    }

    pub fn connect_completed(&self, f: impl Fn(Report) + 'static) {
        self.completed.replace(Some(Box::new(f)));
    }

    pub(super) fn report(&self, report: Report) {
        if let Some(host) = self.host.borrow().upgrade() {
            host.report(report);
        } else if let Some(callback) = self.completed.borrow().as_ref() {
            callback(report);
        }
    }

    /// The spinner starts after begin installs the token and stops after
    /// finish releases it. Reuse that existing notification for controls
    /// that must remain unavailable for the entire job, including prompts.
    pub(super) fn connect_busy_changed(&self, f: impl Fn() + 'static) {
        self.spinner.connect_active_notify(move |_| f());
    }

    pub fn busy(&self) -> bool {
        self.active.borrow().is_some() || !self.siblings.borrow().is_empty()
    }

    pub fn cancel(&self) {
        let siblings = self.siblings.borrow().clone();
        for other in siblings {
            other.cancel_current();
        }
        self.cancel_current();
    }

    fn cancel_current(&self) {
        if let Some(token) = self.active.borrow().as_ref() {
            token.cancel();
        }
        if self.managed.borrow().upgrade().is_some() {
            transfers::cancelled();
        }
        if self.reading.replace(false) {
            self.finish("Transfer cancelled", String::new());
        } else if self.active.borrow().is_some() {
            self.stop.set_sensitive(false);
            self.status.set_text("Stopping…");
            if let Some(prompt) = self.prompt.borrow().as_ref() {
                prompt.response(gtk::ResponseType::Cancel);
            }
        }
    }

    /// Never drop an active worker in the middle of cleanup. Cancelling
    /// requests a stop, and the completion strip reports what was retained.
    pub fn can_close(self: &Rc<Self>) -> bool {
        if !self.busy() {
            return true;
        }
        if !self.siblings.borrow().is_empty() {
            if let Some(dialog) = self.current_dialog() {
                dialog.present();
            } else {
                self.show_transfers();
            }
            return false;
        }
        if let Some(prompt) = self.prompt.borrow().as_ref() {
            prompt.present();
        } else if let Some(token) = self.active.borrow().clone() {
            glib::spawn_future_local(glib::clone!(@weak self as actions => async move {
                if actions.prompt.borrow().is_some() { return; }
                if actions.current(&token) && actions.confirm_stop().await && actions.current(&token) {
                    actions.cancel();
                }
            }));
        }
        false
    }

    fn current(&self, token: &gio::Cancellable) -> bool {
        self.active.borrow().as_ref() == Some(token)
    }

    pub(super) fn device_gone(&self, root: &Path) {
        self.clipboard.device_gone(root);
        let siblings = self.siblings.borrow().clone();
        for other in siblings {
            other.device_gone(root);
        }
        if self.active.borrow().is_none() {
            return;
        }
        let affected = self.affected.borrow().iter().any(|p| p.starts_with(root));
        if affected {
            if let Some(job) = self.managed.borrow().upgrade() {
                job.flow.disconnected.store(true, Ordering::Relaxed);
            }
            self.cancel_current();
        } else {
            self.departed.borrow_mut().push(root.to_owned());
        }
    }

    pub(super) fn begin(&self, status: &str) -> Option<gio::Cancellable> {
        if self.busy() || self.parent.upgrade().is_none() {
            return None;
        }
        let token = gio::Cancellable::new();
        self.active.replace(Some(token.clone()));
        self.status.set_text(status);
        self.volume.set_text("");
        self.volume.show();
        self.stop.set_sensitive(true);
        self.stop.show();
        self.manager.hide();
        self.more.hide();
        self.dismiss.hide();
        self.spinner.show();
        self.spinner.start();
        self.row.show();
        Some(token)
    }

    pub(super) fn finish(&self, text: &str, details: String) {
        self.active.take();
        self.pending_transfer.set(false);
        self.managed.take();
        self.affected.take();
        self.departed.take();
        // The last item may complete while a close confirmation is open.
        // Dismiss this obsolete question without cancelling a later job.
        if let Some(prompt) = self.prompt.borrow().as_ref() {
            if prompt.widget_name() == "lumen-stop" {
                prompt.response(gtk::ResponseType::Cancel);
            }
        }
        let subject = self.subject.take();
        if let Some(host) = self.host.borrow().upgrade() {
            host.siblings
                .borrow_mut()
                .retain(|other| !std::ptr::eq(other.as_ref(), self));
            host.show_result(subject, text, details);
        } else {
            self.show_result(subject, text, details);
        }
    }

    fn show_result(&self, subject: Option<String>, text: &str, details: String) {
        let (text, details) = if self.busy() || !self.reports.borrow().is_empty() {
            // Keep each batch's summary, including preflight failures that
            // have no details of their own. A later success must not mask it.
            if self.reports.borrow().len() < 32 {
                let mut parts = Vec::new();
                if let Some(subject) = subject {
                    parts.push(subject);
                }
                parts.push(
                    if text.is_empty() {
                        tr("Cancelled")
                    } else {
                        text
                    }
                    .to_owned(),
                );
                if !details.is_empty() {
                    parts.push(details);
                }
                self.reports.borrow_mut().push(parts.join("\n"));
            }
            if self.busy() {
                self.multiple();
                return;
            }
            (
                tr("Review transfer results"),
                self.reports.take().join("\n\n"),
            )
        } else {
            (text, details)
        };
        self.spinner.stop();
        self.spinner.hide();
        self.manager.hide();
        self.stop.hide();
        self.dismiss.show();
        self.more.set_visible(!details.is_empty());
        self.details.replace(details);
        self.status.set_text(text);
        self.volume.set_text("");
        self.row.set_visible(!text.is_empty());
    }

    pub fn copy(self: &Rc<Self>, paths: Vec<PathBuf>) {
        self.offer(paths, None);
    }

    pub fn cut(&self, paths: Vec<PathBuf>, snapshot: Cut) {
        self.offer(paths, Some(snapshot));
    }

    fn offer(&self, paths: Vec<PathBuf>, snapshot: Option<Cut>) {
        if !self.accepts_transfer() {
            return;
        }
        let cut = snapshot.is_some();
        let text = match self.clipboard.offer(&paths, snapshot) {
            Ok(()) => {
                let what = if cut { "move" } else { "copy" };
                format!(
                    "{} ready to {what}  ·  Paste in a destination folder",
                    count(paths.len())
                )
            }
            Err(message) => message.to_owned(),
        };
        if self.busy() {
            self.status.set_text(&text);
        } else {
            self.finish(&text, String::new());
        }
    }

    /// Register the target before asking GTK for any bytes. Removal, close
    /// and the timeout can then cancel a pending drag just like a paste.
    pub(super) fn begin_read(self: &Rc<Self>, dir: &Path) -> Option<gio::Cancellable> {
        let token = self.begin("Reading file selection…")?;
        self.pending_transfer.set(true);
        self.reading.set(true);
        self.affected.replace(vec![dir.to_owned()]);
        // GTK selection owners can disappear without replying. Both a
        // cancelled read and a delayed reply must be inert after a new job.
        glib::timeout_add_local_once(
            Duration::from_secs(8),
            glib::clone!(@weak self as actions, @strong token => move || {
                if actions.current(&token) && actions.reading.replace(false) {
                    actions.finish("No file selection received. Copy the items again.", String::new());
                }
            }),
        );
        Some(token)
    }

    pub fn paste(self: &Rc<Self>, dir: PathBuf, folder_stamp: Stamp) {
        let Some(actions) = self.port() else { return };
        let Some(token) = actions.begin_read(&dir) else {
            return;
        };
        actions.clipboard
            .read(glib::clone!(@weak actions => move |selection| {
                if !actions.current(&token) || !actions.reading.replace(false) { return; }
                match selection {
                    Ok(selection) => {
                        actions.track_sources(&selection.paths);
                        let action = if selection.cut { Action::Move } else { Action::Copy };
                        let owner = selection.cut.then_some(selection.owner);
                        glib::spawn_future_local(async move {
                            let captured = Captured {
                                sources: None,
                                destination: Some((dir.clone(), folder_stamp)),
                            };
                            actions.run(token, action, selection.paths, Some(dir), owner, captured).await;
                        });
                    }
                    Err(message) => actions.finish(message, String::new()),
                }
            }));
    }

    pub(super) fn receive_drop(
        self: &Rc<Self>,
        token: gio::Cancellable,
        paths: Option<Vec<PathBuf>>,
        dir: PathBuf,
        move_items: bool,
        sources: Option<Cut>,
        folder_stamp: Option<Stamp>,
    ) -> bool {
        if !self.current(&token) || !self.reading.replace(false) {
            return false;
        }
        let Some(paths) = paths.filter(|paths| !paths.is_empty()) else {
            self.finish(
                "Drop a smaller selection of local files only.",
                String::new(),
            );
            return false;
        };
        if self
            .departed
            .borrow()
            .iter()
            .any(|root| paths.iter().any(|p| p.starts_with(root)))
        {
            self.finish(
                "The source device disconnected. Drop the files again.",
                String::new(),
            );
            return false;
        }
        self.track_sources(&paths);
        let captured = Captured {
            sources,
            destination: folder_stamp.map(|stamp| (dir.clone(), stamp)),
        };
        let action = if move_items {
            Action::Move
        } else {
            Action::Copy
        };
        glib::spawn_future_local(glib::clone!(@strong self as actions => async move {
            actions.run(token, action, paths, Some(dir), None, captured).await;
        }));
        true
    }

    /// Shelf and second-pane transfers own their selections. Don't change
    /// the user's clipboard or let a stale row move a replacement file.
    /// A move still receives the ordinary destination review.
    pub(super) fn transfer_checked(
        self: &Rc<Self>,
        paths: Vec<PathBuf>,
        dir: PathBuf,
        moving: bool,
        items: Cut,
        folder_stamp: Stamp,
    ) -> bool {
        if paths.is_empty() || paths.iter().any(|p| !items.contains_key(p)) {
            return false;
        }
        let Some(ops) = self.port() else { return false };
        let Some(token) = ops.begin(tr("Preparing…")) else {
            return false;
        };
        ops.pending_transfer.set(true);
        ops.track_sources(&paths);
        ops.affected.borrow_mut().push(dir.clone());
        let captured = Captured {
            sources: Some(items),
            destination: Some((dir.clone(), folder_stamp)),
        };
        let action = if moving { Action::Move } else { Action::Copy };
        glib::spawn_future_local(async move {
            ops.run(token, action, paths, Some(dir), None, captured)
                .await;
        });
        true
    }

    #[cfg(test)]
    pub fn transfer(self: &Rc<Self>, paths: Vec<PathBuf>, dir: PathBuf, move_items: bool) {
        let token = self.begin_read(&dir).unwrap();
        assert!(self.receive_drop(token, Some(paths), dir, move_items, None, None));
    }

    pub fn rename(self: &Rc<Self>, item: (PathBuf, Stamp)) {
        self.selected(Action::Rename, vec![item]);
    }

    pub fn new_file(self: &Rc<Self>, dir: PathBuf, stamp: Stamp) {
        self.selected(Action::NewFile, vec![(dir, stamp)]);
    }

    pub fn new_folder(self: &Rc<Self>, dir: PathBuf, stamp: Stamp) {
        self.selected(Action::NewFolder, vec![(dir, stamp)]);
    }

    pub fn trash(self: &Rc<Self>, items: Vec<(PathBuf, Stamp)>) {
        self.selected(Action::Trash, items);
    }

    fn selected(self: &Rc<Self>, action: Action, items: Vec<(PathBuf, Stamp)>) {
        let paths = items.iter().map(|(path, _)| path.clone()).collect();
        self.start(action, paths, Some(items.into_iter().collect()));
    }

    pub fn restore(self: &Rc<Self>, paths: Vec<PathBuf>) {
        self.start(Action::Restore, paths, None);
    }

    /// The shared backend snapshots the whole home bin. No row paths,
    /// search results or page limits participate in permanent deletion.
    pub(super) fn empty_bin(self: &Rc<Self>, still_here: impl Fn() -> bool + 'static) {
        let Some(token) = self.begin(tr("Checking Recycle Bin…")) else {
            return;
        };
        self.track_sources(&[trash_root()]);
        glib::spawn_future_local(glib::clone!(@strong self as ops => async move {
            let result = crate::tray::trash::plan_empty(&token).await;
            if token.is_cancelled() || !still_here() {
                ops.finish("", String::new());
                return;
            }
            let plan = match result {
                Ok(plan) => plan,
                Err(message) => {
                    ops.finish(message, String::new());
                    return;
                }
            };
            let refresh = if plan.count() == 0 {
                // Another client emptied it between listing and checking.
                // Refresh the stale view without asking a pointless question.
                ops.finish(tr("The Recycle Bin is empty."), String::new());
                true
            } else {
                // No work is running while the user decides. Keep the
                // token reserved, but show a single Cancel in the modal.
                ops.row.hide();
                if !ops.confirm_empty(&plan.question()).await || token.is_cancelled() || !still_here() {
                    ops.finish("", String::new());
                    return;
                }
                ops.status.set_text(tr("Emptying Recycle Bin…"));
                ops.row.show();
                let report = plan.empty(&token).await;
                ops.finish(&report.message, report.details);
                report.changed
            };
            // A cancelled batch may have already changed some items. Keep
            // the report but leave a newly opened tab's selection alone.
            if refresh && still_here() {
                ops.report(Report { changed: true, ..Report::default() });
            }
        }));
    }

    pub(super) fn track_sources(&self, paths: &[PathBuf]) {
        self.affected.borrow_mut().extend_from_slice(paths);
    }

    fn start(self: &Rc<Self>, action: Action, paths: Vec<PathBuf>, sources: Option<Cut>) {
        if paths.is_empty() {
            return;
        }
        let Some(token) = self.begin("Preparing…") else {
            return;
        };
        self.track_sources(&paths);
        let captured = Captured {
            sources,
            destination: None,
        };
        glib::spawn_future_local(glib::clone!(@strong self as actions => async move {
            actions.run(token, action, paths, None, None, captured).await;
        }));
    }

    async fn run(
        self: &Rc<Self>,
        token: gio::Cancellable,
        action: Action,
        paths: Vec<PathBuf>,
        mut target: Option<PathBuf>,
        cut_owner: Option<Weak<clipboard::Offer>>,
        captured: Captured,
    ) {
        if token.is_cancelled() {
            self.finish("Cancelled", String::new());
            return;
        }
        if matches!(action, Action::Copy | Action::Move) {
            self.subject
                .replace(paths.first().map(|p| super::model::basename(p)));
        }
        if action.creating() || action == Action::Rename {
            if action == Action::Rename && paths[0].file_name().and_then(|s| s.to_str()).is_none() {
                self.finish("This name cannot be edited as UTF-8.", String::new());
                return;
            }
            let input = paths[0].clone();
            let Ok(Ok(stamp)) =
                gio::spawn_blocking(move || engine::Stamp::before_name(action, &input)).await
            else {
                self.finish(
                    "The selected item is unavailable. Refresh and try again.",
                    String::new(),
                );
                return;
            };
            if token.is_cancelled() {
                self.finish("", String::new());
                return;
            }
            // Reject a stale row before asking the user to name its
            // replacement. Planning checks these same stamps after review.
            if !captured
                .sources
                .as_ref()
                .and_then(|items| items.get(&paths[0]))
                .is_some_and(|expected| expected.matches(action, stamp))
            {
                self.finish(tr("Item changed. Refresh and try again."), String::new());
                return;
            }
            target = self.name(action, &paths[0]).await;
            if target.is_none() {
                self.finish("", String::new());
                return;
            }
        }
        let check = token.clone();
        let Ok(plans) =
            gio::spawn_blocking(move || engine::plan(action, paths, target, &check)).await
        else {
            self.finish("Could not prepare these items.", String::new());
            return;
        };
        // Include paths resolved by the worker. A symlink in a bookmark or
        // an external URI may have concealed the mount point up to now.
        {
            let mut affected = self.affected.borrow_mut();
            let mut last_parent = None;
            for plan in &plans {
                let Ok(item) = &plan.item else { continue };
                if item.source != plan.input {
                    affected.push(item.source.clone());
                }
                if let Some(parent) = item.target.as_deref().and_then(Path::parent) {
                    if last_parent != Some(parent) {
                        affected.push(parent.to_owned());
                        last_parent = Some(parent);
                    }
                }
            }
            if self
                .departed
                .borrow()
                .iter()
                .any(|root| affected.iter().any(|p| p.starts_with(root)))
            {
                token.cancel();
            }
        }
        if let Some((directory, stamp)) = &captured.destination {
            // An alias or replacement folder introduced while waiting for
            // clipboard data or review must not redirect any part of a batch.
            if plans.iter().any(|plan| {
                plan.item
                    .as_ref()
                    .is_ok_and(|item| !item.targets(directory, *stamp))
            }) {
                self.finish(
                    tr("The destination changed. Choose the folder again."),
                    display(directory),
                );
                return;
            }
        }
        if let Some(stale) = captured
            .sources
            .as_ref()
            .and_then(|items| changed_source(&plans, items))
        {
            if captured.destination.is_some() {
                self.finish(
                    tr("An item changed. Select it again before transferring."),
                    display(stale),
                );
            } else {
                self.finish(tr("Item changed. Refresh and try again."), String::new());
            }
            return;
        }
        // A drag has no clipboard owner. Review its source and destination
        // exactly like another application's request to move cut files.
        let offer = cut_owner.as_ref().and_then(Weak::upgrade);
        let review_move = if let Some(clipboard::Offer::Cut(items)) = offer.as_deref() {
            // A name may have been reused since Cut. Compare the original
            // row's identity with the worker's plan before any item moves.
            // Item::perform checks once more after any conflict prompt.
            if changed_source(&plans, items).is_some() {
                self.finish("A cut item changed. Select the items again.", String::new());
                return;
            }
            false
        } else {
            action == Action::Move
        };
        drop(offer);
        if token.is_cancelled()
            || ((matches!(action, Action::Trash | Action::Restore) || review_move)
                && !self.confirm(action, &plans).await)
        {
            self.finish("", String::new());
            return;
        }
        if let Some((directory, expected)) = captured.destination.filter(|_| review_move) {
            // The review can stay open indefinitely. Abort the batch before
            // the first move if the destination changed while it was open.
            // Item::perform checks again after later conflict prompts.
            let check = directory.clone();
            let current = gio::spawn_blocking(move || {
                expected.same_directory(&check)
                    && check.canonicalize().is_ok_and(|path| path == check)
            })
            .await;
            if !matches!(current, Ok(true)) {
                self.finish(
                    tr("The destination changed. Choose the folder again."),
                    display(&directory),
                );
                return;
            }
        }
        // Reserve the home bin only after confirmation. Keep one lock
        // across the whole restore batch, including Item::perform's final
        // identity check and every ktrash6 process. Otherwise an Empty
        // from the tray could remove part of a directory being restored.
        let bin_lock = if action == Action::Restore && plans.iter().any(|plan| plan.item.is_ok()) {
            match BinLock::acquire().await {
                Ok(lock) => Some(lock),
                Err(message) => {
                    self.finish(message, String::new());
                    return;
                }
            }
        } else {
            None
        };
        let total = plans.len();
        let bytes = Arc::new(AtomicU64::new(0));
        let managed = match Job::schedule(self, &token, &plans, bytes.clone()) {
            Ok(job) => job,
            Err(Error::Failed(message)) => {
                self.finish(tr(&message), String::new());
                return;
            }
            Err(_) => {
                self.finish(tr("Could not start the transfer worker."), String::new());
                return;
            }
        };
        if let Some(job) = &managed {
            self.managed.replace(Rc::downgrade(job));
            self.manager.show();
        }
        // Only the main operation owns a visible strip. The manager
        // already samples every job, including jobs in the same window.
        let timer = (managed.is_some() && self.host.borrow().upgrade().is_none()).then(|| {
            let mut previous = 0;
            glib::timeout_add_local(
                Duration::from_millis(260),
                glib::clone!(@strong bytes, @strong self.volume as label => move || {
                    let transferred = bytes.load(Ordering::Relaxed);
                    if transferred!=previous && label.is_mapped() {
                        label.set_text(&glib::format_size(transferred));
                        previous=transferred;
                    }
                    glib::ControlFlow::Continue
                }),
            )
        });
        let mut batch = Batch::default();
        let mut decision = None;
        for (index, plan) in plans.into_iter().enumerate() {
            if let Some(job) = &managed {
                job.item(index + 1);
            }
            let name = plan.input.file_name().unwrap_or_default().to_string_lossy();
            self.status.set_text(&format!(
                "{}  ·  {} of {total}  ·  {}",
                action.present(),
                index + 1,
                clean(&name)
            ));
            let result = match plan.item {
                _ if token.is_cancelled() => Err(Error::Cancelled),
                Ok(item) => {
                    let item = Arc::new(item);
                    let result = self
                        .process(
                            item.clone(),
                            &token,
                            &bytes,
                            &mut decision,
                            total - index - 1,
                            bin_lock.as_ref(),
                        )
                        .await;
                    // Other windows can already act on this item while the
                    // next transfer or conflict prompt is still in progress.
                    match (action, &result) {
                        (
                            Action::Move | Action::Rename,
                            Ok(Output::Created(to) | Output::MovedAcrossVolumes(to)),
                        ) => {
                            super::tags::relocate(&[(item.source.clone(), to.clone())]);
                            super::shelf::retire(std::iter::once(&item.source));
                        }
                        (Action::Trash, Ok(Output::Trashed)) => {
                            super::shelf::retire(std::iter::once(&item.source));
                        }
                        _ => (),
                    }
                    result
                }
                Err(error) => Err(error),
            };
            batch.record(plan.input, result);
        }
        drop(bin_lock);
        if let Some(timer) = timer {
            timer.remove();
        }
        if let Some(owner) = cut_owner {
            self.clipboard.consume(&owner, &batch.remaining);
        }
        if let Some(job) = managed {
            if job.flow.cleanup_pending.load(Ordering::Relaxed) {
                batch.details.push(tr("Lumen could not safely remove every temporary file. Check hidden .lumen- folders at the destination.").to_owned());
            }
            job.finish(&batch);
        }
        let status = batch.status(action);
        self.finish(&status, batch.details.join("\n\n"));
        self.report(batch.report);
    }

    async fn process(
        &self,
        item: Arc<Item>,
        token: &gio::Cancellable,
        bytes: &Arc<AtomicU64>,
        decision: &mut Option<Choice>,
        remaining: usize,
        bin_lock: Option<&BinLock>,
    ) -> Result<Output> {
        let managed = self.managed.borrow().upgrade();
        let mut resolution = if matches!(decision, Some(Choice::KeepBoth)) {
            Resolution::KeepBoth
        } else {
            Resolution::Ask
        };
        loop {
            let job = item.clone();
            let policy = resolution.clone();
            let result = transfers::execute(managed.as_deref(), token, bytes, move |progress| {
                job.perform_transfer(&policy, progress)
            })
            .await;
            if result.is_ok() {
                if let (Resolution::Replace(review), Some(path)) = (&resolution, &item.target) {
                    super::tags::relocate(&[(path.clone(), review.backup.clone())]);
                    super::shelf::retire(std::iter::once(path));
                }
            }
            match result {
                Ok(Output::Restore(url, path)) => {
                    engine::checkpoint(token)?;
                    let lock = bin_lock.ok_or_else(|| engine::failed("Trash unavailable."))?;
                    lock.restore(&url).await.map_err(|_| {
                        engine::failed(
                            "Restore failed. Check the original folder and KDE’s ktrash6 helper.",
                        )
                    })?;
                    return Ok(Output::Created(path));
                }
                Err(Error::Conflict) if !matches!(resolution, Resolution::KeepBoth) => {
                    if matches!(decision, Some(Choice::Skip)) {
                        return Err(Error::Skip);
                    }
                    engine::checkpoint(token)?;
                    if let Some(job) = &managed {
                        // A pause can cross the worker's conflict reply.
                        // Resume explicitly before asking for a decision.
                        job.ready().await?;
                        job.review(true);
                    }
                    let (choice, apply) = self.conflict(&item, remaining).await;
                    if let Some(job) = &managed {
                        job.review(false);
                    }
                    if apply && matches!(choice, Choice::KeepBoth | Choice::Skip) {
                        *decision = Some(choice.clone());
                    }
                    match choice {
                        Choice::KeepBoth => resolution = Resolution::KeepBoth,
                        Choice::Rename(name) => resolution = Resolution::Rename(name),
                        Choice::Replace(approval) => resolution = Resolution::Replace(approval),
                        Choice::Skip => return Err(Error::Skip),
                        Choice::Cancel => {
                            token.cancel();
                            return Err(Error::Cancelled);
                        }
                    }
                }
                other => return other,
            }
        }
    }
}

fn count(n: usize) -> String {
    if n == 1 {
        "1 item".to_owned()
    } else {
        format!("{n} items")
    }
}

/// Keep aggregate counts exact even when the details pane reaches its
/// display limit. A failed move never disappears from the cut selection.
#[derive(Default)]
struct Batch {
    report: Report,
    done: usize,
    skipped: usize,
    cancelled: usize,
    failed: usize,
    copied_only: usize,
    retired: usize,
    remaining: Vec<PathBuf>,
    details: Vec<String>,
}

impl Batch {
    fn record(&mut self, input: PathBuf, result: Result<Output>) {
        let problem = match result {
            Ok(Output::MovedAcrossVolumes(path)) => {
                self.retired += 1;
                self.done += 1;
                self.report.created.push(path);
                self.report.changed = true;
                return;
            }
            Ok(Output::Created(path)) => {
                self.report.created.push(path);
                self.done += 1;
                self.report.changed = true;
                return;
            }
            Ok(Output::Trashed) => {
                self.done += 1;
                self.report.changed = true;
                return;
            }
            Ok(Output::CopiedOnly(path, reason)) => {
                self.copied_only += 1;
                self.report.created.push(path);
                self.report.changed = true;
                Some(reason)
            }
            Err(Error::Skip) => {
                self.skipped += 1;
                None
            }
            Err(Error::Covered) => {
                self.skipped += 1;
                return;
            }
            Err(Error::Cancelled) => {
                self.cancelled += 1;
                None
            }
            Err(Error::Failed(message)) => Some(message),
            Err(Error::Conflict) => Some("A file already exists here.".into()),
            Ok(Output::Restore(..)) => Some("Restore did not finish.".into()),
        };
        if let Some(problem) = problem {
            self.failed += 1;
            if self.failed <= 30 {
                self.details
                    .push(format!("{}\n{}", display(&input), clean(&problem)));
            } else if self.failed == 31 {
                self.details
                    .push("Only the first 30 errors are shown.".into());
            }
        }
        self.remaining.push(input);
    }

    fn status(&self, action: Action) -> String {
        let mut parts = Vec::new();
        if self.done > 0 {
            parts.push(format!("{}  ·  {}", action.past(), count(self.done)));
        }
        if self.skipped > 0 {
            parts.push(format!("{} skipped", self.skipped));
        }
        if self.retired > 0 {
            let noun = if self.retired == 1 {
                "original"
            } else {
                "originals"
            };
            parts.push(format!("{} {noun} in Trash", self.retired));
        }
        if self.copied_only > 0 {
            parts.push(format!("{} copied only", self.copied_only));
        }
        if self.failed > self.copied_only {
            parts.push(format!("{} failed", self.failed - self.copied_only));
        }
        if self.cancelled > 0 {
            parts.push(format!("{} cancelled", self.cancelled));
        }
        parts.join("  ·  ")
    }
}
