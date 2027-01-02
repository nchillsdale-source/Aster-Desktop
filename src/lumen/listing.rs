//! Only the active folder has a listing monitor. A burst schedules one reload.
//! Results from a previous tab, search or directory never touch the view.
use super::*;
use std::{collections::HashSet, ops::RangeInclusive};

/// The paths and sort keys live on the Rust side. Limit GTK and the icon
/// layout to one page, even in directories containing thousands of files.
pub(super) const PAGE: usize = 400;

impl Browser {
    pub(super) fn cancel_scan(&self) {
        self.folder_sizes.cancel();
        self.drive_space.cancel_status();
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
        // Check the pane’s own flag. Its initial scan precedes window.show().
        self.stop_monitor();
        if self.closed.get() || !self.view.root.get_visible() {
            return;
        }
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
    pub(super) fn schedule_reload(self: &Rc<Self>) {
        if self.current.borrow().is_some() {
            self.changed_during_scan.set(true);
        } else if self.reload.borrow().is_none() {
            let timer = glib::timeout_add_local_once(
                Duration::from_millis(230),
                glib::clone!(@weak self as browser => move || {
                    browser.reload.borrow_mut().take();
                    browser.refresh();
                    browser.folder_sizes.wait_for_idle.set(true);
                }),
            );
            self.reload.replace(Some(timer));
        }
    }

    pub(super) fn refresh(self: &Rc<Self>) {
        self.remember();
        self.find_devices();
        self.refresh_space();
        self.scan();
    }

    pub(super) fn scan(self: &Rc<Self>) {
        if self.closed.get() || !self.view.root.get_visible() {
            return;
        }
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
                revealed: place.revealed.clone(),
                order: prefs.order,
                descending: prefs.descending,
                query: place.query.clone(),
                recursive: place.recursive,
                filters: place.filters.clone(),
                scope: place.scope.clone(),
                week_start: crate::locale::week_offset(),
            }
        };
        self.view.spinner.start();
        self.view.spinner.show();
        let owner = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            let work = token.clone();
            let result = gio::spawn_blocking(move || plan.run(&work)).await;
            if token.load(Ordering::Relaxed) {
                return;
            }
            let Some(browser) = owner.upgrade() else {
                return;
            };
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
                    if !place.within(&bin) {
                        browser.restore_folder_sizes(place, &mut listing);
                    }
                    let extra = file_manager::other_pages(place, &listing);
                    let position = place
                        .selected
                        .first()
                        .and_then(|first| listing.entries.iter().position(|e| &e.path == first));
                    browser.page.set(position.map_or(place.page, |i| i / PAGE));
                    let refresh_controls = refresh_controls || !extra.is_empty();
                    let available = navigation::MAX_TABS.saturating_sub(tabs.len());
                    tabs.extend(extra.into_iter().take(available));
                    drop(tabs);
                    browser.listing.replace(listing);
                    browser.loaded.set(true);
                    if refresh_controls {
                        browser.location_controls();
                    }
                    browser.render();
                    browser.refresh_status_space();
                }
                other => {
                    let why = match other {
                        Ok(Err(error)) if error.kind() == std::io::ErrorKind::NotConnected => {
                            tr(crate::file_search::UNAVAILABLE).into()
                        }
                        Ok(Err(error)) => error.to_string(),
                        _ => tr("The directory reader stopped.").into(),
                    };
                    browser.clear();
                    browser.view.empty_message(&format!(
                        "{}\n{why}\n\n{}",
                        tr("Could not open this folder."),
                        tr("Try Back or choose a different location.")
                    ));
                    browser.view.status.set_text(tr("Folder unavailable"));
                }
            }
            if let Some((epoch, id)) = browser.pending_tool.take() {
                browser.open_tool_when_ready(epoch, id);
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
        self.loaded.set(false);
        self.folder_sizes.cancel();
        self.rendering.set(true);
        self.thumbnails.reset();
        self.preview.stop();
        let view = &self.view;
        view.table.set_model(gtk::TreeModel::NONE);
        view.icons.set_model(gtk::TreeModel::NONE);
        view.model.clear();
        self.listing.take();
        self.page.set(0);
        view.empty_message(tr("Loading…"));
        self.show_listing("empty");
        self.update_bin_action();
        view.status.set_text(tr("Reading folder…"));
        view.space.set_text("");
        view.paging.hide();
        self.rendering.set(false);
    }

    pub(super) fn page_by(self: &Rc<Self>, forward: bool) {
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

    pub(super) fn render(self: &Rc<Self>) {
        self.rendering.set(true);
        self.thumbnails.reset();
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
        let options = self.views.get();
        let icon_size = options.size();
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
        let mut cursor_index = 0;
        let show_folder_sizes = self.folder_sizes.enabled.get() && !self.trash();
        for (index, entry) in listing.entries[offset..end].iter().enumerate() {
            let pixbuf = self.icons.borrow_mut().get(entry.icon, icon_size);
            let size = entry.size_text(show_folder_sizes);
            let kind = entry.kind_text();
            // Keep the original name in column 1 for sorting and selection.
            // Escape all filename content before decorating the display cell.
            let (name, tooltip) = self.tags.row(place, entry);
            let iter = view.model.insert_with_values(
                None,
                &[
                    (0, &pixbuf),
                    (1, &entry.name),
                    (2, &size),
                    (3, &kind),
                    (4, &entry.date()),
                    (5, &tooltip),
                    (7, &name),
                ],
            );
            if options.mode == views::Mode::Tiles {
                // Don't build a description for other layouts. Use a
                // separate text cell so long names can't hide metadata.
                let details = if entry.link || (entry.folder && !show_folder_sizes) {
                    kind.to_owned()
                } else {
                    format!("{size} · {kind}")
                };
                view.model.set_value(&iter, 6, &details.to_value());
            }
            if selected.contains(&entry.path) {
                if place.selected.first() == Some(&entry.path) {
                    cursor_index = restore.len();
                }
                restore.push(gtk::TreePath::from_indicesv(&[index as i32]));
            }
        }
        // Replacing either model clears its keyboard cursor, independently
        // of the selection. Enter activates the cursor. Resolve its path in
        // the new ordering, falling back to the first surviving selection.
        let cursor = restore.get(cursor_index);
        let adjustment = if grid {
            view.tiles.vadjustment()
        } else {
            view.details.vadjustment()
        };
        if total == 0 {
            view.empty_message(if place.searching() {
                tr("No matching files")
            } else if self.trash() {
                tr("The Recycle Bin is empty.")
            } else {
                tr("This folder is empty")
            });
            self.show_listing("empty");
        } else if grid {
            view.icons.set_model(Some(&view.model));
            let entering =
                view.empty_area.is_focus() || view.table.is_focus() || view.icons.is_focus();
            self.show_listing("icons");
            // A newly attached GtkIconView has no cursor. AT-SPI reports
            // focus on an icon only after a cursor exists. Set it when
            // entering the first screen of a listing, without scrolling
            // an existing view back to the top or selecting a file for
            // an operation the user hasn't requested.
            if cursor.is_some() || (entering && place.scroll <= 0.) {
                let first = gtk::TreePath::from_indicesv(&[0]);
                view.icons
                    .set_cursor(cursor.unwrap_or(&first), gtk::CellRenderer::NONE, false);
                view.icons.unselect_all();
            }
            for path in &restore {
                view.icons.select_path(path);
            }
        } else {
            view.table.set_model(Some(&view.model));
            self.show_listing("table");
            // set_cursor clears the previous selection. Install it before
            // selecting all the other paths, including those above it.
            if let Some(path) = cursor {
                TreeViewExt::set_cursor(&view.table, path, gtk::TreeViewColumn::NONE, false);
            }
            for path in &restore {
                view.table.selection().select_path(path);
            }
        }
        view.paging.set_visible(total > PAGE);
        let range = format!("{}–{end} {} {total}", offset + 1, tr("of"));
        view.range.set_text(&range);
        view.range.set_tooltip_text(Some(&range));
        view.previous.set_sensitive(offset != 0);
        view.next.set_sensitive(end < total);
        // Layout can resize the adjustment on the next frame. Reapply the
        // stored position after GTK knows the row heights.
        let scroll = place.scroll;
        if scroll > 0. {
            glib::idle_add_local_once(
                glib::clone!(@weak adjustment => move || adjustment.set_value(scroll)),
            );
        } else if let Some(path) = cursor {
            self.scroll_to_selection(path, grid, adjustment);
        } else {
            adjustment.set_value(0.);
        }
        drop(tabs);
        drop(prefs);
        drop(listing);
        self.rendering.set(false);
        self.update_bin_action();
        self.selection_changed();
        self.schedule_visible_rows();
    }

    /// The model, paging controls and preview can change size on successive
    /// frames. Starting GTK's scroll during layout can cancel it or move
    /// the selected icon to another row. Navigation invalidates the row
    /// reference and a new selection takes priority over a pending scroll.
    fn scroll_to_selection(
        self: &Rc<Self>,
        path: &gtk::TreePath,
        grid: bool,
        adjustment: gtk::Adjustment,
    ) {
        let Some(row) = gtk::TreeRowReference::new(&self.view.model, path) else {
            return;
        };
        let owner = Rc::downgrade(self);
        let previous = Cell::new(None);
        self.view.root.add_tick_callback(move |_, _| {
            let (Some(browser), Some(path)) = (owner.upgrade(), row.path()) else {
                return glib::ControlFlow::Break;
            };
            let size = (adjustment.upper(), adjustment.page_size());
            if previous.replace(Some(size)) != Some(size) {
                return glib::ControlFlow::Continue;
            }
            let view = &browser.view;
            if grid && view.icons.path_is_selected(&path) {
                view.icons.scroll_to_path(&path, false, 0., 0.);
            } else if !grid && view.table.selection().path_is_selected(&path) {
                view.table
                    .scroll_to_cell(Some(&path), gtk::TreeViewColumn::NONE, false, 0., 0.);
            }
            glib::ControlFlow::Break
        });
    }

    /// Both features share GTK's visible range and scroll notifications,
    /// but keep independent settings, workers and cancellation.
    pub(super) fn schedule_visible_rows(self: &Rc<Self>) {
        self.schedule_thumbnails();
        self.schedule_folder_sizes();
    }

    pub(super) fn visible_rows(&self) -> Option<RangeInclusive<i32>> {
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

    /// Place uses its first selected path to locate the right page after
    /// sorting. Keep the focused file there without changing the order
    /// returned to Copy, Cut or drag-and-drop. Never select a cursor-only
    /// item, such as a row reached with Ctrl+Arrow.
    pub(super) fn prefer_cursor(&self, selected: &mut [PathBuf]) {
        if selected.len() < 2 {
            return;
        }
        let row = if self.prefs.borrow().grid {
            // Keyboard tooltip context asks GTK for the cursor path and
            // ignores the coordinates. The normal gtk-rs cursor() binding
            // requires a non-null cell even when only the item has focus.
            self.view
                .icons
                .tooltip_context(&mut 0, &mut 0, true)
                .map(|(_, row, _)| row)
        } else {
            self.view.table.cursor().0
        };
        if let Some(entry) = row.as_ref().and_then(|row| self.entry_at(row)) {
            if let Some(index) = selected.iter().position(|path| path == &entry.path) {
                selected.swap(0, index);
            }
        }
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

    /// Cut and drag export paths in GTK selection order, including links.
    /// Capture their stamps from the displayed page without any file I/O.
    pub(super) fn transfer_rows(&self, paths: &[PathBuf]) -> (Vec<PathBuf>, operations::Cut) {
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
        (actual, snapshot)
    }

    pub(super) fn cut(&self, paths: Vec<PathBuf>) {
        let (actual, snapshot) = self.transfer_rows(&paths);
        self.operations.cut(actual, snapshot);
    }

    /// A command can only apply to an entry on the visible page. Bound
    /// menu and activation lookups even in a large recursive result set.
    pub(super) fn visible_entry(&self, path: &Path) -> Option<std::cell::Ref<'_, model::Entry>> {
        std::cell::Ref::filter_map(self.listing.borrow(), |listing| {
            listing
                .entries
                .iter()
                .skip(self.page.get() * PAGE)
                .take(PAGE)
                .find(|entry| entry.path == path)
        })
        .ok()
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
        let mut selection = self.selected();
        // A refresh keeps the old model usable while its replacement is
        // enumerated. A choice made in that interval supersedes the one
        // remembered when the scan started. Rendering changes are excluded
        // above, so row teardown cannot accidentally erase a selection.
        if self.current.borrow().is_some() {
            self.prefer_cursor(&mut selection);
            self.tabs.borrow_mut()[self.active.get()].place.selected = selection.clone();
        }
        let listing = self.listing.borrow();
        let total = listing.entries.len();
        let mut status = match selection.len() {
            0 if total == 1 => tr("1 item").to_owned(),
            0 => tr("{count} items").replace("{count}", &total.to_string()),
            1 => basename(&selection[0]),
            n => tr("{count} selected").replace("{count}", &n.to_string()),
        };
        if let [path] = selection.as_slice() {
            if let Some(color) = self.tags.label(&self.physical(path)) {
                status.push_str("  ·  ");
                status.push_str(color);
            }
        }
        if self.prefs.borrow().hidden && !self.trash() {
            status.push_str("  ·  ");
            status.push_str(tr("Hidden shown"));
        }
        if listing.skipped > 0 {
            status.push_str(&format!("  ·  {} {}", listing.skipped, tr("unavailable")));
        }
        if listing.limited {
            status.push_str("  ·  ");
            status.push_str(tr("Limit reached, refine search"));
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
