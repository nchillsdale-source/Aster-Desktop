//! Shared by all windows, panes and listings. Only GTK owns the index and
//! drains the queue. Workers can add watches while walking pinned objects,
//! but cannot block a cache hit or publish an incomplete measurement.
#[cfg(test)]
mod tests;

use super::{watch, Browser, Total};
use crate::lumen::{model::Listing, operations::Stamp, Place};
use gtk::prelude::WidgetExt;
use serde::{Deserialize, Serialize};
use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap, HashSet},
    fs::File,
    hash::{DefaultHasher, Hash, Hasher},
    os::fd::{AsRawFd, OwnedFd},
    path::Path,
    rc::{Rc, Weak},
    sync::{Arc, Mutex},
};

// Bound both the number of totals and their combined watch memberships.
// A tree beyond this budget can still be counted, just not reused.
const MAX_TOTALS: usize = 2048;
const MAX_WATCHES: usize = 16_384;

#[derive(Clone, Copy, Eq, PartialEq, Hash, Serialize, Deserialize)]
struct Key {
    stamp: Stamp,
    at: u64,
}

impl Key {
    fn new(stamp: Stamp, path: &Path) -> Self {
        let mut hash = DefaultHasher::new();
        path.hash(&mut hash);
        Self {
            stamp,
            at: hash.finish(),
        }
    }

