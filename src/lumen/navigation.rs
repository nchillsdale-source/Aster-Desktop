//! Navigation never changes the process working directory. A tab keeps its
//! own history, selection, search and scroll offset while another is active.
use super::*;

pub(super) const MAX_TABS: usize = 40;

impl Browser {
    pub(super) fn remember(&self) {
        // Retain the prior selection while its rows are still on the way.
        if self.view.body.visible_child_name().as_deref() == Some("empty") {
            return;
        }
        let mut selected = self.selected();
        self.prefer_cursor(&mut selected);
        let mut tabs = self.tabs.borrow_mut();
        let place = &mut tabs[self.active.get()].place;
        place.selected = selected;
        place.page = self.page.get();
        place.scroll = if self.prefs.borrow().grid {
            self.view.tiles.vadjustment().value()
        } else {
            self.view.details.vadjustment().value()
        };
    }

    /// After a sort or layout change, the previous pixel offset may point
    /// to an unrelated file. Scroll to the active selection if there is one.
    pub(super) fn remember_for_reflow(&self) {
        self.remember();
        let mut tabs = self.tabs.borrow_mut();
        let place = &mut tabs[self.active.get()].place;
        if !place.selected.is_empty() {
            place.scroll = 0.;
        }
    }

    pub(super) fn tab_strip(self: &Rc<Self>) {
        let tabs = &self.view.tabs;
        let had_focus = tabs.focus_child().is_some();
        for child in tabs.children() {
            tabs.remove(&child);
        }
        let open = self.tabs.borrow();
        let trash = operations::trash_root();
        let names = open
            .iter()
            .map(|tab| {
                if tab.place.folder == trash || tab.place.resolved.as_deref() == Some(&trash) {
                    tr("Recycle Bin").to_owned()
                } else {
                    basename(&tab.place.folder)
                }
            })
            .collect::<Vec<_>>();
        // The shell and the window switcher use the toplevel title. Give
        // them the active tab's label, including the special Recycle bin
        // name, instead of exposing the storage directory named "files".
        if let Some(window) = self.window.upgrade().filter(|_| self.is_current()) {
            window.set_title(&format!("{} — Lumen", names[self.active.get()]));
        }
        let total = names.len().to_string();
        for (index, tab) in open.iter().enumerate() {
            let path = &tab.place.folder;
            let selected = self.active.get() == index;
            let row = ui::hbox(0);
            row.style_context().add_class("lumen-tab");
            if selected {
                row.style_context().add_class("selected");
            }
            let title = &names[index];
            let button = gtk::Button::new();
            button.set_widget_name(&format!("lumen-tab-{index}"));
            // A tab and its close button share a visual container but are
            // separate keyboard stops. Include the position to distinguish
            // two folders with the same name without announcing full paths.
            let number = (index + 1).to_string();
            let position = if selected {
                tr("tab {number} of {total}, selected")
            } else {
                tr("tab {number} of {total}")
            }
            .replace("{number}", &number)
            .replace("{total}", &total);
            ui::accessible_name(&button, &format!("{title}, {position}"));
            let label = ui::short(title, "lumen-tab-name", 20);
            label.set_tooltip_text(None);
            label.set_single_line_mode(true);
            button.set_focus_on_click(false);
            // Don't repeat the visible title in a floating tooltip. A full
            // path is useful when two places have the same last component
            // or when an ellipsis hides part of a long folder name.
            let path_label = display(path);
            let ambiguous = names
                .iter()
                .enumerate()
                .any(|(i, other)| i != index && other == title);
            button.set_has_tooltip(true);
            button.connect_query_tooltip(
                glib::clone!(@weak label => @default-return false, move |_,_,_,_,tip| {
                    if ambiguous || label.layout().is_some_and(|text|text.is_ellipsized()){
                        tip.set_text(Some(&path_label));
                        true
                    } else {false}
                }),
            );
            button.add(&label);
            button.connect_clicked(
                glib::clone!(@weak self as browser => move |_| browser.switch(index)),
            );
            button.connect_button_press_event(glib::clone!(@weak self as browser => @default-return glib::Propagation::Proceed,move |_, event| {
                if event.button() == 2 { browser.close_tab(index); return glib::Propagation::Stop; }
                glib::Propagation::Proceed
            }));
            let close = view::button(
                "close-tab",
                "window-close-symbolic",
                tr("Close Tab · Ctrl+W"),
            );
            let close_tab = tr("Close Tab {number}").replace("{number}", &number);
            ui::accessible_name(&close, &format!("{close_tab}, {title}"));
            close.connect_clicked(
                glib::clone!(@weak self as browser => move |_| browser.close_tab(index)),
            );
            row.add(&button);
            row.add(&close);
            // GTK 3 doesn't propagate PRELIGHT from a child to a GtkBox.
            // Paint the enclosing tab for either hit target, keeping only
            // the close glyph's tint as a separate affordance.
            for control in [&button, &close] {
                control.connect_state_flags_changed(
                    glib::clone!(@weak row,@weak button,@weak close => move |_,_| {
                        let style=row.style_context();
                        let state=button.state_flags()|close.state_flags();
                        if state.intersects(gtk::StateFlags::PRELIGHT|gtk::StateFlags::ACTIVE) {
                            style.add_class("pointed");
                        }else{style.remove_class("pointed");}
                        if state.contains(gtk::StateFlags::FOCUSED) {
                            style.add_class("key-focus");
                        }else{style.remove_class("key-focus");}
                    }),
                );
            }
            tabs.add(&row);
            if selected {
                // A newly selected tab may be outside the visible title bar.
                // Scroll just enough to reveal it, keeping older tabs usable.
                row.connect_size_allocate(glib::clone!(@weak tabs => move |row, area| {
                    let Some(viewport) = tabs.parent().and_then(|p| p.downcast::<gtk::Viewport>().ok()) else { return };
                    let Some(adjustment) = viewport.hadjustment() else { return };
                    if let Some((left,_)) = row.translate_coordinates(&tabs,0,0) {
                        adjustment.clamp_page(left as f64, (left+area.width()) as f64);
                    }
                }));
            }
        }
        tabs.show_all();
        // Closing an inactive tab also removes its focused Close button.
        // A middle click while editing the address must leave it alone.
        if had_focus {
            self.focus_files();
        }
    }

