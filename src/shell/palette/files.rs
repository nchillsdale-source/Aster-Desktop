//! Merge asynchronous file hits into the live palette without moving a
//! keyboard selection to a different target. No polling or active reader
//! survives dismissal, switching categories, or a new search.
use super::*;
use crate::file_search::{Criteria, Form, Hit, Phase, LIMIT, UNAVAILABLE};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

pub(super) struct Results {
    hits: RefCell<Vec<Hit>>,
    criteria: RefCell<Criteria>,
    pages: glib::WeakRef<gtk::Stack>,
    filters: gtk::Button,
    cancel: RefCell<Option<Arc<AtomicBool>>>,
    opening: Cell<bool>,
    hint: Cell<&'static str>,
    icons: RefCell<crate::lumen::SearchIcons>,
    strip: gtk::Box,
    status: gtk::Label,
    settings: gtk::Button,
    refresh: gtk::Button,
    reveal: gtk::Button,
}

impl Results {
    pub fn new(root: &gtk::Box, pages: &gtk::Stack) -> Self {
        let strip = ui::hbox(6);
        strip.set_no_show_all(true);
        strip.set_widget_name("palette-file-tools");
        let status = ui::short("", "caption", 50);
        status.set_widget_name("palette-file-status");
        if let Some(a) = status.accessible() {
            a.set_role(gtk::atk::Role::Statusbar);
        }
        strip.pack_start(&status, true, true, 0);
        let filters = ui::button(tr("Filters"), "palette-filter");
        filters.set_widget_name("palette-file-filters");
        filters.set_tooltip_text(Some(tr("Advanced File Search · Ctrl+G")));
        ui::accessible_name(&filters, tr("Advanced File Search · Ctrl+G"));
        filters.set_no_show_all(true);
        strip.add(&filters);
        let reveal = ui::icon_button("folder-open-symbolic", tr("Show in Folder · Shift+Enter"));
        reveal.set_widget_name("palette-file-reveal");
        let refresh = ui::icon_button("view-refresh-symbolic", tr("Refresh File Index · F5"));
        refresh.set_widget_name("palette-file-refresh");
        let settings = ui::icon_button("preferences-system-symbolic", tr("File Search Settings"));
        settings.set_widget_name("palette-file-settings");
        for b in [&reveal, &refresh, &settings] {
            strip.add(b);
            b.show_all();
        }
        status.show();
        root.add(&strip);
        Self {
            hits: RefCell::default(),
            criteria: RefCell::default(),
            pages: pages.downgrade(),
            filters,
            cancel: RefCell::default(),
            opening: Cell::new(false),
            hint: Cell::new("Type a name, extension or path to find a file or folder."),
            icons: RefCell::default(),
            strip,
            status,
            settings,
            refresh,
            reveal,
        }
    }

    pub fn row(&self, index: usize) -> (String, String, gtk::Image) {
        let hits = self.hits.borrow();
        let hit = &hits[index];
        let name = hit.name();
        let icon = self.icons.borrow_mut().result(&name, hit.folder, hit.drive);
        let mut detail = hit.location();
        if hit.reveal_only {
            detail = format!("{} · {detail}", tr("Show in Folder"));
        } else if hit.drive {
            detail = format!("{} · {detail}", tr("Mounted Drive"));
        } else if hit.folder {
            detail = format!("{} · {detail}", tr("Folder"));
        }
        (name, detail, icon)
    }

    pub fn empty_hint(&self) -> &'static str {
        tr(self.hint.get())
    }

    fn message(&self, text: &str) {
        if self.status.text().as_str() != text {
            self.status.set_text(text);
            self.status.set_tooltip_text(Some(text));
        }
    }

    fn cancel(&self) {
        if let Some(old) = self.cancel.take() {
            old.store(true, Ordering::Relaxed);
        }
    }
}

impl Drop for Results {
    fn drop(&mut self) {
        self.cancel();
    }
}

impl Palette {
    pub(super) fn bind_files(self: &Rc<Self>, input: &gtk::Entry) {
        self.files
            .filters
            .connect_clicked(glib::clone!(@weak self as menu=>move |_|menu.edit_filters()));
        self.files
            .refresh
            .connect_clicked(glib::clone!(@weak self as menu=>move |_|menu.refresh_files()));
        self.files
            .reveal
            .connect_clicked(glib::clone!(@weak self as menu=>move |_|menu.reveal_file()));
        self.files.settings.connect_clicked(glib::clone!(@weak self as menu=>move |b|{
            if let Some(shell)=menu.shell.upgrade().filter(|_|b.is_mapped()){shell.show_setting("file-search");}
        }));
        input.connect_unmap(glib::clone!(@weak self as menu=>move |_|{
            menu.files.cancel();
            if let Some(shell)=menu.shell.upgrade(){shell.file_search.release_later();}
        }));
    }

