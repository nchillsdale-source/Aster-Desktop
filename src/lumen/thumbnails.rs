//! Replace visible file icons after the list has settled. GTK owns the
//! model and all pixbufs. A worker receives one checked path and stamp,
//! never a GTK object, a whole directory or a list of off-screen files.
use super::{icons, listing::PAGE, operations::Stamp, preview, thumbnail_settings, Browser};
use crate::locale::tr;
use gdk_pixbuf::{Colorspace, InterpType, Pixbuf};
use gtk::prelude::*;
use std::{
    cell::{Cell, RefCell},
    collections::{HashSet, VecDeque},
    ops::RangeInclusive,
    path::PathBuf,
    rc::Rc,
    time::Duration,
};

#[cfg(test)]
mod tests;

// Source frames get a separate 1.125 MiB budget (32 × 96 px RGBA).
// Cache a failed decode as well, so scrolling back does not retry it.
const CACHE_LIMIT: usize = 32;

// GtkListStore also owns the square pixbuf displayed in each row. Keep a
// small buffer on either side of the viewport to avoid repainting when
// scrolling back and forth across a boundary. Never decode ahead of it.
const ROW_MARGIN: i32 = 8;

struct Cached {
    path: PathBuf,
    stamp: Stamp,
    picture: Option<Pixbuf>,
}

#[derive(Default)]
pub(super) struct Thumbnails {
    enabled: Cell<bool>,
    watch: RefCell<Option<gio::FileMonitor>>,
    delay: RefCell<Option<glib::SourceId>>,
    // A row number is meaningful for exactly one rendering of a page.
    visited: RefCell<HashSet<i32>>,
    // Only successful replacements need to return to their shared type icon.
    displayed: RefCell<Vec<i32>>,
    cancel: RefCell<preview::Cancel>,
    busy: Cell<bool>,
    cache: RefCell<VecDeque<Cached>>,
}

impl Thumbnails {
    pub(super) fn enabled(&self) -> bool {
        self.enabled.get()
    }

    pub(super) fn reset(&self) {
        if let Some(source) = self.delay.take() {
            source.remove();
        }
        self.cancel.take().stop();
        self.visited.borrow_mut().clear();
        self.displayed.borrow_mut().clear();
        // Keep busy until the old worker actually exits. Flipping through
        // folders must never create multiple decoder jobs in this window.
    }

    /// F5 is an explicit retry, including after a missing codec was
    /// installed. Ordinary folder notifications keep the negative cache
    /// so one unreadable image cannot start a helper on every change.
    pub(super) fn retry_misses(&self) {
        self.reset();
        self.cache
            .borrow_mut()
            .retain(|entry| entry.picture.is_some());
    }

    pub(super) fn close(&self) {
        self.reset();
        self.cache.borrow_mut().clear();
        if let Some(monitor) = self.watch.take() {
            monitor.cancel();
        }
    }
}

/// Center the whole frame, including portrait photos, on a transparent
/// square exactly the size of a type icon. Swapping it in cannot resize
/// rows, reset the preview divider or change a drag target mid-gesture.
fn square(source: Pixbuf, size: icons::Size) -> Option<Pixbuf> {
    let edge = size as i32;
    if source.width() == edge && source.height() == edge {
        return Some(source);
    }
    let square = Pixbuf::new(Colorspace::Rgb, true, 8, edge, edge)?;
    square.fill(0);
    let scale = f64::from(edge) / f64::from(source.width().max(source.height()));
    let w = (f64::from(source.width()) * scale).round().max(1.) as i32;
    let h = (f64::from(source.height()) * scale).round().max(1.) as i32;
    let (x, y) = ((edge - w) / 2, (edge - h) / 2);
    source.composite(
        &square,
        x,
        y,
        w,
        h,
        x.into(),
        y.into(),
        scale,
        scale,
        InterpType::Bilinear,
        255,
    );
    Some(square)
}

impl Browser {
    pub(super) fn connect_thumbnails(self: &Rc<Self>) {
        let watch = thumbnail_settings::watch(glib::clone!(@weak self as browser => move |value| {
            browser.apply_thumbnails(value);
        }));
        self.thumbnails.watch.replace(watch);
        self.thumbnails.enabled.set(thumbnail_settings::enabled());
        for view in [&self.view.details, &self.view.tiles] {
            let scroll = view.vadjustment();
            scroll.connect_value_changed(glib::clone!(@weak self as browser => move |_| {
                browser.schedule_thumbnails();
            }));
            scroll.connect_changed(glib::clone!(@weak self as browser => move |_| {
                browser.schedule_thumbnails();
            }));
            view.connect_map(
                glib::clone!(@weak self as browser => move |_| browser.schedule_thumbnails()),
            );
        }
    }

    pub(super) fn save_thumbnails(self: &Rc<Self>, enabled: bool) {
        if thumbnail_settings::set_enabled(enabled).is_ok() {
            self.apply_thumbnails(enabled);
        } else {
            self.notice(tr("Could not save thumbnail settings."));
        }
    }

    fn apply_thumbnails(self: &Rc<Self>, enabled: bool) {
        if self.closed.get() || self.thumbnails.enabled.replace(enabled) == enabled {
            return;
        }
        if enabled {
            self.schedule_thumbnails();
        } else {
            self.thumbnails.reset();
            self.thumbnails.cache.borrow_mut().clear();
            // Restore each type icon through the normal renderer without
            // rescanning, losing the selection or reloading its preview.
            if !self.listing.borrow().entries.is_empty() {
                self.remember();
                self.render();
            }
        }
    }

