//! Resolve visible folder sizes after the list appears. Reuse verified
//! totals across listings until a change in their subtree invalidates them.
mod cache;
#[cfg(test)]
mod integration;
mod measure;
pub(crate) mod session;
mod watch;

use super::{listing::PAGE, model::Entry, preview::Cancel, views::Mode, Browser, Order};
use crate::locale::tr;
use gtk::prelude::*;
use measure::Batch;
use std::{
    cell::{Cell, RefCell},
    cmp::Ordering,
    rc::Rc,
    sync::LazyLock,
    time::{Duration, Instant},
};

// Keep automatic walks out of the pool used by interactive folder loads.
// Each pane can own at most one outstanding job, even after cancellation
// if a slow device is still inside a kernel call.
static WORKERS: LazyLock<Option<glib::ThreadPool>> =
    LazyLock::new(|| glib::ThreadPool::shared(Some(2)).ok());

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Total {
    Bytes(u64),
    Unknown,
    Limit,
}

impl Total {
    fn text(self) -> String {
        match self {
            Self::Bytes(bytes) => glib::format_size(bytes).into(),
            Self::Unknown => tr("Unknown").into(),
            Self::Limit => tr("Limit").into(),
        }
    }

    pub(super) fn hint(self) -> String {
        match self {
            Self::Bytes(_) => tr("Folder size · {size} including subfolders and hidden files")
                .replace("{size}", &self.text()),
            Self::Unknown => tr(
                "Folder size unavailable. Some files may be inaccessible or on a different drive.",
            )
            .into(),
            Self::Limit => tr("This folder exceeds the automatic scan limit.").into(),
        }
    }
}

impl Entry {
    // Keep the worker's kind stable for sorting and internal checks.
    // Only the GTK thread has the current display-language preference.
    pub(super) fn kind_text(&self) -> &str {
        if self.folder {
            tr("Folder")
        } else {
            &self.kind
        }
    }

    pub(super) fn size_text(&self, enabled: bool) -> String {
        if self.link || (self.folder && !enabled) {
            "—".into()
        } else if self.folder {
            self.folder_size
                .map_or_else(|| tr("Counting…").into(), Total::text)
        } else {
            glib::format_size(self.size).into()
        }
    }
}

#[derive(Default)]
pub(super) struct State {
    pub(super) enabled: Cell<bool>,
    pub(super) wait_for_idle: Cell<bool>,
    delay: Cell<Option<glib::SourceId>>,
    running: RefCell<Option<Cancel>>,
    sort_started: Cell<Option<Instant>>,
    counted_prefix: Cell<usize>,
}

impl State {
    pub(super) fn cancel(&self) {
        self.wait_for_idle.set(false);
        if let Some(source) = self.delay.take() {
            source.remove();
        }
        if let Some(job) = self.running.borrow().as_ref() {
            job.stop();
        }
        self.sort_started.set(None);
        self.counted_prefix.set(0);
    }

    // A worker may finish only part of a batch. Skip only the contiguous
    // totals actually published, never the rows merely sent to a worker.
    // Cache hits and visible rows can arrive ahead of the rest of the list.
    fn pending_folders(&self, folders: &[Entry]) -> std::ops::Range<usize> {
        let mut first = self.counted_prefix.get().min(folders.len());
        while first < folders.len() && folders[first].folder_size.is_some() {
            first += 1;
        }
        self.counted_prefix.set(first);
        first..folders.len()
    }
}

// Leave unavailable totals last in either direction. The original folder
// prefix is in natural-name order, so a stable sort also resolves ties.
fn compare(a: Option<Total>, b: Option<Total>, descending: bool) -> Ordering {
    match (a, b) {
        (Some(Total::Bytes(a)), Some(Total::Bytes(b))) => {
            if descending {
                b.cmp(&a)
            } else {
                a.cmp(&b)
            }
        }
        (Some(Total::Bytes(_)), _) => Ordering::Less,
        (_, Some(Total::Bytes(_))) => Ordering::Greater,
        _ => Ordering::Equal,
    }
}

impl Browser {
    pub(super) fn show_folder_sizes(self: &Rc<Self>, enabled: bool) {
        if self.folder_sizes.enabled.replace(enabled) != enabled {
            cache::observe(self, enabled);
            if self.loaded.get() {
                self.refresh();
            }
        }
    }

