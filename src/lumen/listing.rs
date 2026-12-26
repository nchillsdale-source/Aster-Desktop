//! Only the active folder is watched. A burst of changes schedules one reload.
//! Results from a previous tab, search or directory never touch the view.
use super::*;
use std::collections::HashSet;

/// The paths and sort keys live on the Rust side. Limit GTK and the icon
/// layout to one page, even in directories containing thousands of files.
const PAGE: usize = 400;

impl Browser {
    pub(super) fn cancel_scan(&self) {
        self.changed_during_scan.set(false);
        self.scan_departures.take();
        if let Some(source) = self.reload.borrow_mut().take() {
            source.remove();
        }
        if let Some(token) = self.current.take() {
            token.store(true, Ordering::Relaxed);
        }
    }

    pub(super) fn stop_monitor(&self) {
        if let Some(monitor) = self.monitor.take() {
            monitor.cancel();
        }
    }

    pub(super) fn watch(self: &Rc<Self>) {
        self.stop_monitor();
        let dir = gio::File::for_path(self.folder());
        let Ok(monitor) =
            dir.monitor_directory(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE)
        else {
            return;
        };
        monitor.set_rate_limit(150);
        monitor.connect_changed(
            glib::clone!(@weak self as browser => move |source, file, other, _| {
                if source.is_cancelled() {
                    return;
                }
                for path in file.path().into_iter().chain(other.and_then(|f| f.path())) {
                    browser.preview.invalidate(&path);
                }
                browser.schedule_reload();
            }),
        );
        self.monitor.replace(Some(monitor));
    }

    /// A busy download directory may change faster than the worker can
    /// enumerate it. Let it finish before considering one more scan. This
    /// keeps results visible under sustained writes and bounds queued work.
    fn schedule_reload(self: &Rc<Self>) {
        if self.current.borrow().is_some() {
            self.changed_during_scan.set(true);
        } else if self.reload.borrow().is_none() {
            let timer = glib::timeout_add_local_once(
                Duration::from_millis(230),
                glib::clone!(@weak self as browser => move || {
                    browser.reload.borrow_mut().take();
                    browser.refresh();
                }),
            );
            self.reload.replace(Some(timer));
        }
    }

    pub(super) fn refresh(self: &Rc<Self>) {
        self.remember();
        self.scan();
    }

