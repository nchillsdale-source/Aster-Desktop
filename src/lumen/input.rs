//! Connect persistent controls once. Tabs only swap the navigation model,
//! so a reopened directory can't accumulate extra key or mouse handlers.
use super::*;
use actions::Action;
use gdk::{keys::constants as key, ModifierType as M};
use views::{Change, Mode};

impl Browser {
    pub(super) fn connect(self: &Rc<Self>, window: &gtk::Window) {
        let v = &self.view;
        window.connect_key_press_event(glib::clone!(@weak self as browser => @default-return glib::Propagation::Proceed, move |_,event| {
            if browser.key(event.keyval(),event.state()) {glib::Propagation::Stop} else {glib::Propagation::Proceed}
        }));
        v.root.connect_size_allocate(
            glib::clone!(@weak self as browser => move |_,rect| browser.layout(rect.width())),
        );
        self.connect_divider(&v.split);
        // GtkTreeView has already allocated its header buttons when the
        // scroller emits size-allocate. Hiding a column in that signal can
        // leave a permanent gap above the next column. Schedule one update
        // when we cross a width boundary and use the final allocation.
        let pending = Rc::new(Cell::new(false));
        let last = Rc::new(Cell::new(None));
        v.details.connect_size_allocate(
            glib::clone!(@weak v.table as table => move |scroll, rect| {
                if last.get() == Some(detail_columns(rect.width())) || pending.replace(true) {
                    return;
                }
                glib::idle_add_local_once(glib::clone!(@weak scroll, @weak table, @strong last, @strong pending => move || {
                    pending.set(false);
                    let visible = detail_columns(scroll.allocated_width());
                    if last.replace(Some(visible)) == Some(visible) { return; }
                    for (column, show) in table.columns().into_iter().skip(1).zip(visible) {
                        column.set_visible(show);
                    }
                }));
            }),
        );
        window.connect_focus_in_event(glib::clone!(@weak self as browser => @default-return glib::Propagation::Proceed, move |_,_| {
            let favorites=Preferences::load().favorites;
            if browser.prefs.borrow().favorites!=favorites {
                browser.prefs.borrow_mut().favorites=favorites;
                browser.places();
            }
            glib::Propagation::Proceed
        }));
        v.location.connect_activate(
            glib::clone!(@weak self as browser => move |_|browser.enter_location()),
        );
        v.search.connect_search_changed(
            glib::clone!(@weak self as browser => move |_|browser.filter()),
        );
        v.search.connect_stop_search(
            glib::clone!(@weak self as browser => move |_|browser.end_search()),
        );
        v.search
            .connect_activate(glib::clone!(@weak self as browser => move |_|{
                browser.filter();
                if browser.current.borrow().is_some() { return; }
                let first=browser.listing.borrow().entries.first().map(|e|e.path.clone());
                if let Some(path)=first {browser.activate(path);}
            }));
        v.below
            .connect_toggled(glib::clone!(@weak self as browser => move |_|browser.filter()));
        v.back
            .connect_clicked(glib::clone!(@weak self as browser => move |_| browser.step(false)));
        v.forward
            .connect_clicked(glib::clone!(@weak self as browser => move |_| browser.step(true)));
        v.up.connect_clicked(glib::clone!(@weak self as browser => move |_| browser.up()));
        v.new_tab.connect_clicked(
            glib::clone!(@weak self as browser => move |_| browser.new_tab(browser.folder())),
        );
        v.more.connect_clicked(
            glib::clone!(@weak self as browser => move |b| browser.menu(b,None,true)),
        );
        for (button, act) in [
            (&v.bookmark, Action::Bookmark),
            (&v.reload, Action::Refresh),
            (&v.find, Action::Find),
            (&v.toggle, Action::Sidebar),
            (&v.preview, Action::Preview),
            (&v.add, Action::NewFolder),
            (&v.empty_bin, Action::EmptyBin),
            (&v.list, Action::Layout(Mode::Details)),
            (&v.grid, Action::Layout(Mode::Icons)),
            (&v.options, Action::ViewOptions),
        ] {
            button.connect_clicked(glib::clone!(@weak self as browser => move |_|browser.act(act)));
        }
        v.previous
            .connect_clicked(glib::clone!(@weak self as browser => move |_|browser.page_by(false)));
        v.next
            .connect_clicked(glib::clone!(@weak self as browser => move |_|browser.page_by(true)));
        for (column, (key, _)) in v.table.columns().iter().zip(Order::ALL) {
            column.connect_clicked(
                glib::clone!(@weak self as browser => move |_|browser.act(Action::Order(key))),
            );
        }
        v.table
            .connect_row_activated(glib::clone!(@weak self as browser => move |_,row,_| {
                if let Some(path)=browser.path_at(row) {browser.activate(path);}
            }));
        v.icons
            .connect_item_activated(glib::clone!(@weak self as browser => move |_,row| {
                if let Some(path)=browser.path_at(row) {browser.activate(path);}
            }));
        v.table.selection().connect_changed(
            glib::clone!(@weak self as browser => move |_| browser.selection_changed()),
        );
        v.icons.connect_selection_changed(
            glib::clone!(@weak self as browser => move |_|browser.selection_changed()),
        );
        for widget in [
            v.table.clone().upcast::<gtk::Widget>(),
            v.icons.clone().upcast(),
            v.empty_area.clone().upcast(),
        ] {
            widget.add_events(gdk::EventMask::BUTTON_PRESS_MASK);
            widget.connect_button_press_event(glib::clone!(@weak self as browser => @default-return glib::Propagation::Proceed, move |w,event| {
                let (x,y)=event.position();
                if browser.press(w,event.button(),x as i32,y as i32){glib::Propagation::Stop}else{glib::Propagation::Proceed}
            }));
            widget.connect_popup_menu(
                glib::clone!(@weak self as browser => @default-return false,move |w| {
                    browser.menu(w,None,false); true
                }),
            );
            self.accept_drop(&widget, None);
            if !widget.is::<gtk::EventBox>() {
                self.offer_files(&widget);
            }
        }
        self.operations.connect_busy_changed(
            glib::clone!(@weak self as browser => move || browser.update_bin_action()),
        );
        self.operations
            .connect_completed(glib::clone!(@weak self as browser => move |report| {
                if !report.changed { return; }
                browser.remember();
                let folder=browser.folder();
                let actual=browser.physical(&folder);
                let created=report.created.into_iter()
                    .filter(|p|p.parent()==Some(actual.as_path()))
                    .filter_map(|p|p.file_name().map(|name|folder.join(name)))
                    .collect::<Vec<_>>();
                if !created.is_empty() {
                    let mut tabs=browser.tabs.borrow_mut();
                    let place=&mut tabs[browser.active.get()].place;
                    place.selected=created;
                    place.scroll=0.;
                    place.page=0;
                    place.query.clear();
                    // Clearing an entry can synchronously fire search-changed.
                    // Never keep a mutable tab borrow across a GTK callback.
                    drop(tabs);
                    browser.view.search.set_text("");
                }
                browser.scan();
            }));
    }