    pub(super) fn edit_filters(self: &Rc<Self>) {
        let Some(shell) = self.shell.upgrade() else {
            return;
        };
        let Some(entry) = self.entry.upgrade().filter(WidgetExt::is_mapped) else {
            return;
        };
        let Some(pages) = self.files.pages.upgrade() else {
            return;
        };
        let prefs = shell.file_search.preferences();
        if !prefs.enabled {
            self.select_files();
            return;
        }
        let page = ui::vbox(10);
        page.style_context().add_class("command-palette");
        page.set_widget_name("palette-file-editor");
        page.add(&ui::label(tr("Advanced File Search"), "title"));
        let mut current = self.files.criteria.borrow().clone();
        current.text = entry.text().to_string();
        let form = Rc::new(Form::new(&current, Some(prefs), false));
        page.pack_start(&ui::scroll(&form.body), true, true, 0);
        page.add(&form.warning);
        let buttons = ui::hbox(8);
        let reset = ui::button(tr("Reset Filters"), "secondary");
        reset.set_widget_name("search-filter-reset");
        let cancel = ui::button(tr("Cancel"), "secondary");
        cancel.set_widget_name("search-filter-cancel");
        ui::picker::bind_cancel(&cancel);
        let apply = ui::button(tr("Search"), "primary");
        apply.set_widget_name("search-filter-apply");
        form.submit_on_enter(&apply);
        buttons.add(&reset);
        buttons.pack_end(&apply, false, false, 0);
        buttons.pack_end(&cancel, false, false, 0);
        page.add(&buttons);
        reset.connect_clicked(glib::clone!(@strong form=>move |_|form.reset()));
        let done = glib::clone!(@weak self as menu,@weak pages,@weak page,@weak entry=>move |updated:Option<Criteria>|{
            if !page.is_mapped(){return;}
            pages.set_visible_child_name("search");
            pages.remove(&page);
            if let Some(criteria)=updated {
                menu.scope.set(Scope::Files);
                let text=criteria.text.clone();
                menu.files.criteria.replace(criteria);
                if text!=entry.text().as_str(){entry.set_text(&text);entry.set_position(-1);}
                else{menu.filter();}
            }else{menu.filter();}
            entry.grab_focus_without_selecting();
        });
        cancel.connect_clicked(glib::clone!(@strong done=>move |_|done(None)));
        apply.connect_clicked(glib::clone!(@strong form=>move |_|{
            if let Some(criteria)=form.read(){done(Some(criteria));}
        }));
        pages.add_named(&page, "filters");
        page.show_all();
        pages.set_visible_child_name("filters");
        form.query.grab_focus();
        form.query.select_region(0, -1);
    }

    pub(super) fn select_files(self: &Rc<Self>) {
        if let Some((_, b)) = self.tabs.iter().find(|t| t.0 == Scope::Files) {
            b.clicked();
        }
    }

    pub(super) fn refresh_files(self: &Rc<Self>) {
        let Some(shell) = self.shell.upgrade() else {
            return;
        };
        if !self.entry.upgrade().is_some_and(|e| e.is_mapped()) {
            return;
        }
        if !shell.file_search.status().busy() {
            shell.file_search.start(true);
        }
        self.select_files();
    }

    fn selected_file(&self) -> Option<usize> {
        if let Some(Target::File(index)) = self.results.borrow().get(self.cursor.get()) {
            Some(*index)
        } else {
            None
        }
    }

    pub(super) fn file_selection(&self) {
        let active = self.selected_file().is_some();
        self.files.reveal.set_sensitive(active);
        let show = self.scope.get() == Scope::Files
            || active
            || (self.files.cancel.borrow().is_some() && self.results.borrow().is_empty());
        self.files.strip.set_visible(show);
    }

    pub(super) fn reveal_file(self: &Rc<Self>) {
        if let Some(index) = self.selected_file() {
            self.open_file(index, true);
        }
    }