    fn listed(place: &Place, entry: &super::Entry) -> Self {
        // A normal (non-alias) listing already owns the physical paths.
        if place.resolved.is_none() {
            Self::new(entry.stamp, &entry.path)
        } else {
            Self::new(entry.stamp, &place.physical(&entry.path))
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Saved {
    key: Key,
    bytes: u64,
    ids: Vec<i32>,
    used: u64,
}

/// Each recording tracks its registrations until it returns to GTK.
/// Taking the list at shutdown closes it to further registrations.
type Registrations = Arc<Mutex<Option<Vec<i32>>>>;

/// The worker returns every ID, even for a failed or cancelled count. A
/// new registration may have reused another folder's watch (e.g. when
/// one pane shows Projects and the other shows Projects/Studio).
pub(super) struct Recording {
    queue: Arc<OwnedFd>,
    started: u64,
    ids: Vec<i32>,
    rows: Vec<Saved>,
    discard: Vec<i32>,
    full: bool,
    registrations: Registrations,
}

impl Recording {
    fn new(queue: Arc<OwnedFd>, index: &mut Index) -> Self {
        let registrations = Arc::new(Mutex::new(Some(Vec::new())));
        index.pending.push(registrations.clone());
        Self {
            queue,
            started: index.clock,
            ids: vec![],
            rows: vec![],
            discard: vec![],
            full: true,
            registrations,
        }
    }

    fn register(&self, pin: &File, directory: bool) -> Option<i32> {
        // Never hold this across a tree walk. Only the worker and the
        // final nonblocking handoff touch this recording's own list.
        let mut guard = self.registrations.lock().ok()?;
        let ids = guard.as_mut()?;
        if ids.len() >= MAX_WATCHES {
            return None;
        }
        let id = watch::add(&self.queue, pin, directory)?;
        ids.push(id);
        Some(id)
    }

    pub fn watch(&mut self, pin: &File, directory: bool) {
        if !self.full {
            return;
        }
        if let Some(id) = self.register(pin, directory) {
            self.ids.push(id);
        } else {
            self.full = false;
        }
    }

    pub fn finish(&mut self, path: &Path, stamp: Stamp, total: Total) {
        if let Total::Bytes(bytes) = total {
            if self.full && !self.ids.is_empty() {
                self.rows.push(Saved {
                    key: Key::new(stamp, path),
                    bytes,
                    ids: std::mem::take(&mut self.ids),
                    used: 0,
                });
            }
        }
        self.discard.append(&mut self.ids);
        self.full = true;
    }
}

#[derive(Default)]
struct Index {
    entries: HashMap<Key, Saved>,
    // A size sort can insert tens of thousands of totals. Keep the oldest
    // one ready for eviction without scanning every cached row on GTK.
    usage: BTreeMap<u64, Key>,
    clock: u64,
    watches: usize,
    pending: Vec<Registrations>,
    changed: HashMap<i32, u64>,
    retired: HashSet<i32>,
}

impl Index {
    fn remove(&mut self, key: Key) {
        if let Some(old) = self.entries.remove(&key) {
            self.usage.remove(&old.used);
            self.watches -= old.ids.len();
            self.retired.extend(old.ids);
        }
    }

    fn insert(&mut self, mut row: Saved) {
        self.remove(row.key);
        while self.entries.len() >= MAX_TOTALS || self.watches + row.ids.len() > MAX_WATCHES {
            let Some((_, &old)) = self.usage.first_key_value() else {
                return;
            };
            self.remove(old);
        }
        self.clock += 1;
        row.used = self.clock;
        self.watches += row.ids.len();
        self.usage.insert(row.used, row.key);
        self.entries.insert(row.key, row);
    }

    fn fill(&mut self, place: &Place, listing: &mut Listing) {
        if self.entries.is_empty() {
            return;
        }
        for e in listing.entries.iter_mut().take_while(|e| e.folder) {
            let key = Key::listed(place, e);
            if let Some(hit) = self.entries.get_mut(&key) {
                self.usage.remove(&hit.used);
                self.clock += 1;
                hit.used = self.clock;
                self.usage.insert(hit.used, key);
                e.folder_size = Some(Total::Bytes(hit.bytes));
            }
        }
    }

    fn watches_for(&self, keys: impl IntoIterator<Item = Key>) -> HashSet<i32> {
        keys.into_iter()
            .filter_map(|key| self.entries.get(&key))
            .flat_map(|row| row.ids.iter().copied())
            .collect()
    }

    fn invalidate(&mut self, ids: HashSet<i32>) -> HashSet<Stamp> {
        if ids.is_empty() {
            return HashSet::new();
        }
        let keys: Vec<_> = self
            .entries
            .values()
            .filter(|row| row.ids.iter().any(|id| ids.contains(id)))
            .map(|row| row.key)
            .collect();
        if !self.pending.is_empty() {
            // Another drive can keep an unrelated worker pending. Record
            // *when* the write happened so a later clean walk on the same
            // kernel watch can still publish its updated count.
            self.clock += 1;
            self.changed
                .extend(ids.into_iter().map(|id| (id, self.clock)));
        }
        for key in &keys {
            self.remove(*key);
        }
        keys.into_iter().map(|k| k.stamp).collect()
    }

    fn complete(&mut self, record: Recording) -> HashSet<Stamp> {
        self.pending
            .retain(|w| !Arc::ptr_eq(w, &record.registrations));
        self.retired.extend(record.discard);
        let mut stale = HashSet::new();
        for row in record.rows {
            if row.ids.iter().any(|id| {
                self.changed
                    .get(id)
                    .is_some_and(|&when| when > record.started)
            }) {
                stale.insert(row.key.stamp);
                self.retired.extend(row.ids);
            } else {
                self.insert(row);
            }
        }
        stale
    }

    // A worker stuck on a drive can keep retirement deferred indefinitely.
    // Rotate the queue under churn instead of accumulating unbounded IDs.
    fn within_budget(&self) -> bool {
        self.changed.len() <= MAX_WATCHES && self.retired.len() <= MAX_WATCHES
    }

    /// Preserve finished totals even when another drive has a stalled
    /// walk. Never wait for a syscall at shutdown. If a registration is
    /// in progress or cleanup would exceed budget, discard the handoff.
    fn seal(&mut self, queue: &OwnedFd) -> Option<()> {
        for registrations in self.pending.drain(..) {
            self.retired.extend(registrations.try_lock().ok()?.take()?);
            if self.retired.len() > MAX_WATCHES {
                return None;
            }
        }
        self.collect(queue);
        Some(())
    }

    fn collect(&mut self, queue: &OwnedFd) {
        // Do not remove an ID another worker may have just acquired but
        // not reported yet. Kernel IDs are shared by overlapping walks.
        if !self.pending.is_empty() {
            return;
        }
        self.changed.clear();
        if self.retired.is_empty() {
            return;
        }
        for row in self.entries.values() {
            for id in &row.ids {
                self.retired.remove(id);
            }
        }
        for id in self.retired.drain() {
            watch::remove(queue, id);
        }
    }
}

struct Cache {
    queue: Arc<OwnedFd>,
    index: Index,
    source: Option<glib::SourceId>,
}

impl Drop for Cache {
    fn drop(&mut self) {
        if let Some(id) = self.source.take() {
            id.remove();
        }
    }
}

thread_local! {
    static ACTIVE: RefCell<Option<Cache>> = const { RefCell::new(None) };
    static VIEWS: RefCell<Vec<Weak<Browser>>> = const { RefCell::new(vec![]) };
    // The first listing is usable before the parked queue arrives. Keep
    // bounded identities for any explicit F5 requests during that gap.
    static REFRESHED: RefCell<Vec<Key>> = const { RefCell::new(vec![]) };
}

pub(super) fn observe(browser: &Rc<Browser>, enabled: bool) {
    VIEWS.with_borrow_mut(|views| {
        views.retain(|b| b.strong_count() > 0 && b.as_ptr() != Rc::as_ptr(browser));
        if enabled {
            views.push(Rc::downgrade(browser));
        }
    });
    if !enabled {
        clear();
    }
}

pub(super) fn clear() {
    ACTIVE.with_borrow_mut(|slot| *slot = None);
}

impl Browser {
    /// Explicit Refresh also repairs a change made without a directory
    /// event, such as a write through a newly created external hard link.
    /// Keep unrelated caches and sleeping drives out of the recount.
    pub(in crate::lumen) fn recount_folder_sizes(&self) {
        if !self.folder_sizes.enabled.get() || !self.loaded.get() || self.trash() {
            return;
        }
        let changed = ACTIVE.with_borrow_mut(|slot| {
            let listing = self.listing.borrow();
            let tabs = self.tabs.borrow();
            let place = &tabs[self.active.get()].place;
            let keys = listing
                .entries
                .iter()
                .take_while(|e| e.folder)
                .map(|e| Key::listed(place, e));
            if super::session::resuming() {
                REFRESHED.with_borrow_mut(|pending| {
                    let remaining = (MAX_TOTALS + 1).saturating_sub(pending.len());
                    pending.extend(keys.take(remaining));
                });
                return None;
            }
            let cache = slot.as_mut()?;
            let watches = cache.index.watches_for(keys);
            let stale = cache.index.invalidate(watches);
            cache.index.collect(&cache.queue);
            Some(stale)
        });
        if let Some(stale) = changed {
            notify(Some(stale));
        }
    }
}

fn notify(changed: Option<HashSet<Stamp>>) {
    if changed.as_ref().is_some_and(HashSet::is_empty) {
        return;
    }
    VIEWS.with_borrow(|views| {
        for b in views.iter().filter_map(Weak::upgrade) {
            if b.closed.get() || !b.loaded.get() || !b.view.root.get_visible() {
                continue;
            }
            if b.listing
                .borrow()
                .entries
                .iter()
                .take_while(|e| e.folder)
                .any(|e| changed.as_ref().is_none_or(|s| s.contains(&e.stamp)))
            {
                b.schedule_reload();
            }
        }
    });
}

// Drain before lookup and after every scan as well as on readability.
// This closes both the queued-but-not-dispatched window and the race
// between the first directory read and publishing the final total.
fn sync() {
    let changed = ACTIVE.with_borrow_mut(|slot| {
        let Some(cache) = slot.as_mut() else {
            return Some(HashSet::new());
        };
        let ids = watch::drain(&cache.queue)?;
        let changed = cache.index.invalidate(ids);
        cache.index.collect(&cache.queue);
        cache.index.within_budget().then_some(changed)
    });
    if changed.is_none() {
        clear();
    }
    notify(changed);
}

impl Cache {
    fn listen(queue: OwnedFd, index: Index) -> Self {
        let source =
            glib::source::unix_fd_add_local(queue.as_raw_fd(), glib::IOCondition::IN, |_, _| {
                sync();
                glib::ControlFlow::Continue
            });
        Self {
            queue: Arc::new(queue),
            index,
            source: Some(source),
        }
    }
}

pub(super) fn fill(place: &Place, listing: &mut Listing) {
    sync();
    ACTIVE.with_borrow_mut(|slot| {
        if let Some(cache) = slot {
            cache.index.fill(place, listing);
        }
    });
}

pub(super) fn begin() -> Option<Recording> {
    sync();
    ACTIVE.with_borrow_mut(|slot| {
        if slot.is_none() {
            *slot = Some(Cache::listen(watch::open()?, Index::default()));
        }
        let cache = slot.as_mut()?;
        Some(Recording::new(cache.queue.clone(), &mut cache.index))
    })
}

pub(super) fn finish(record: Option<Recording>) {
    let Some(record) = record else { return };
    sync();
    let stale = ACTIVE.with_borrow_mut(|slot| {
        let cache = slot
            .as_mut()
            .filter(|c| Arc::ptr_eq(&record.queue, &c.queue))?;
        let stale = cache.index.complete(record);
        cache.index.collect(&cache.queue);
        if !cache.index.within_budget() {
            *slot = None;
        }
        Some(stale)
    });
    if let Some(stale) = stale {
        notify(Some(stale));
    }
}

// The same queue follows the totals across Lumen launches. Never accept
// detached bytes without that live queue, or overwrite a newer walk.
pub(super) fn snapshot() -> Option<(OwnedFd, Vec<u8>)> {
    sync();
    // Detach the old GLib reader before handing off. The next process
    // must see every write occurring after this snapshot.
    let mut cache = ACTIVE.take()?;
    let index = &mut cache.index;
    if index.entries.is_empty() {
        return None;
    }
    index.seal(&cache.queue)?;
    let rows: Vec<_> = index
        .usage
        .values()
        .map(|key| &index.entries[key])
        .collect();
    Some((
        cache.queue.try_clone().ok()?,
        serde_json::to_vec(&rows).ok()?,
    ))
}

fn decode(bytes: &[u8]) -> Option<Index> {
    let rows = serde_json::from_slice::<Vec<Saved>>(bytes).ok()?;
    if rows.is_empty() || rows.len() > MAX_TOTALS {
        return None;
    }
    let mut index = Index::default();
    for row in rows {
        if row.ids.is_empty()
            || row.ids.iter().any(|&id| id < 0)
            || row.ids.len() + index.watches > MAX_WATCHES
            || index.entries.contains_key(&row.key)
        {
            return None;
        }
        index.insert(row);
    }
    Some(index)
}

pub(super) fn resume(queue: OwnedFd, bytes: &[u8]) {
    let refreshed = REFRESHED.take();
    if refreshed.len() > MAX_TOTALS {
        return; // Incomplete refresh record. Discard the old cache.
    }
    let Some(mut index) = decode(bytes) else {
        return;
    };
    let Some(mut ids) = watch::drain(&queue) else {
        return;
    };
    ids.extend(index.watches_for(refreshed));
    index.invalidate(ids);
    if index.entries.is_empty() {
        return;
    }
    index.collect(&queue);
    ACTIVE.with_borrow_mut(|slot| {
        if slot.is_none() {
            *slot = Some(Cache::listen(queue, index));
        }
    });
}

// Only recursive measurements wait for the bounded reply. A pane may
// already be interactive by then. Populate its model in place without
// re-listing the folder, resetting the scroll position or losing focus.
pub(super) fn session_ready() {
    // Also release pending keys when the shell had no cache to return.
    REFRESHED.take();
    let views: Vec<_> = VIEWS.with_borrow(|all| all.iter().filter_map(Weak::upgrade).collect());
    for browser in views {
        if browser.closed.get()
            || !browser.loaded.get()
            || browser.current.borrow().is_some()
            || browser.trash()
            || !browser.folder_sizes.enabled.get()
        {
            continue;
        }
        let hits = ACTIVE.with_borrow_mut(|slot| {
            let cache = slot.as_mut()?;
            let mut listing = browser.listing.borrow_mut();
            listing.folder_stamp?;
            let tabs = browser.tabs.borrow();
            let place = &tabs[browser.active.get()].place;
            cache.index.fill(place, &mut listing);
            Some(
                listing
                    .entries
                    .iter()
                    .take_while(|e| e.folder)
                    .enumerate()
                    .filter_map(|(i, e)| e.folder_size.map(|total| (i, total)))
                    .collect::<Vec<_>>(),
            )
        });
        if let Some(hits) = hits.filter(|h| !h.is_empty()) {
            browser.publish_folder_sizes(hits);
            if browser.prefs.borrow().order == super::Order::Size {
                browser
                    .folder_sizes
                    .sort_started
                    .set(Some(std::time::Instant::now()));
            }
        }
        browser.schedule_folder_sizes();
    }
}