    /// The saved value is the right pane's logical width. GtkPaned reports
    /// the left pane's position and reserves a theme-dependent handle in
    /// between. Use the measured child widths so no handle pixels get saved.
    fn connect_divider(self: &Rc<Self>, split: &gtk::Paned) {
        split.connect_size_allocate(glib::clone!(@weak self as browser => move |split, _| {
            let pane = &browser.preview.root;
            if !pane.is_visible() || split.min_position() > split.max_position() {
                return;
            }
            let available = split.position() + pane.allocated_width();
            let target = (available - browser.prefs.borrow().preview_width)
                .clamp(split.min_position(), split.max_position());
            if target != split.position() {
                split.set_position(target);
            }
        }));
        // GTK's own gesture handles pointer grabs, touch and keyboard moves.
        // It may consume the button release. Record only position changes
        // originating in an input gesture, never a layout clamp or a click
        // on the text, a scrollbar, a tab or the media controls.
        split.connect_position_notify(glib::clone!(@weak self as browser => move |split| {
            use gdk::EventType::*;
            let Some(event) = gtk::current_event() else { return };
            let editing = match event.event_type() {
                MotionNotify => event.state().is_some_and(|s| s.contains(M::BUTTON1_MASK)),
                TouchUpdate => true,
                KeyPress => split.has_focus(),
                _ => false,
            };
            if !editing || !browser.preview.root.is_visible() {
                return;
            }
            let Some(files) = split.child1() else { return };
            let available = files.allocated_width() + browser.preview.root.allocated_width();
            let width = (available - split.position()).clamp(model::PREVIEW_MIN, 8192);
            browser.prefs.borrow_mut().preview_width = width;
            // Coalesce a drag and flush a pending change on window close.
            if let Some(timer) = browser.divider_save.take() {
                timer.remove();
            }
            let timer = glib::timeout_add_local_once(Duration::from_millis(160),
                glib::clone!(@weak browser => move || {
                    browser.divider_save.take();
                    browser.save_divider();
                }));
            browser.divider_save.set(Some(timer));
        }));
    }