    pub(super) fn search_files(self: &Rc<Self>, text: &str) {
        let files = &self.files;
        files.cancel();
        files.hits.borrow_mut().clear();
        let Some(shell) = self.shell.upgrade() else {
            return;
        };
        let search = shell.file_search.clone();
        let prefs = search.preferences();
        let dedicated = self.scope.get() == Scope::Files;
        let mut criteria = if dedicated {
            files.criteria.borrow().clone()
        } else {
            Criteria::default()
        };
        criteria.text = text.to_owned();
        let active = criteria.active();
        files.filters.set_visible(dedicated);
        files.filters.set_sensitive(prefs.enabled);
        class(&files.filters, "selected", criteria.advanced());
        let summary = criteria.summary();
        let title = if summary.is_empty() {
            tr("Advanced File Search · Ctrl+G").to_string()
        } else {
            format!("{} · {summary}", tr("Advanced File Search · Ctrl+G"))
        };
        files.filters.set_tooltip_text(Some(&title));
        ui::accessible_name(&files.filters, &title);
        files
            .filters
            .set_label(&criteria.filters.label(criteria.location.is_some()));
        let enabled = prefs.enabled
            && (dedicated
                || (self.scope.get() == Scope::All
                    && prefs.in_all
                    && text.chars().filter(|c| !c.is_whitespace()).take(3).count() == 3));
        files
            .refresh
            .set_sensitive(prefs.enabled && !search.status().busy());
        files.hint.set(if !prefs.enabled {
            "Enable File Search in Settings to find files and folders."
        } else if !active {
            "Type a name, extension or path to find a file or folder."
        } else {
            "Searching files…"
        });
        if !enabled {
            files.message(tr("File search is off."));
            return;
        }
        if !active && !search.status().busy() {
            files.message(&search.status().message());
            return;
        }
        files.message(tr("Searching files…"));
        let token = Arc::new(AtomicBool::new(false));
        files.cancel.replace(Some(token.clone()));
        let weak = Rc::downgrade(self);
        let criteria = Arc::new(criteria);
        let week_start = crate::locale::week_offset();
        let project = shell.project().root;
        glib::spawn_future_local(async move {
            // Keep single keystrokes out of the indexer during fast typing.
            glib::timeout_future(Duration::from_millis(85)).await;
            let alive = || {
                !token.load(Ordering::Relaxed)
                    && weak
                        .upgrade()
                        .and_then(|p| p.entry.upgrade())
                        .is_some_and(|e| e.is_mapped())
            };
            if !alive() {
                return;
            }
            if active {
                search.start(false);
                if search.status().phase == Phase::Loading {
                    // A warm index normally opens in a few milliseconds.
                    // Yield to the worker before issuing the first query so
                    // we don't show just recent files for a whole refresh.
                    glib::timeout_future(Duration::from_millis(16)).await;
                }
            }
            let mut revision = None;
            let mut searched = None::<std::time::Instant>;
            loop {
                if !alive() {
                    return;
                }
                search.check_mounts();
                let status = search.status();
                // A broad date range may need many live stats. Don't
                // reread every partial index group as it is published.
                let throttle = status.busy()
                    && criteria.filters.needs_metadata()
                    && searched.is_some_and(|at| at.elapsed() < Duration::from_secs(3));
                if revision != Some(status.revision) && !throttle {
                    let mut hits = Vec::new();
                    let mut failed = false;
                    let mut unavailable = false;
                    if active && search.preferences().enabled {
                        let (service, criteria, project, stop) = (
                            search.clone(),
                            criteria.clone(),
                            project.clone(),
                            token.clone(),
                        );
                        match gio::spawn_blocking(move || {
                            service.find(&criteria, week_start, project.as_deref(), &stop)
                        })
                        .await
                        {
                            Ok(Ok(list)) => hits = list,
                            Ok(Err(e)) if e.kind() == std::io::ErrorKind::NotConnected => {
                                unavailable = true
                            }
                            _ => failed = true,
                        }
                        searched = Some(std::time::Instant::now());
                    }
                    if !alive() {
                        return;
                    }
                    if let Some(menu) = weak.upgrade() {
                        let files = &menu.files;
                        let more = hits.len() > LIMIT;
                        hits.truncate(LIMIT);
                        let mut message = if unavailable {
                            tr("Press Ctrl+G to choose another location.").into()
                        } else if failed {
                            tr("Could not read the index. Press F5 to refresh.").into()
                        } else if !search.preferences().enabled {
                            tr("File search is off.").into()
                        } else if status.phase == Phase::Ready && active && !hits.is_empty() {
                            tr("Shift+Enter  Show in Folder").into()
                        } else {
                            status.message()
                        };
                        if more {
                            message = tr("Top {limit} matches · Type more to narrow results")
                                .replace("{limit}", &LIMIT.to_string());
                        }
                        if !summary.is_empty()
                            && !unavailable
                            && !failed
                            && status.phase == Phase::Ready
                        {
                            message = format!("{summary} · {message}");
                        }
                        files.message(&message);
                        files
                            .refresh
                            .set_sensitive(search.preferences().enabled && !status.busy());
                        let hint = if unavailable {
                            UNAVAILABLE
                        } else if !active {
                            "Type a name, extension or path to find a file or folder."
                        } else if status.busy() {
                            "Searching files…"
                        } else if criteria.advanced() {
                            "No matching files. Change the filters or press F5 to refresh."
                        } else {
                            "No matching files. Try another name or press F5 to refresh."
                        };
                        let changed = files.hint.replace(hint) != hint;
                        menu.merge_files(hits, changed && dedicated);
                    }
                    revision = Some(status.revision);
                }
                // While a palette is visible, observe mount changes, without
                // rereading index blocks unless the snapshot actually changed.
                glib::timeout_future(Duration::from_millis(match status.phase {
                    Phase::Loading => 90,
                    Phase::Building => 320,
                    _ => 850,
                }))
                .await;
            }
        });
    }