    pub(super) fn schedule_thumbnails(self: &Rc<Self>) {
        let state = &self.thumbnails;
        if !state.enabled()
            || self.closed.get()
            || self.rendering.get()
            || self.trash()
            || self.listing.borrow().entries.is_empty()
        {
            return;
        }
        // Scroll and resize bursts should settle before we pick the first
        // file. Subsequent jobs re-check the visible range independently.
        if let Some(source) = state.delay.take() {
            source.remove();
        }
        let source = glib::timeout_add_local_once(
            Duration::from_millis(85),
            glib::clone!(@weak self as browser => move || {
                browser.thumbnails.delay.take();
                browser.next_thumbnail(true);
            }),
        );
        state.delay.replace(Some(source));
    }

    fn thumbnail_rows(&self) -> Option<RangeInclusive<i32>> {
        let view = &self.view;
        let (start, end) = if view.icons.is_mapped() {
            view.icons.visible_range()?
        } else if view.table.is_mapped() {
            view.table.visible_range()?
        } else {
            return None;
        };
        Some(*start.indices().first()?..=*end.indices().first()?)
    }

    /// Restore just the offscreen icons. Rebuilding the whole model would
    /// interrupt selection, scrolling and the preview pane. Keep failed and
    /// ineligible rows visited until the page changes or an explicit retry.
    fn trim_thumbnails(&self, rows: &RangeInclusive<i32>) {
        let keep = (rows.start() - ROW_MARGIN)..=(rows.end() + ROW_MARGIN);
        let model = &self.view.model;
        let offset = self.page.get() * PAGE;
        let size = self.views.get().size();
        self.thumbnails.displayed.borrow_mut().retain(|row| {
            if keep.contains(row) {
                return true;
            }
            self.thumbnails.visited.borrow_mut().remove(row);
            let icon = self
                .listing
                .borrow()
                .entries
                .get(offset + *row as usize)
                .map(|e| e.icon);
            if let (Some(icon), Some(iter)) = (icon, model.iter_nth_child(None, *row)) {
                let fallback = self.icons.borrow_mut().get(icon, size);
                model.set_value(&iter, 0, &fallback.to_value());
            }
            false
        });
    }

    fn candidate(&self, rows: &mut RangeInclusive<i32>) -> Option<(i32, PathBuf, Stamp)> {
        let listing = self.listing.borrow();
        let offset = self.page.get() * PAGE;
        let mut visited = self.thumbnails.visited.borrow_mut();
        for row in rows {
            if !visited.insert(row) {
                continue;
            }
            let entry = listing.entries.get(offset + usize::try_from(row).ok()?)?;
            if !entry.folder
                && !entry.link
                && entry.size > 0
                && preview::thumbnail_candidate(&entry.path)
            {
                return Some((row, self.physical(&entry.path), entry.stamp));
            }
        }
        None
    }

    fn show_thumbnail(&self, row: i32, picture: Option<Pixbuf>) {
        let Some(picture) = picture else { return };
        let model = &self.view.model;
        let Some(iter) = model.iter_nth_child(None, row) else {
            return;
        };
        if let Some(image) = square(picture, self.views.get().size()) {
            model.set_value(&iter, 0, &image.to_value());
            self.thumbnails.displayed.borrow_mut().push(row);
        }
    }

    fn next_thumbnail(self: &Rc<Self>, settled_viewport: bool) {
        let state = &self.thumbnails;
        if self.closed.get() || !state.enabled() || self.trash() || state.delay.borrow().is_some() {
            return;
        }
        let Some(mut rows) = self.thumbnail_rows() else {
            return;
        };
        if settled_viewport {
            self.trim_thumbnails(&rows);
        }
        // A dense view can show more images than the cache holds. Consume
        // all visible hits before the first miss can evict the next hit.
        // Scan ahead once per settled viewport, never once per decoder.
        let reuse_all = settled_viewport && !state.cache.borrow().is_empty();
        if state.busy.get() && !reuse_all {
            return;
        }
        let mut pending = None;
        while let Some((row, path, stamp)) = self.candidate(&mut rows) {
            let cached = state
                .cache
                .borrow()
                .iter()
                .find(|item| item.stamp == stamp && item.path == path)
                .map(|item| item.picture.clone());
            if let Some(picture) = cached {
                self.show_thumbnail(row, picture);
            } else if pending.is_none() && !state.busy.get() {
                pending = Some((row, path, stamp));
                if !reuse_all {
                    break;
                }
            } else {
                // Leave other misses for the worker's next visible-range
                // check. A scroll can make those reads unnecessary.
                state.visited.borrow_mut().remove(&row);
            }
        }
        if let Some((row, path, stamp)) = pending {
            state.busy.set(true);
            let cancel = state.cancel.borrow().clone();
            let owner = Rc::downgrade(self);
            glib::spawn_future_local(async move {
                let job = cancel.clone();
                let result = gio::spawn_blocking(move || {
                    let pixels = preview::thumbnail(&path, stamp, &job);
                    (path, pixels)
                })
                .await;
                let Some(browser) = owner.upgrade() else {
                    return;
                };
                let state = &browser.thumbnails;
                if !cancel.stopped() {
                    if let Ok((path, pixels)) = result {
                        let picture = pixels.map(preview::pixbuf);
                        // A scroll may have moved this row out of view while
                        // decoding. Let the next settled viewport consume the
                        // cache entry. Never repaint a stale row on completion.
                        state.visited.borrow_mut().remove(&row);
                        let mut cache = state.cache.borrow_mut();
                        if cache.len() == CACHE_LIMIT {
                            cache.pop_front();
                        }
                        cache.push_back(Cached {
                            path,
                            stamp,
                            picture,
                        });
                    }
                }
                state.busy.set(false);
                browser.next_thumbnail(false);
            });
        }
    }
}