    pub(super) fn restore_folder_sizes(&self, place: &super::Place, listing: &mut super::Listing) {
        if !self.folder_sizes.enabled.get() || listing.folder_stamp.is_none() {
            return;
        }
        cache::fill(place, listing);
        let prefs = self.prefs.borrow();
        if prefs.order == Order::Size {
            let folders = listing.entries.partition_point(|e| e.folder);
            let entries = &mut listing.entries[..folders];
            if entries.iter().all(|e| e.folder_size.is_some()) {
                entries.sort_by(|a, b| compare(a.folder_size, b.folder_size, prefs.descending));
            }
        }
    }

    fn needs_sizes(&self) -> bool {
        self.folder_sizes.enabled.get()
            && self.loaded.get()
            && !self.closed.get()
            && self.current.borrow().is_none()
            && self.view.root.is_mapped()
            && !self.trash()
            && (matches!(self.views.get().mode, Mode::Details | Mode::Tiles)
                || self.prefs.borrow().order == Order::Size)
    }

    pub(super) fn schedule_folder_sizes(self: &Rc<Self>) {
        let state = &self.folder_sizes;
        if !self.needs_sizes() || state.running.borrow().is_some() {
            return;
        }
        if let Some(source) = state.delay.take() {
            source.remove();
        }
        // Give downloads a chance to settle. Repeated monitor refreshes
        // would otherwise restart a recursive scan every 230 ms. Keep
        // navigation, explicit refresh and scrolling responsive.
        let millis = if state.wait_for_idle.get() { 550 } else { 90 };
        let delay = glib::timeout_add_local_once(
            Duration::from_millis(millis),
            glib::clone!(@weak self as browser => move || {
                browser.folder_sizes.delay.take();
                browser.folder_sizes.wait_for_idle.set(false);
                browser.next_folder_sizes();
            }),
        );
        state.delay.set(Some(delay));
    }

    fn next_folder_sizes(self: &Rc<Self>) {
        if !self.needs_sizes()
            || session::resuming()
            || self.reload.borrow().is_some()
            || self.folder_sizes.running.borrow().is_some()
        {
            return;
        }
        let listing = self.listing.borrow();
        let Some(expected) = listing.folder_stamp else {
            return;
        };
        let folders = listing.entries.partition_point(|e| e.folder);
        let sorting = self.prefs.borrow().order == Order::Size;
        let offset = PAGE * self.page.get();
        let rows = self.visible_rows().map_or(0..0, |range| {
            let first = (*range.start()).max(0) as usize;
            let end = (*range.end()).max(0) as usize + 1;
            offset + first..(offset + end).min(folders)
        });
        // Only an explicit Size sort requires folders beyond the viewport.
        let others = if sorting {
            self.folder_sizes
                .pending_folders(&listing.entries[..folders])
        } else {
            0..0
        };
        let items: Vec<_> = rows
            .clone()
            .chain(others.filter(|i| !rows.contains(i)))
            .filter(|&i| listing.entries[i].folder_size.is_none())
            .take(48)
            .map(|i| {
                let entry = &listing.entries[i];
                (i, self.physical(&entry.path), entry.stamp)
            })
            .collect();
        drop(listing);
        let state = &self.folder_sizes;
        if items.is_empty() {
            if sorting && state.sort_started.take().is_some() {
                self.finish_folder_sort(folders, false);
            }
            return;
        }
        if sorting {
            let started = state.sort_started.get().unwrap_or_else(Instant::now);
            if started.elapsed() > Duration::from_secs(30) {
                state.sort_started.set(None);
                self.finish_folder_sort(folders, true);
                return;
            }
            state.sort_started.set(Some(started));
        }
        let indices = items.iter().map(|i| i.0).collect::<Vec<_>>();
        let batch = Batch {
            parent: self.physical(&self.folder()),
            expected,
            items,
        };
        let job = Cancel::default();
        let token = job.clone();
        state.running.replace(Some(job.clone()));
        let owner = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let mut record = if job.stopped() { None } else { cache::begin() };
            let tracking = record.is_some();
            let work = WORKERS
                .as_ref()
                // Even many short-lived windows cannot pile up a backlog
                // behind a disconnected disk. Overload yields Unknown.
                .filter(|pool| pool.unprocessed() < 16)
                .and_then(|pool| {
                    pool.push_future(move || {
                        let rows = batch.measure(&token, record.as_mut());
                        (rows, record)
                    })
                    .ok()
                });
            let results = match work {
                Some(future) => future.await.ok(),
                None => None,
            };
            let results = if let Some((results, record)) = results {
                cache::finish(record);
                Some(results)
            } else {
                if tracking {
                    cache::clear();
                }
                None
            };
            let Some(browser) = owner.upgrade() else {
                return;
            };
            browser.folder_sizes.running.take();
            if job.stopped() {
                browser.schedule_folder_sizes();
                return;
            }
            browser.publish_folder_sizes(
                results
                    .unwrap_or_else(|| indices.into_iter().map(|i| (i, Total::Unknown)).collect()),
            );
            browser.next_folder_sizes();
        });
    }

    fn publish_folder_sizes(&self, results: Vec<(usize, Total)>) {
        let offset = self.page.get() * PAGE;
        let tabs = self.tabs.borrow();
        let place = &tabs[self.active.get()].place;
        for (i, total) in results {
            let mut listing = self.listing.borrow_mut();
            let Some(entry) = listing.entries.get_mut(i) else {
                continue;
            };
            entry.folder_size = Some(total);
            if !(offset..offset + PAGE).contains(&i) {
                continue;
            }
            let size = total.text();
            let (_, tip) = self.tags.row(place, entry);
            let details = format!("{size} · {}", entry.kind_text());
            drop(listing);
            let model = &self.view.model;
            if let Some(iter) = model.iter_nth_child(None, (i - offset) as i32) {
                model.set(&iter, &[(2, &size), (5, &tip), (6, &details)]);
            }
        }
    }

    fn finish_folder_sort(self: &Rc<Self>, folders: usize, limited: bool) {
        // Reorder exactly once, never under the pointer after every result.
        self.remember_for_reflow();
        let mut listing = self.listing.borrow_mut();
        let entries = &mut listing.entries[..folders];
        if limited {
            for entry in entries.iter_mut() {
                entry.folder_size.get_or_insert(Total::Limit);
            }
        }
        let descending = self.prefs.borrow().descending;
        let cmp = |a: &Entry, b: &Entry| compare(a.folder_size, b.folder_size, descending);
        if !limited && entries.is_sorted_by(|a, b| !cmp(a, b).is_gt()) {
            return;
        }
        entries.sort_by(cmp);
        let tabs = self.tabs.borrow();
        if let Some(first) = tabs[self.active.get()].place.selected.first() {
            if let Some(index) = entries.iter().position(|e| &e.path == first) {
                self.page.set(index / PAGE);
            }
        }
        drop(tabs);
        drop(listing);
        self.render();
    }
}