    fn merge_files(self: &Rc<Self>, hits: Vec<Hit>, hint_changed: bool) {
        let mut old = self.files.hits.borrow_mut();
        if *old == hits {
            drop(old);
            if hint_changed && self.results.borrow().is_empty() {
                self.render();
            }
            return;
        }
        // Tab moves real GTK focus independently of arrow navigation. Keep
        // it on the same result when a new page of file matches arrives.
        let focused = self.rows.children().iter().position(WidgetExt::is_focus);
        let cursor = self.cursor.get();
        let mut results = self.results.borrow_mut();
        let target = results
            .get(focused.map_or(cursor, |i| cursor / PAGE * PAGE + i))
            .copied()
            .and_then(|t| match t {
                Target::File(i) => hits.iter().position(|hit| hit == &old[i]).map(Target::File),
                _ => Some(t),
            });
        results.retain(|t| !matches!(t, Target::File(_)));
        // Preserve fast action, application and Settings shortcuts. Still
        // surface file matches on page one in a crowded mixed result set.
        let first = results.len().min(3);
        let visible = hits.len().min(2);
        results.splice(first..first, (0..visible).map(Target::File));
        results.extend((visible..hits.len()).map(Target::File));
        *old = hits;
        let current = target.and_then(|t| results.iter().position(|x| *x == t));
        self.cursor.set(current.unwrap_or_default());
        drop(results);
        drop(old);
        self.render();
        if focused.is_some() {
            if let Some(row) = current.and_then(|i| self.rows.children().get(i % PAGE).cloned()) {
                row.grab_focus();
            } else if let Some(entry) = self.entry.upgrade() {
                entry.grab_focus_without_selecting();
            }
        }
    }

    pub(super) fn open_file(self: &Rc<Self>, index: usize, reveal: bool) {
        let Some(shell) = self.shell.upgrade() else {
            return;
        };
        let Some(hit) = self.files.hits.borrow().get(index).cloned() else {
            return;
        };
        let Some(token) = self.files.cancel.borrow().clone() else {
            return;
        };
        if self.files.opening.replace(true) {
            return;
        }
        let search = shell.file_search.clone();
        let weak = Rc::downgrade(self);
        let criteria = if self.scope.get() == Scope::Files {
            self.files.criteria.borrow().clone()
        } else {
            Criteria::default()
        };
        let week_start = crate::locale::week_offset();
        glib::spawn_future_local(async move {
            let item = hit.clone();
            let valid = gio::spawn_blocking(move || search.check(&item, &criteria, week_start))
                .await
                .unwrap_or(false);
            let Some(menu) = weak.upgrade() else { return };
            menu.files.opening.set(false);
            let Some(entry) = menu.entry.upgrade().filter(WidgetExt::is_mapped) else {
                return;
            };
            if token.load(Ordering::Relaxed) {
                return;
            }
            if !valid {
                menu.filter();
                shell.message(tr("This file or folder changed or is no longer available."));
                return;
            }
            menu.files.opening.set(true);
            let opened = if reveal || hit.folder || hit.reveal_only {
                crate::lumen::file_manager::show_path(&hit.path, hit.folder && !reveal).await
            } else {
                let context = crate::lumen::handler_context(&entry.display());
                let uri = gio::File::for_path(&hit.path).uri();
                gio::AppInfo::launch_default_for_uri_future(&uri, context.as_ref())
                    .await
                    .is_ok()
            };
            menu.files.opening.set(false);
            if token.load(Ordering::Relaxed) || !entry.is_mapped() {
                return;
            }
            if opened {
                shell.application_launched();
            } else {
                shell.message(tr("Could not open this item. Try Show in Folder."));
            }
        });
    }
}