    pub(super) fn restore(self: &Rc<Self>) {
        // Folder changes and tab switches supersede a pending mount's
        // request to open its folder when the operation finishes.
        self.navigation.set(self.navigation.get().wrapping_add(1));
        self.notice("");
        self.clear();
        self.stop_monitor();
        self.restore_view();
        let index = self.active.get();
        let tabs = self.tabs.borrow();
        let tab = &tabs[index];
        let place = &tab.place;
        let v = &self.view;
        self.rendering.set(true);
        v.back.set_sensitive(!tab.back.is_empty());
        v.forward.set_sensitive(!tab.forward.is_empty());
        v.up.set_sensitive(place.folder.parent().is_some());
        v.search.set_text(&place.query);
        v.below.set_active(place.recursive);
        v.search_row.set_visible(place.searching());
        view::state(&v.find, place.searching());
        v.path.set_visible_child_name("crumbs");
        drop(tabs);
        self.rendering.set(false);
        self.search_state();
        self.location_controls();
        // Committing an address or switching tabs hides the old control.
        // Give the new folder a keyboard target now. The scan will carry
        // that focus into the file view only if the user leaves it there.
        if self.is_current() {
            self.focus_files();
        }
        self.watch();
        self.scan();
    }

    /// A first scan can discover that a bookmark or physical path leads
    /// to Trash. Reflect that without resetting the user's search or
    /// starting another scan.
    pub(super) fn location_controls(self: &Rc<Self>) {
        let writable = !self.trash();
        self.view.add.set_sensitive(writable);
        self.view.below.set_sensitive(writable);
        self.tab_strip();
        self.breadcrumbs();
        self.places();
    }

    pub(super) fn change(self: &Rc<Self>, folder: PathBuf) {
        self.go(Place::at(folder));
    }

    pub(super) fn go(self: &Rc<Self>, next: Place) {
        self.remember();
        self.tabs.borrow_mut()[self.active.get()].go(next);
        self.restore();
    }

    pub(super) fn step(self: &Rc<Self>, forward: bool) {
        self.remember();
        let moved = self.tabs.borrow_mut()[self.active.get()].step(forward);
        if moved {
            self.restore();
        }
    }

    pub(super) fn up(self: &Rc<Self>) {
        let path = self.folder();
        if let Some(parent) = path.parent() {
            let mut place = Place::at(parent.to_owned());
            place.selected.push(path);
            self.go(place);
        }
    }

    pub(super) fn new_tab(self: &Rc<Self>, folder: PathBuf) {
        if self.tabs.borrow().len() >= MAX_TABS {
            self.notice(tr("Close a tab before opening another."));
            return;
        }
        self.remember();
        let mut tabs = self.tabs.borrow_mut();
        tabs.push(Tab::new(folder));
        self.active.set(tabs.len() - 1);
        drop(tabs);
        self.restore();
    }

    pub(super) fn new_window(&self, folder: PathBuf) {
        if let Some(window) = self.window.upgrade() {
            Self::open(window.application().as_ref(), folder);
        }
    }

    pub(super) fn switch(self: &Rc<Self>, index: usize) {
        if index >= self.tabs.borrow().len() || self.active.get() == index {
            return;
        }
        self.remember();
        self.active.set(index);
        self.restore();
    }

    pub(super) fn cycle(self: &Rc<Self>, next: bool) {
        let count = self.tabs.borrow().len();
        self.switch((self.active.get() + if next { 1 } else { count - 1 }) % count);
    }

    pub(super) fn close_tab(self: &Rc<Self>, index: usize) {
        let count = self.tabs.borrow().len();
        if index >= count {
            return;
        }
        if count == 1 {
            if let Some(peer) = self.peer().filter(|_| self.is_split()) {
                peer.toggle_split();
                return;
            }
            if let Some(window) = self.window.upgrade() {
                window.close();
            }
            return;
        }
        self.tabs.borrow_mut().remove(index);
        let current = self.active.get();
        if current == index {
            self.active.set(current.min(count - 2));
            self.restore();
        } else {
            if index < current {
                self.active.set(current - 1);
            }
            self.tab_strip();
        }
    }