    pub(super) fn key(self: &Rc<Self>, keyval: gdk::keys::Key, state: M) -> bool {
        let k = keyval.to_lower();
        let ctrl = state.contains(M::CONTROL_MASK);
        let alt = state.contains(M::MOD1_MASK);
        let shift = state.contains(M::SHIFT_MASK);
        let v = &self.view;
        // Copying text in a read-only preview must not replace the clipboard
        // with a file URI. Delete there must never trash the selected file.
        let focus = self
            .window
            .upgrade()
            .and_then(|window| window.focused_widget());
        // While a menu is open, Escape and navigation belong to it. File
        // operations such as Delete must not run underneath a focused menu.
        if focus
            .as_ref()
            .is_some_and(|widget| widget.ancestor(gtk::Popover::static_type()).is_some())
        {
            return false;
        }
        let text =
            focus.is_some_and(|focus| focus.is::<gtk::Entry>() || focus.is::<gtk::TextView>());
        if state.intersects(M::SUPER_MASK | M::META_MASK) {
            return false;
        }
        if ctrl && !alt && matches!(k, key::Tab | key::ISO_Left_Tab) {
            self.cycle(!shift);
            return true;
        }
        // Producing '+' requires Shift on many keyboard layouts. Handle it
        // before Ctrl+Shift's file actions, and keep text editing untouched.
        if ctrl && !alt && !text && matches!(k, key::plus | key::KP_Add | key::equal) {
            self.change_view(Change::Zoom(1));
            return true;
        }
        if ctrl && shift && !alt {
            match k {
                key::n => self.act(Action::NewFolder),
                // The nested compositor reserves Ctrl+Alt+N for system
                // status. This binding works in both Aster sessions.
                key::f => self.act(Action::NewFile),
                key::c if !text => self.act(Action::CopyPath),
                _ => return false,
            }
        } else if ctrl && alt && !shift && k == key::n {
            self.act(Action::NewFile);
        } else if ctrl && !alt && !shift {
            match k {
                key::t => self.new_tab(self.folder()),
                key::n => self.new_window(self.folder()),
                key::w => self.close_tab(self.active.get()),
                key::l => self.edit_location(),
                key::f => self.find(),
                key::r => self.act(Action::Refresh),
                key::h => self.act(Action::Hidden),
                key::d => self.toggle_bookmark(),
                key::_1 => self.act(Action::Layout(Mode::Details)),
                key::_2 => self.act(Action::Layout(Mode::Icons)),
                key::_3 => self.act(Action::Layout(Mode::Compact)),
                key::_4 => self.act(Action::Layout(Mode::Tiles)),
                key::_5 => self.act(Action::Layout(Mode::Gallery)),
                key::Page_Down => self.page_by(true),
                key::Page_Up => self.page_by(false),
                _ if text => return false,
                key::minus | key::KP_Subtract => self.change_view(Change::Zoom(-1)),
                key::_0 | key::KP_0 => self.change_view(Change::ResetSize),
                key::a => {
                    if self.prefs.borrow().grid {
                        v.icons.select_all()
                    } else {
                        v.table.selection().select_all()
                    }
                }
                key::c => self.act(Action::Copy),
                key::x => self.act(Action::Cut),
                key::v => self.act(Action::Paste),
                _ => return false,
            }
        } else if alt && !ctrl && !shift {
            match k {
                key::Left => self.step(false),
                key::Right => self.step(true),
                key::Up => self.up(),
                key::Home => self.change(glib::home_dir()),
                key::Return => self.act(Action::Properties),
                _ => return false,
            }
        } else if !alt && !ctrl && !shift {
            match k {
                key::Escape if v.path.visible_child_name().as_deref() == Some("location") => {
                    v.path.set_visible_child_name("crumbs");
                    self.focus_files();
                }
                key::Escape if v.search_row.is_visible() => self.end_search(),
                key::Escape if v.notice.is_visible() => self.notice(""),
                key::Escape => {
                    v.table.selection().unselect_all();
                    v.icons.unselect_all();
                }
                key::F1 => self.act(Action::Help),
                key::F4 => self.act(Action::Preview),
                key::F5 => self.act(Action::Refresh),
                key::F9 => self.act(Action::Sidebar),
                key::F10 => self.menu(&v.more, None, true),
                _ if text => return false,
                key::F2 => self.act(Action::Rename),
                key::Delete => self.act(Action::Trash),
                key::BackSpace => self.up(),
                key::slash => {
                    self.edit_location();
                    v.location.set_text("/");
                    v.location.set_position(-1);
                }
                _ => return false,
            }
        } else {
            return false;
        }
        true
    }

    fn press(self: &Rc<Self>, w: &gtk::Widget, button: u32, x: i32, y: i32) -> bool {
        if button == 8 || button == 9 {
            self.step(button == 9);
            return true;
        }
        if !matches!(button, 2 | 3) {
            return false;
        }
        let v = &self.view;
        let grid = self.prefs.borrow().grid;
        let row = if w.is::<gtk::IconView>() {
            v.icons.path_at_pos(x, y)
        } else if w.is::<gtk::TreeView>() {
            v.table.path_at_pos(x, y).and_then(|v| v.0)
        } else {
            None
        };
        if button == 2 {
            let folder = row
                .as_ref()
                .and_then(|r| self.entry_at(r))
                .filter(|entry| entry.folder && !self.trash())
                .map(|entry| entry.path.clone());
            if let Some(path) = folder {
                self.new_tab(path);
            }
            return true;
        }
        let selected = row.as_ref().is_some_and(|path| {
            if grid {
                v.icons.path_is_selected(path)
            } else {
                v.table.selection().path_is_selected(path)
            }
        });
        if !selected {
            v.icons.unselect_all();
            v.table.selection().unselect_all();
            if let Some(path) = row {
                if grid {
                    v.icons.select_path(&path);
                } else {
                    v.table.selection().select_path(&path);
                }
            }
        }
        self.menu(w, Some((x, y)), false);
        true
    }
}

/// Keep the filename visible even if the user gives most of a narrow
/// window to the preview pane. The last two columns have different widths.
fn detail_columns(width: i32) -> [bool; 3] {
    [width >= 300, width >= 575, width >= 430]
}