    pub(super) fn scan(self: &Rc<Self>) {
        self.cancel_scan();
        let token = Arc::new(AtomicBool::new(false));
        self.current.replace(Some(token.clone()));
        let plan = {
            let tabs = self.tabs.borrow();
            let place = &tabs[self.active.get()].place;
            let prefs = self.prefs.borrow();
            Scan {
                folder: place.folder.clone(),
                hidden: prefs.hidden,
                order: prefs.order,
                descending: prefs.descending,
                query: place.query.clone(),
                recursive: place.recursive,
            }
        };
        self.view.spinner.start();
        self.view.spinner.show();
        let owner = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            let work = token.clone();
            let result = gio::spawn_blocking(move || plan.run(&work)).await;
            if token.load(Ordering::Relaxed) { return; }
            let Some(browser) = owner.upgrade() else { return };
            browser.current.take();
            let departed = browser.scan_departures.take();
            browser.view.spinner.stop();
            browser.view.spinner.hide();
            match result {
                Ok(Ok(mut listing)) => {
                    let mut tabs = browser.tabs.borrow_mut();
                    let place = &mut tabs[browser.active.get()].place;
                    let bin = operations::trash_root();
                    let was_trash = place.within(&bin);
                    place.resolved = listing.resolved.take();
                    let refresh_controls = was_trash != place.within(&bin);
                    // The first scan may be what reveals that a bookmark
                    // is an alias for a device that departed in the meantime.
                    if let Some(root) = departed.iter().find(|root| place.within(root)) {
                        drop(tabs);
                        browser.detach_device(root);
                        return;
                    }
                    let position = place.selected.first().and_then(|first|
                        listing.entries.iter().position(|e| &e.path == first));
                    browser.page.set(position.map_or(place.page, |i| i / PAGE));
                    drop(tabs);
                    browser.listing.replace(listing);
                    if refresh_controls {
                        browser.location_controls();
                    }
                    browser.render();
                }
                other => {
                    let why = match other {
                        Ok(Err(error)) => error.to_string(),
                        _ => "The directory reader stopped.".into(),
                    };
                    browser.clear();
                    browser.view.empty_message(&format!("Could not open this folder.\n{why}\n\nTry Back or choose a different location."));
                    browser.view.status.set_text("Folder unavailable");
                }
            }
            if browser.changed_during_scan.replace(false) {
                browser.schedule_reload();
            }
        });
    }

    /// Reading a folder temporarily replaces the list with a loading
    /// message. GtkStack can drop focus when either child disappears.
    /// Check the current owner *at each swap*, since someone may already
    /// have moved to search or the location bar while the worker ran.
    fn show_listing(&self, page: &str) {
        let view = &self.view;
        if view.body.visible_child_name().as_deref() == Some(page) {
            return;
        }
        let transfer = view.empty_area.is_focus() || view.table.is_focus() || view.icons.is_focus();
        view.body.set_visible_child_name(page);
        if transfer {
            self.focus_files();
        }
    }

    pub(super) fn clear(&self) {
        self.rendering.set(true);
        self.preview.stop();
        let view = &self.view;
        view.table.set_model(gtk::TreeModel::NONE);
        view.icons.set_model(gtk::TreeModel::NONE);
        view.model.clear();
        self.listing.take();
        self.page.set(0);
        view.empty_message("Loading…");
        self.show_listing("empty");
        view.status.set_text("Reading folder…");
        view.space.set_text("");
        view.paging.hide();
        self.rendering.set(false);
    }

    pub(super) fn page_by(&self, forward: bool) {
        let last = self.listing.borrow().entries.len().saturating_sub(1) / PAGE;
        let page = self.page.get();
        let target = if forward {
            (page + 1).min(last)
        } else {
            page.saturating_sub(1)
        };
        if page == target {
            return;
        }
        self.page.set(target);
        {
            let mut tabs = self.tabs.borrow_mut();
            let place = &mut tabs[self.active.get()].place;
            place.selected.clear();
            place.page = target;
            place.scroll = 0.;
        }
        self.render();
    }

    pub(super) fn render(&self) {
        self.rendering.set(true);
        let view = &self.view;
        let listing = self.listing.borrow();
        let total = listing.entries.len();
        let offset = self.page.get().min(total.saturating_sub(1) / PAGE) * PAGE;
        self.page.set(offset / PAGE);
        let end = (offset + PAGE).min(total);
        let tabs = self.tabs.borrow();
        let place = &tabs[self.active.get()].place;
        let selected = place.selected.iter().collect::<HashSet<_>>();
        let prefs = self.prefs.borrow();
        let grid = prefs.grid;
        view.table.set_model(gtk::TreeModel::NONE);
        view.icons.set_model(gtk::TreeModel::NONE);
        view.model.clear();
        for (column, (key, _)) in view.table.columns().iter().zip(Order::ALL) {
            column.set_sort_indicator(key == prefs.order);
            column.set_sort_order(if prefs.descending {
                gtk::SortType::Descending
            } else {
                gtk::SortType::Ascending
            });
        }
        let mut restore = Vec::new();
        for (index, entry) in listing.entries[offset..end].iter().enumerate() {
            let icon_size = if grid {
                icons::Size::Grid
            } else {
                icons::Size::Details
            };
            let pixbuf = self.icons.borrow_mut().get(entry.icon, icon_size);
            let size = if entry.folder || entry.link {
                "—".into()
            } else {
                glib::format_size(entry.size).to_string()
            };
            let hint = entry.original.as_deref().map_or_else(
                || display(&entry.path),
                |original| format!("Restore to {}", display(original)),
            );
            // GTK treats tooltip columns as Pango markup. Escape independently
            // from the visible filename, which is always a plain text cell.
            let tooltip = glib::markup_escape_text(&hint);
            view.model.insert_with_values(
                None,
                &[
                    (0, &pixbuf),
                    (1, &entry.name),
                    (2, &size),
                    (3, &entry.kind),
                    (4, &entry.date()),
                    (5, &tooltip),
                ],
            );
            if selected.contains(&entry.path) {
                restore.push(gtk::TreePath::from_indicesv(&[index as i32]));
            }
        }
        let adjustment = if grid {
            view.tiles.vadjustment()
        } else {
            view.details.vadjustment()
        };
        if total == 0 {
            view.empty_message(if !place.query.is_empty() {
                "No matching files"
            } else if self.trash() {
                "The Recycle bin is empty"
            } else {
                "This folder is empty"
            });
            self.show_listing("empty");
        } else if grid {
            view.icons.set_model(Some(&view.model));
            let entering = view.empty_area.is_focus() || view.table.is_focus();
            self.show_listing("icons");
            // A newly attached GtkIconView has no cursor. AT-SPI reports
            // focus on an icon only after a cursor exists. Set it when
            // entering the first screen of a listing, without scrolling
            // an existing view back to the top or selecting a file for
            // an operation the user hasn't requested.
            if entering && place.scroll <= 0. {
                let first = gtk::TreePath::from_indicesv(&[0]);
                view.icons.set_cursor(
                    restore.first().unwrap_or(&first),
                    gtk::CellRenderer::NONE,
                    false,
                );
                view.icons.unselect_all();
            }
            for path in &restore {
                view.icons.select_path(path);
            }
        } else {
            view.table.set_model(Some(&view.model));
            self.show_listing("table");
            for path in &restore {
                view.table.selection().select_path(path);
            }
        }
        view.paging.set_visible(total > PAGE);
        view.range
            .set_text(&format!("{}–{end} of {total}", offset + 1));
        view.previous.set_sensitive(offset != 0);
        view.next.set_sensitive(end < total);
        view.space.set_text(
            &listing
                .available
                .map(|n| format!("{} free", glib::format_size(n)))
                .unwrap_or_default(),
        );
        // Layout can resize the adjustment on the next frame. Reapply the
        // stored position after GTK knows the row heights.
        let scroll = place.scroll;
        if scroll > 0. {
            glib::idle_add_local_once(
                glib::clone!(@weak adjustment => move || adjustment.set_value(scroll)),
            );
        } else {
            adjustment.set_value(0.);
            if let Some(first) = restore.first() {
                if grid {
                    view.icons.scroll_to_path(first, false, 0., 0.);
                } else {
                    view.table.scroll_to_cell(
                        Some(first),
                        gtk::TreeViewColumn::NONE,
                        false,
                        0.,
                        0.,
                    );
                }
            }
        }
        drop(tabs);
        drop(prefs);
        drop(listing);
        self.rendering.set(false);
        self.selection_changed();
    }

    pub(super) fn selected(&self) -> Vec<PathBuf> {
        // Empty folders and empty search results detach both models. GTK can
        // return a null model from get_selected_rows in that state, which the
        // GTK 3 Rust binding expects to be a valid object.
        let paths = if self.prefs.borrow().grid {
            if self.view.icons.model().is_none() {
                return Vec::new();
            }
            self.view.icons.selected_items()
        } else if self.view.table.model().is_some() {
            self.view.table.selection().selected_rows().0
        } else {
            return Vec::new();
        };
        let listing = self.listing.borrow();
        let offset = self.page.get() * PAGE;
        paths
            .into_iter()
            .filter_map(|p| {
                let index = *p.indices().first()? as usize;
                listing.entries.get(offset + index).map(|e| e.path.clone())
            })
            .collect()
    }

    /// Capture the exact selected rows, including links, without a second
    /// filesystem read on GTK's thread. A stale menu cannot cut a file
    /// that is no longer on the displayed page.
    pub(super) fn cut(&self, paths: Vec<PathBuf>) {
        let requested = paths.iter().collect::<HashSet<_>>();
        let snapshot = self
            .listing
            .borrow()
            .entries
            .iter()
            .skip(self.page.get() * PAGE)
            .take(PAGE)
            .filter(|entry| requested.contains(&entry.path))
            .map(|entry| (self.physical(&entry.path), entry.stamp))
            .collect();
        let actual = paths.iter().map(|p| self.physical(p)).collect();
        self.operations.cut(actual, snapshot);
    }

    /// A model row belongs to the displayed page. Keep pointer hit tests
    /// constant-time, including on pages far into large recursive searches.
    pub(super) fn entry_at(&self, row: &gtk::TreePath) -> Option<std::cell::Ref<'_, model::Entry>> {
        let index = *row.indices().first()? as usize;
        std::cell::Ref::filter_map(self.listing.borrow(), |listing| {
            listing.entries.get(self.page.get() * PAGE + index)
        })
        .ok()
    }

    pub(super) fn path_at(&self, row: &gtk::TreePath) -> Option<PathBuf> {
        self.entry_at(row).map(|e| e.path.clone())
    }

    pub(super) fn selection_changed(&self) {
        if self.rendering.get() || self.closed.get() {
            return;
        }
        let selection = self.selected();
        // A refresh keeps the old model usable while its replacement is
        // enumerated. A choice made in that interval supersedes the one
        // remembered when the scan started. Rendering changes are excluded
        // above, so row teardown cannot accidentally erase a selection.
        if self.current.borrow().is_some() {
            self.tabs.borrow_mut()[self.active.get()].place.selected = selection.clone();
        }
        let listing = self.listing.borrow();
        let total = listing.entries.len();
        let mut status = match selection.len() {
            0 if total == 1 => "1 item".to_string(),
            0 => format!("{total} items"),
            1 => basename(&selection[0]),
            n => format!("{n} selected"),
        };
        if self.prefs.borrow().hidden && !self.trash() {
            status.push_str("  ·  Hidden shown");
        }
        if listing.skipped > 0 {
            status.push_str(&format!("  ·  {} unavailable", listing.skipped));
        }
        if listing.limited {
            status.push_str("  ·  Limit reached, refine search");
        }
        self.view.status.set_text(&status);
        self.view.status.set_tooltip_text(Some(&status));
        if selection.len() == 1 {
            self.preview.show(Some(&selection[0]));
        } else {
            self.preview.show(None);
        }
    }
}
