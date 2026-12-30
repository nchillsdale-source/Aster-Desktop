//! File analysis is explicitly requested and read-only. A dialog owns its
//! job. Closing it or its parent stops the worker without blocking GTK.
mod files;
mod results;
#[cfg(test)]
mod tests;
mod walk;
pub(super) use walk::Root;

use super::{operations::Stamp, view, Browser};
use crate::{locale::tr, ui};
use gtk::prelude::*;
use std::{
    path::PathBuf,
    rc::Rc,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
        Arc,
    },
    time::Duration,
};

type Result<T> = std::result::Result<T, &'static str>;

#[derive(Default)]
struct Progress {
    stopped: AtomicBool,
    items: AtomicU64,
    bytes: AtomicU64,
}
impl Progress {
    fn check(&self) -> Result<()> {
        if self.stopped.load(Relaxed) {
            Err("Cancelled")
        } else {
            Ok(())
        }
    }
    fn visited(&self, count: u64) {
        self.items.store(count, Relaxed);
    }
    fn read(&self, length: u64) {
        self.bytes.fetch_add(length, Relaxed);
    }
    fn bytes(&self) -> u64 {
        self.bytes.load(Relaxed)
    }
    fn describe(&self, total: Option<usize>) -> String {
        let count = self.items.load(Relaxed);
        let files = match total {
            Some(total) => tr("File {number} of {total}")
                .replace("{number}", &count.max(1).to_string())
                .replace("{total}", &total.to_string()),
            None if count == 1 => tr("1 entry scanned").into(),
            None => tr("{count} entries scanned").replace("{count}", &count.to_string()),
        };
        format!(
            "{}  ·  {}",
            files,
            tr("{size} read").replace("{size}", &glib::format_size(self.bytes()))
        )
    }
}

enum Job {
    Usage(PathBuf, Option<Stamp>),
    Duplicates(PathBuf, Option<Stamp>),
    Checksums(Vec<files::Selected>),
}

enum Report {
    Usage(walk::Tree),
    Duplicates(files::Matches),
    Checksums(Vec<files::FileResult>),
}

impl Job {
    fn run(self, hidden: bool, progress: &Progress) -> Result<Report> {
        progress.check()?;
        match self {
            Self::Usage(path, expected) => {
                let (_, tree) = walk::collect(path, expected, hidden, progress)?;
                Ok(Report::Usage(tree.measure(progress)?))
            }
            Self::Duplicates(path, expected) => {
                let (root, tree) = walk::collect(path, expected, hidden, progress)?;
                Ok(Report::Duplicates(files::duplicates(
                    root,
                    tree,
                    progress,
                    files::READ_LIMIT,
                )?))
            }
            Self::Checksums(files) => Ok(Report::Checksums(files::checksums(files, progress)?)),
        }
    }
}

pub(super) fn usage(browser: &Rc<Browser>, folder: PathBuf) {
    scan(browser, folder, Job::Usage);
}

pub(super) fn duplicates(browser: &Rc<Browser>, folder: PathBuf) {
    scan(browser, folder, Job::Duplicates);
}

fn scan(browser: &Rc<Browser>, folder: PathBuf, job: fn(PathBuf, Option<Stamp>) -> Job) {
    let (path, expected) = if folder == browser.folder() {
        (
            browser.physical(&folder),
            browser.listing.borrow().folder_stamp,
        )
    } else if let Some((path, stamp)) = browser
        .captured_items(&[folder])
        .and_then(|mut rows| rows.pop())
    {
        (path, Some(stamp))
    } else {
        browser.notice(tr(walk::UNAVAILABLE));
        return;
    };
    launch(browser, job(path, expected));
}

pub(super) fn checksum(browser: &Rc<Browser>, files: Vec<PathBuf>) {
    if files.is_empty() || files.len() > 400 {
        browser.notice(tr("Choose up to 400 files."));
        return;
    }
    let Some(selection) = browser.captured_items(&files) else {
        browser.notice(tr(walk::UNAVAILABLE));
        return;
    };
    let files = selection
        .into_iter()
        .map(|(path, stamp)| files::Selected { path, stamp })
        .collect();
    launch(browser, Job::Checksums(files));
}

fn launch(browser: &Rc<Browser>, job: Job) {
    let Some(parent) = browser.window.upgrade() else {
        return;
    };
    if browser.trash() {
        browser.notice(tr(
            "Restore items before using them outside the Recycle Bin.",
        ));
        return;
    }
    let (title, id, icon, total) = match &job {
        Job::Usage(..) => (
            "Disk Usage",
            "lumen-disk-usage",
            "drive-harddisk-symbolic",
            None,
        ),
        Job::Duplicates(..) => (
            "Find Duplicates",
            "lumen-duplicates",
            "edit-find-symbolic",
            None,
        ),
        Job::Checksums(files) => (
            "Checksums",
            "lumen-checksums",
            "security-high-symbolic",
            Some(files.len()),
        ),
    };
    let dialog = view::dialog(
        &parent,
        tr(title),
        icon,
        if total.is_some() {
            (698, 495)
        } else {
            (650, 460)
        },
        &[(tr("Cancel"), gtk::ResponseType::Close)],
    );
    dialog.set_widget_name(id);
    let body = ui::vbox(10);
    body.set_margin(6);
    let working = ui::hbox(12);
    working.set_valign(gtk::Align::Center);
    working.set_halign(gtk::Align::Center);
    let spinner = gtk::Spinner::new();
    spinner.start();
    working.add(&spinner);
    let progress = Arc::new(Progress::default());
    let status = ui::paragraph(&progress.describe(total), "muted");
    status.set_widget_name("lumen-inspect-working");
    working.add(&status);
    body.pack_start(&working, true, true, 0);
    dialog.content_area().pack_start(&body, true, true, 0);

    let stop = progress.clone();
    dialog.connect_destroy(move |_| stop.stopped.store(true, Relaxed));
    dialog.connect_response(|window, response| {
        if response != gtk::ResponseType::DeleteEvent {
            window.close()
        }
    });
    dialog.show_all();
    dialog.present();
    let meter = progress.clone();
    let weak_status = status.downgrade();
    glib::timeout_add_local(Duration::from_millis(170), move || {
        let Some(status) = weak_status.upgrade().filter(|_| meter.check().is_ok()) else {
            return glib::ControlFlow::Break;
        };
        status.set_text(&meter.describe(total));
        glib::ControlFlow::Continue
    });
    let owner = Rc::downgrade(browser);
    let weak = dialog.downgrade();
    let hidden = browser.prefs.borrow().hidden;
    glib::MainContext::default().spawn_local(async move {
        let task = progress.clone();
        let result = gio::spawn_blocking(move || job.run(hidden, &task)).await;
        if progress.check().is_err() {
            return;
        }
        let Some(dialog) = weak.upgrade() else { return };
        let Some(browser) = owner.upgrade().filter(|b| !b.closed.get()) else {
            return;
        };
        body.remove(&working);
        if let Some(button) = dialog
            .widget_for_response(gtk::ResponseType::Close)
            .and_then(|w| w.downcast::<gtk::Button>().ok())
        {
            button.set_label(tr("Close"));
        }
        match result.unwrap_or(Err("Analysis stopped unexpectedly. Try a smaller folder.")) {
            Err(error) => {
                body.add(&ui::paragraph(tr(error), "warning"));
                body.show_all();
            }
            Ok(report) => results::present(&dialog, &body, &browser, report),
        }
    });
}
