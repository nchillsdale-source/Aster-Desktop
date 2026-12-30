//! A folder browser for ZIP and TAR archives. Navigation and search work
//! entirely on a checked inventory. Nothing is written until the user
//! explicitly requests extraction to a new, named folder.
mod catalog;
mod extract;
#[cfg(test)]
mod tests;
mod viewer;

use super::{operations, preview, tools, view, Browser};
use crate::{locale::tr, ui};
use catalog::Archive;
use gtk::{prelude::*, ResponseType};
use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::{Rc, Weak},
    sync::Arc,
};

type Result<T> = std::result::Result<T, &'static str>;

pub(super) fn supported(path: &Path) -> bool {
    catalog::suffix(path).is_some()
}

pub(super) fn show(browser: &Rc<Browser>, path: PathBuf) {
    open(browser, path, Mode::Browse);
}

/// The menu uses the current page's metadata only. The worker reopens
/// and validates the captured source before enabling extraction.
pub(super) fn extract_action(
    browser: &Rc<Browser>,
    menu: &gtk::Popover,
    paths: &Rc<Vec<PathBuf>>,
    guard: &Rc<tools::Guard>,
) -> Option<gtk::Button> {
    let [path] = paths.as_slice() else {
        return None;
    };
    if !browser.visible_entry(path).is_some_and(|e| {
        !e.folder && !e.link && e.kind != "Special" && (1..=catalog::MAX_TOTAL).contains(&e.size)
    }) {
        return None;
    }
    let action = crate::launcher::actions::action(
        menu,
        "folder-new-symbolic",
        tr("Extract…"),
        glib::clone!(@weak browser, @strong paths, @strong guard => move || {
            if !browser.operations.busy()
                && guard.valid(&browser, &paths, false)
                && browser.allowed(tools::Tool::Archive, &paths, false)
            {
                open(&browser, paths[0].clone(), Mode::Extract);
            }
        }),
    );
    action.set_widget_name("lumen-menu-extract");
    action.set_sensitive(!browser.operations.busy());
    Some(action)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Browse,
    Extract,
}

fn open(browser: &Rc<Browser>, path: PathBuf, mode: Mode) -> Option<Rc<Viewer>> {
    let Some((source, expected)) = browser
        .captured_items(&[path])
        .and_then(|mut rows| rows.pop())
        .filter(|(source, _)| supported(source))
    else {
        browser.notice(tr("Select a ZIP or TAR archive outside the Recycle Bin."));
        return None;
    };
    let parent = browser.window.upgrade()?;
    let dialog = match mode {
        Mode::Browse => {
            let dialog = view::dialog(
                &parent,
                tr("Browse Archive"),
                "package-x-generic-symbolic",
                (670, 510),
                &[
                    (tr("Close"), ResponseType::Close),
                    (tr("Extract Selected"), ResponseType::Apply),
                    (tr("Extract All"), ResponseType::Accept),
                ],
            );
            dialog.set_widget_name("lumen-archive");
            dialog.set_modal(false);
            dialog
        }
        Mode::Extract => {
            let dialog = view::dialog(
                &parent,
                tr("Extract Archive"),
                "package-x-generic-symbolic",
                (480, -1),
                &[
                    (tr("Cancel"), ResponseType::Cancel),
                    (tr("Extract"), ResponseType::Accept),
                ],
            );
            dialog.set_widget_name("lumen-extract");
            dialog.set_default_response(ResponseType::Accept);
            if let Some(button) = dialog.widget_for_response(ResponseType::Accept) {
                button.style_context().add_class("primary");
            }
            dialog
        }
    };
    let this = Viewer::build(browser, &dialog, &source, mode);
    this.bind(&dialog);
    this.read(source, expected);
    dialog.show_all();
    if let Some(nav) = &this.navigation {
        nav.search.grab_focus();
    } else {
        this.destination.grab_focus();
        // Keep the parent path intact when typing a new folder name.
        let path = this.destination.text();
        if let Some((parent, _)) = path.rsplit_once('/') {
            this.destination
                .select_region(parent.chars().count() as i32 + 1, -1);
        }
    }
    Some(this)
}