#[cfg(test)]
mod tests {
    use super::{compare, Total::*};

    #[test]
    fn size_sort_resumes_after_partial_batches_and_resets_on_navigation() {
        let root = tempfile::tempdir().unwrap();
        for name in ["a", "b", "c", "d"] {
            std::fs::create_dir(root.path().join(name)).unwrap();
        }
        let mut entries = crate::lumen::tests::scan(root.path())
            .run(&std::sync::atomic::AtomicBool::new(false))
            .unwrap()
            .entries;
        let state = super::State::default();
        entries[0].folder_size = Some(Bytes(12));
        entries[2].folder_size = Some(Bytes(34));
        assert_eq!(state.pending_folders(&entries), 1..4);
        // Queuing work alone must not advance the cursor.
        assert_eq!(state.pending_folders(&entries), 1..4);
        entries[1].folder_size = Some(Unknown);
        assert_eq!(state.pending_folders(&entries), 3..4);
        entries[3].folder_size = Some(Limit);
        assert!(state.pending_folders(&entries).is_empty());
        state.cancel();
        entries[0].folder_size = None;
        assert_eq!(state.pending_folders(&entries), 0..4);
    }

    #[test]
    fn sorts_numeric_totals_with_unavailable_last_in_both_directions() {
        let mut sizes = [
            Some(Unknown),
            Some(Bytes(10)),
            Some(Limit),
            Some(Bytes(0)),
            Some(Bytes(3)),
        ];
        for descending in [false, true] {
            sizes.sort_by(|&a, &b| compare(a, b, descending));
            let expected = if descending { [10, 3, 0] } else { [0, 3, 10] };
            assert_eq!(sizes[..3], expected.map(|v| Some(Bytes(v))));
            assert_eq!(sizes[3..], [Some(Unknown), Some(Limit)]);
        }
    }
}
