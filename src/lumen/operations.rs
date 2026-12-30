//! Window-owned file actions. Each gesture captures absolute paths at the
//! time of the gesture. Navigating elsewhere cannot retarget a pending
//! confirmation, an asynchronous paste or an in-flight copy.
//!
//! A window runs one batch at a time. Only a small counter crosses from a
//! worker to the progress strip. There is no polling while the window is idle.

mod clipboard;
mod copy_tree;
mod dialogs;
mod engine;
#[cfg(test)]
mod integration;
mod manifest;
#[cfg(test)]
mod tests;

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

/// The owner decides whether to refresh and select outputs. Outputs are
/// absolute paths so a different open tab will never select a namesake.
#[derive(Default)]
pub struct Report {
    pub created: Vec<PathBuf>,
    pub changed: bool,
}

struct Transfer {
    sources: Cut,
    directory: PathBuf,
    folder_stamp: Stamp,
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
pub(super) struct TrashPaths {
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

fn display(path: &Path) -> String {
    clean(&path.to_string_lossy())
}

fn clean(value: &str) -> String {
    value
        .chars()
        .map(|c| if engine::invisible(c) { '�' } else { c })
        .collect()
}

type Completion = Box<dyn Fn(Report)>;

pub struct Operations {
    parent: glib::WeakRef<gtk::Window>,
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
        let more = ui::button("Details", "secondary");
        more.set_widget_name("lumen-operation-details");
        let dismiss = ui::icon_button("window-close-symbolic", "Dismiss Report");
        row.add(&spinner);
        row.pack_start(&status, true, true, 0);
        row.add(&volume);
        row.add(&more);
        row.add(&stop);
        row.add(&dismiss);
        row.show_all();
        row.set_no_show_all(true);
        row.hide();
        let actions = Rc::new(Self {
            parent: parent.as_ref().downgrade(),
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
        parent
            .as_ref()
            .connect_destroy(glib::clone!(@weak actions => move |_| actions.cancel()));
        actions
    }

    pub fn widget(&self) -> gtk::Widget {
        self.row.clone().upcast()
    }

    pub fn connect_completed(&self, f: impl Fn(Report) + 'static) {
        self.completed.replace(Some(Box::new(f)));
    }

    pub(super) fn report(&self, report: Report) {
        if let Some(callback) = self.completed.borrow().as_ref() {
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
        self.active.borrow().is_some()
    }

    pub fn cancel(&self) {
        if let Some(token) = self.active.borrow().as_ref() {
            token.cancel();
        }
        if self.reading.replace(false) {
            self.finish("Transfer cancelled", String::new());
        } else if self.busy() {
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
        if !self.busy() {
            return;
        }
        let affected = self.affected.borrow().iter().any(|p| p.starts_with(root));
        if affected {
            self.cancel();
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
        self.stop.set_sensitive(true);
        self.stop.show();
        self.more.hide();
        self.dismiss.hide();
        self.spinner.show();
        self.spinner.start();
        self.row.show();
        Some(token)
    }

    pub(super) fn finish(&self, text: &str, details: String) {
        self.active.take();
        self.affected.take();
        self.departed.take();
        // The last item may complete while a close confirmation is open.
        // Dismiss this obsolete question without cancelling a later job.
        if let Some(prompt) = self.prompt.borrow().as_ref() {
            if prompt.widget_name() == "lumen-stop" {
                prompt.response(gtk::ResponseType::Cancel);
            }
        }
        self.spinner.stop();
        self.spinner.hide();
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
        if self.busy() {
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
        self.finish(&text, String::new());
    }

    /// Register the target before asking GTK for any bytes. Removal, close
    /// and the timeout can then cancel a pending drag just like a paste.
    pub(super) fn begin_read(self: &Rc<Self>, dir: &Path) -> Option<gio::Cancellable> {
        let token = self.begin("Reading file selection…")?;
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

    pub fn paste(self: &Rc<Self>, dir: PathBuf) {
        let Some(token) = self.begin_read(&dir) else {
            return;
        };
        self.clipboard
            .read(glib::clone!(@weak self as actions => move |selection| {
                if !actions.current(&token) || !actions.reading.replace(false) { return; }
                match selection {
                    Ok(selection) => {
                        actions.track_sources(&selection.paths);
                        let action = if selection.cut { Action::Move } else { Action::Copy };
                        let owner = selection.cut.then_some(selection.owner);
                        glib::spawn_future_local(async move {
                            actions.run(token, action, selection.paths, Some(dir), owner, None).await;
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
        let action = if move_items {
            Action::Move
        } else {
            Action::Copy
        };
        glib::spawn_future_local(glib::clone!(@strong self as actions => async move {
            actions.run(token, action, paths, Some(dir), None, None).await;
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
        let Some(token) = self.begin(tr("Preparing…")) else {
            return false;
        };
        self.track_sources(&paths);
        self.affected.borrow_mut().push(dir.clone());
        let captured = Transfer {
            sources: items,
            directory: dir.clone(),
            folder_stamp,
        };
        let action = if moving { Action::Move } else { Action::Copy };
        glib::spawn_future_local(glib::clone!(@strong self as ops => async move {
            ops.run(token, action, paths, Some(dir), None, Some(captured)).await;
        }));
        true
    }

    #[cfg(test)]
    pub fn transfer(self: &Rc<Self>, paths: Vec<PathBuf>, dir: PathBuf, move_items: bool) {
        let token = self.begin_read(&dir).unwrap();
        assert!(self.receive_drop(token, Some(paths), dir, move_items));
    }

    pub fn rename(self: &Rc<Self>, path: PathBuf) {
        self.start(Action::Rename, vec![path], None);
    }

    pub fn new_file(self: &Rc<Self>, dir: PathBuf) {
        self.start(Action::NewFile, vec![dir], None);
    }

    pub fn new_folder(self: &Rc<Self>, dir: PathBuf) {
        self.start(Action::NewFolder, vec![dir], None);
    }

    pub fn trash(self: &Rc<Self>, paths: Vec<PathBuf>) {
        self.start(Action::Trash, paths, None);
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

    fn start(self: &Rc<Self>, action: Action, paths: Vec<PathBuf>, target: Option<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        let Some(token) = self.begin("Preparing…") else {
            return;
        };
        self.track_sources(&paths);
        self.affected.borrow_mut().extend(target.iter().cloned());
        glib::spawn_future_local(glib::clone!(@strong self as actions => async move {
            actions.run(token, action, paths, target, None, None).await;
        }));
    }

    async fn run(
        &self,
        token: gio::Cancellable,
        action: Action,
        paths: Vec<PathBuf>,
        mut target: Option<PathBuf>,
        cut_owner: Option<Weak<clipboard::Offer>>,
        captured: Option<Transfer>,
    ) {
        if token.is_cancelled() {
            self.finish("Cancelled", String::new());
            return;
        }
        let mut before_name = None;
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
            before_name = Some(stamp);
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
        if before_name.is_some_and(|stamp| {
            plans[0]
                .item
                .as_ref()
                .is_ok_and(|item| !item.matches_name_prompt(stamp))
        }) {
            self.finish(
                "The selected item changed. Refresh and try again.",
                String::new(),
            );
            return;
        }
        if let Some(transfer) = &captured {
            // An alias or a replacement folder introduced during review
            // must not send any part of the batch to a different location.
            if plans.iter().any(|plan| {
                plan.item
                    .as_ref()
                    .is_ok_and(|item| !item.targets(&transfer.directory, transfer.folder_stamp))
            }) {
                self.finish(
                    tr("The destination changed. Choose the folder again."),
                    display(&transfer.directory),
                );
                return;
            }
            if let Some(stale) = plans.iter().find(|plan| {
                plan.item.as_ref().is_ok_and(|item| {
                    item.source != plan.input
                        || !transfer
                            .sources
                            .get(&plan.input)
                            .is_some_and(|stamp| item.matches_name_prompt(*stamp))
                })
            }) {
                self.finish(
                    tr("An item changed. Select it again before transferring."),
                    display(&stale.input),
                );
                return;
            }
        }
        // A drag has no clipboard owner. Review its source and destination
        // exactly like another application's request to move cut files.
        let offer = cut_owner.as_ref().and_then(Weak::upgrade);
        let review_move = if let Some(clipboard::Offer::Cut(items)) = offer.as_deref() {
            // A name may have been reused since Cut. Compare the original
            // row's identity with the worker's plan before any item moves.
            // Item::perform checks once more after any conflict prompt.
            if plans.iter().any(|plan| {
                plan.item.as_ref().is_ok_and(|item| {
                    !items
                        .get(&plan.input)
                        .is_some_and(|stamp| item.matches_name_prompt(*stamp))
                })
            }) {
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
        if let Some(transfer) = captured.filter(|_| review_move) {
            // The review can stay open indefinitely. Abort the batch before
            // the first move if the destination changed while it was open.
            // Item::perform checks again after later conflict prompts.
            let check = transfer.directory.clone();
            let expected = transfer.folder_stamp;
            let current = gio::spawn_blocking(move || {
                expected.same_directory(&check)
                    && check.canonicalize().is_ok_and(|path| path == check)
            })
            .await;
            if !matches!(current, Ok(true)) {
                self.finish(
                    tr("The destination changed. Choose the folder again."),
                    display(&transfer.directory),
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
        let timer = glib::timeout_add_local(
            Duration::from_millis(125),
            glib::clone!(@strong bytes, @strong self.volume as label => move || {
                let transferred = bytes.load(Ordering::Relaxed);
                if transferred > 0 { label.set_text(&glib::format_size(transferred)); }
                glib::ControlFlow::Continue
            }),
        );
        let mut batch = Batch::default();
        let mut decision = None;
        for (index, plan) in plans.into_iter().enumerate() {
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
        timer.remove();
        if let Some(owner) = cut_owner {
            self.clipboard.consume(&owner, &batch.remaining);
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
        let mut keep = matches!(decision, Some(Choice::KeepBoth));
        loop {
            let job = item.clone();
            let cancel = token.clone();
            let bytes = bytes.clone();
            let result = gio::spawn_blocking(move || job.perform(keep, &cancel, &bytes))
                .await
                .map_err(|_| engine::failed("The file worker stopped."))?;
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
                Err(Error::Conflict) if !keep => {
                    if matches!(decision, Some(Choice::Skip)) {
                        return Err(Error::Skip);
                    }
                    let (choice, apply) = self.conflict(&item, remaining).await;
                    if apply {
                        *decision = Some(choice);
                    }
                    match choice {
                        Choice::KeepBoth => keep = true,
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