struct Viewer {
    owner: Weak<Browser>,
    window: glib::WeakRef<gtk::Dialog>,
    loading: preview::Cancel,
    job: RefCell<Option<gio::Cancellable>>,
    archive: RefCell<Option<Arc<Archive>>>,
    body: gtk::Box,
    navigation: Option<Rc<Navigation>>,
    destination: gtk::Entry,
    status: gtk::Label,
    spinner: gtk::Spinner,
}

// The right-click shortcut shares inventory validation, destination
// handling and the entire extraction job without building a file table.
struct Navigation {
    folder: RefCell<PathBuf>,
    page: Cell<usize>,
    path: gtk::Label,
    search: gtk::SearchEntry,
    up: gtk::Button,
    table: gtk::TreeView,
    store: gtk::ListStore,
    page_label: gtk::Label,
    prev: gtk::Button,
    next: gtk::Button,
}

impl Viewer {
    fn read(self: &Rc<Self>, source: PathBuf, expected: operations::Stamp) {
        let weak = Rc::downgrade(self);
        let cancel = self.loading.clone();
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(move || {
                catalog::inspect(source, expected, &cancel).map(Arc::new)
            })
            .await
            .unwrap_or(Err(catalog::INVALID));
            let Some(this) = weak.upgrade() else { return };
            this.spinner.stop();
            this.spinner.hide();
            match result {
                Ok(archive) => this.present_inventory(archive),
                Err(reason) => this.status.set_text(tr(reason)),
            }
        });
    }

    fn start(self: &Rc<Self>, all: bool) {
        if self.job.borrow().is_some() {
            return;
        }
        let Some(archive) = self
            .archive
            .borrow()
            .clone()
            .filter(|a| !a.nodes.is_empty())
        else {
            return;
        };
        let Some(browser) = self.owner.upgrade().filter(|b| !b.closed.get()) else {
            return;
        };
        let output = match extract::target(&self.destination.text()) {
            Ok(target) => target,
            Err(reason) => {
                self.status.set_text(tr(reason));
                self.destination.grab_focus();
                return;
            }
        };
        let selected = if all {
            None
        } else {
            let Some(nav) = &self.navigation else { return };
            let items = nav.selected(&archive);
            if items.is_empty() {
                return;
            }
            Some(items)
        };
        let ops = browser.operations.clone();
        let Some(token) = ops.begin(tr("Extracting…")) else {
            self.status
                .set_text(tr("Wait for the current file operation to finish."));
            return;
        };
        ops.track_sources(&[archive.source.clone(), output.clone()]);
        let cancel = preview::Cancel::default();
        let signal = cancel.clone();
        token.connect_cancelled(move |_| signal.stop());
        self.job.replace(Some(token.clone()));
        self.busy(true);
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let target = output.clone();
            let result =
                gio::spawn_blocking(move || extract::extract(&archive, selected, &target, &cancel))
                    .await
                    .unwrap_or(Err(catalog::INVALID));
            let state = weak.upgrade();
            if let Some(this) = &state {
                this.job.take();
            }
            match result {
                Ok(()) => {
                    let details = super::model::display(&output);
                    ops.finish(tr("Extracted to a new folder"), details);
                    ops.report(operations::Report {
                        created: vec![output],
                        changed: true,
                    });
                    if let Some(dialog) = state.and_then(|s| s.window.upgrade()) {
                        dialog.close();
                    }
                }
                Err(reason) => {
                    let reason = tr(if token.is_cancelled() {
                        catalog::CANCELLED
                    } else {
                        reason
                    });
                    ops.finish(reason, String::new());
                    if let Some(this) = state {
                        this.busy(false);
                        this.status.set_text(reason);
                        this.destination.grab_focus();
                    }
                }
            }
        });
    }
}