    fn breadcrumbs(self: &Rc<Self>) {
        let area = &self.view.crumbs;
        for child in area.children() {
            area.remove(&child);
        }
        let mut current = self.folder();
        let home = glib::home_dir();
        let bin = operations::trash_root();
        if self.physical(&current) == bin {
            current = bin.clone();
        }
        let remote = network::breadcrumb(&current);
        let root = if current.starts_with(&bin) {
            &bin
        } else if let Some((root, _)) = &remote {
            root
        } else if current.starts_with(&home) {
            &home
        } else {
            Path::new("/")
        };
        let mut chain = current
            .ancestors()
            .take_while(|p| p.starts_with(root))
            .collect::<Vec<_>>();
        chain.reverse();
        // Only the last few ancestors need individual buttons. Ctrl+L always
        // gives access to the entire absolute path.
        let skip = chain.len().saturating_sub(5);
        for (i, path) in chain.into_iter().enumerate().skip(skip) {
            if i > 0 {
                area.add(&ui::icon("go-next-symbolic", 12));
            }
            let title = if path == home {
                tr("Home").into()
            } else if path == bin {
                tr("Recycle Bin").into()
            } else if let Some((_, label)) = remote.as_ref().filter(|(root, _)| root == path) {
                (*label).into()
            } else {
                basename(path)
            };
            let button = gtk::Button::new();
            let text = ui::short(&title, "crumb", 24);
            button.add(&text);
            button.set_tooltip_text(Some(&display(path)));
            if path == current {
                button.style_context().add_class("leaf");
                button.connect_clicked(
                    glib::clone!(@weak self as browser => move |_| browser.edit_location()),
                );
            } else {
                let next = path.to_owned();
                button.connect_clicked(
                    glib::clone!(@weak self as browser => move |_| browser.change(next.clone())),
                );
            }
            area.add(&button);
        }
        let edit = view::button(
            "edit-location",
            "document-edit-symbolic",
            tr("Edit Path · Ctrl+L"),
        );
        edit.connect_clicked(
            glib::clone!(@weak self as browser => move |_| browser.edit_location()),
        );
        area.pack_end(&edit, false, false, 0);
        area.show_all();
    }

    pub(super) fn edit_location(&self) {
        let folder = self.folder();
        let location = &self.view.location;
        let uri = gio::File::for_path(&folder).uri();
        location.set_text(
            folder
                .to_str()
                .filter(|s| !s.contains(char::is_control))
                .unwrap_or(uri.as_str()),
        );
        self.view.path.set_visible_child_name("location");
        location.grab_focus();
        location.select_region(0, -1);
    }

    pub(super) fn enter_location(self: &Rc<Self>) {
        let text = self.view.location.text();
        if text.is_empty() {
            return;
        }
        if !text.starts_with("file://")
            && text
                .split_once("://")
                .is_some_and(|(scheme, _)| !scheme.contains('/'))
        {
            self.view.location.set_text(&display(&self.folder()));
            network::show(self, &text);
            return;
        }
        let path = if text.starts_with("file://") {
            let Some(path) = model::local_uri(&text) else {
                self.notice(tr("Enter a local file path."));
                return;
            };
            path
        } else {
            model::location(&text, &self.folder())
        };
        self.change(path);
    }

    pub(super) fn find(&self) {
        self.view.search_row.show();
        view::state(&self.view.find, true);
        self.view.search.grab_focus();
        self.view.search.select_region(0, -1);
    }

    pub(super) fn end_search(self: &Rc<Self>) {
        self.view.search_row.hide();
        view::state(&self.view.find, false);
        self.rendering.set(true);
        self.view.search.set_text("");
        self.rendering.set(false);
        self.filter();
        self.focus_files();
    }

    pub(super) fn filter(self: &Rc<Self>) {
        if self.rendering.get() {
            return;
        }
        let query = self.view.search.text().to_string();
        let recursive = self.view.below.is_active() && !self.trash();
        let mut tabs = self.tabs.borrow_mut();
        let place = &mut tabs[self.active.get()].place;
        let ending = !self.view.search_row.is_visible();
        if query == place.query && recursive == place.recursive && !(ending && place.searching()) {
            return;
        }
        if ending {
            place.filters = Default::default();
            place.scope = None;
        }
        place.query = query;
        place.recursive = recursive;
        place.selected.clear();
        place.page = 0;
        place.scroll = 0.;
        drop(tabs);
        self.search_state();
        self.clear();
        self.scan();
    }

    pub(super) fn focus_files(&self) {
        // A view preference does not guarantee that its widget is on screen.
        // Sending the Escape key release to an unrealized tree or icon view
        // triggers a GTK critical when leaving an empty folder's path entry.
        let view = &self.view;
        match view.body.visible_child_name().as_deref() {
            Some("table") => view.table.grab_focus(),
            Some("icons") => view.icons.grab_focus(),
            Some("empty") => view.empty_area.grab_focus(),
            _ => {}
        }
    }
}
