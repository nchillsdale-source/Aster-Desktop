//! A bounded result viewport for both launchers. Only the current page gets
//! GTK widgets and icons; a long application list costs a vector of indices.

use super::{actions, catalog, Close, Launcher, Panel, Preferences, SwitchPanel};
use crate::ui::{icon, icon_button};
use gdk::{keys::constants as key, ModifierType, ScrollDirection};
use glib::{clone, Propagation};
use gtk::{prelude::*, EntryIconPosition, Orientation::Horizontal, Orientation::Vertical};
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};

#[derive(Copy, Clone)]
struct Layout {
    cols: usize,
    rows: usize,
    height: i32,
    icon: i32,
}

impl Layout {
    fn new(quick: bool, prefs: &Preferences) -> Self {
        let (cols, rows, height, icon) = match (quick, prefs.grid, prefs.compact) {
            (true, _, _) => (1, 5, 43, 25),
            (false, false, false) => (1, 6, 48, 30),
            (false, false, true) => (1, 8, 36, 22),
            (false, true, false) => (4, 3, 96, 40),
            (false, true, true) => (5, 4, 72, 30),
        };
        Self {
            cols,
            rows,
            height,
            icon,
        }
    }

    fn capacity(self) -> usize {
        self.cols * self.rows
    }

    fn page_start(self, cursor: usize) -> usize {
        cursor / self.capacity() * self.capacity()
    }

    fn position(self, index: usize) -> (i32, i32) {
        let slot = index % self.capacity();
        ((slot % self.cols) as i32, (slot / self.cols) as i32)
    }

    fn viewport_height(self) -> i32 {
        // Two pixels between rows. A fixed viewport prevents the search
        // entry from jumping as matches contract or the last page opens.
        (self.height + 2) * self.rows as i32 - 2
    }
}

struct Browser {
    launcher: Launcher,
    workspace: Weak<u64>,
    apps: Rc<Vec<catalog::App>>,
    matches: RefCell<Vec<usize>>,
    cursor: Cell<usize>,
    favorites: Cell<bool>,
    layout: Layout,
    close: Close,
    entry: gtk::Entry,
    grid: gtk::Grid,
    status: gtk::Label,
    previous: gtk::Button,
    next: gtk::Button,
    tabs: Option<[gtk::Button; 2]>,
    _pin_watch: Option<Rc<dyn Fn()>>,
}

/// A missing settings callback denotes Quick Launch, which always starts
/// in a compact, searchable list of *all* apps regardless of Start settings.
pub(super) fn build(
    launcher: &Launcher,
    settings: Option<SwitchPanel>,
    close: Close,
) -> gtk::Widget {
    let quick = settings.is_none();
    let prefs = launcher.prefs.borrow();
    let root = gtk::Box::new(Vertical, 10);
    root.set_size_request(if quick { 456 } else { 448 }, -1);
    root.style_context().add_class(prefs.accent.class());
    let search = gtk::Box::new(Horizontal, 8);
    let entry = gtk::Entry::new();
    entry.set_icon_from_icon_name(EntryIconPosition::Primary, Some("edit-find-symbolic"));
    entry.set_placeholder_text(Some("Search applications"));
    entry.set_max_length(256);
    if let Some(accessible) = entry.accessible() {
        accessible.set_name("Search applications");
        accessible.set_description("Use the arrow keys to select an app and Enter to open it.");
    }
    entry.style_context().add_class("launch-search");
    search.pack_start(&entry, true, true, 0);
    if let Some(show) = settings {
        let customize = icon_button("preferences-system-symbolic", "Customize Start menu");
        customize.connect_clicked(move |_| show(Panel::Settings));
        search.add(&customize);
    }

    let browser = Rc::new_cyclic(|weak: &std::rc::Weak<Browser>| Browser {
        _pin_watch: (!quick).then(|| {
            launcher.watch(
                clone!(@weak prefs.workspace as _current, @strong weak => move || {
                    if let Some(browser) = weak.upgrade() {
                        browser.render();
                    }
                }),
            )
        }),
        launcher: launcher.clone(),
        workspace: Rc::downgrade(&prefs.workspace),
        apps: launcher.catalog.snapshot(),
        matches: RefCell::new(Vec::new()),
        cursor: Cell::new(0),
        favorites: Cell::new(!quick && prefs.open_favorites),
        layout: Layout::new(quick, &prefs),
        close,
        entry: entry.clone(),
        grid: gtk::Grid::new(),
        status: gtk::Label::new(None),
        previous: icon_button("go-previous-symbolic", "Previous page (Page Up)"),
        next: icon_button("go-next-symbolic", "Next page (Page Down)"),
        tabs: (!quick).then(|| {
            [
                gtk::Button::with_label("All apps"),
                gtk::Button::with_label("Favorites"),
            ]
        }),
    });
    let bottom = !quick && prefs.search_bottom;
    drop(prefs);

    let pager = browser.pager();
    let grid = &browser.grid;
    grid.set_column_homogeneous(true);
    grid.set_row_homogeneous(true);
    grid.set_column_spacing(4);
    grid.set_row_spacing(2);
    grid.set_valign(gtk::Align::Start);
    let viewport = gtk::Box::new(Vertical, 0);
    viewport.set_size_request(-1, browser.layout.viewport_height());
    viewport.add(grid);

    let sections = match (quick, bottom) {
        (true, _) => [&search, &viewport, &pager],
        (false, true) => [&pager, &viewport, &search],
        (false, false) => [&search, &pager, &viewport],
    };
    for section in sections {
        root.add(section);
    }

    // Handle each edit synchronously. Enter immediately after a keystroke
    // must select the new first match, never one from an earlier query.
    entry.connect_changed(clone!(@weak browser => move |entry| {
        let clear = (!entry.text().is_empty()).then_some("edit-clear-symbolic");
        entry.set_icon_from_icon_name(EntryIconPosition::Secondary, clear);
        browser.filter(0);
    }));
    entry.connect_icon_press(|entry, pos, _| {
        if pos == EntryIconPosition::Secondary {
            entry.set_text("");
        }
        entry.grab_focus();
    });
    entry.connect_activate(clone!(@weak browser => move |_| {
        if let Some(index) = browser.selected() {
            browser.open(index);
        }
    }));
    entry.connect_key_press_event(
        clone!(@weak browser => @default-return Propagation::Proceed,
            move |_, event| browser.key(event)
        ),
    );
    glib::idle_add_local_once(clone!(@weak browser => move || {
        if browser.workspace.upgrade().is_some() {
            browser.entry.grab_focus();
        }
    }));
    browser.filter(0);

    // This root handler owns the view model. All handlers on children owned
    // by the model capture it weakly to avoid a GTK/Rc reference cycle.
    let scroll = Cell::new(0.0);
    root.add_events(gdk::EventMask::SCROLL_MASK | gdk::EventMask::SMOOTH_SCROLL_MASK);
    root.connect_scroll_event(move |_, event| {
        let delta = match event.direction() {
            ScrollDirection::Down => 1.0,
            ScrollDirection::Up => -1.0,
            ScrollDirection::Smooth => event.delta().1,
            _ => return Propagation::Proceed,
        };
        scroll.set(scroll.get() + delta);
        if scroll.get().abs() >= 1.0 {
            browser.page(scroll.get() > 0.0);
            scroll.set(0.0);
        }
        Propagation::Stop
    });
    root.upcast()
}

impl Browser {
    fn pager(self: &Rc<Self>) -> gtk::Box {
        let row = gtk::Box::new(Horizontal, 4);
        if let Some(tabs) = &self.tabs {
            for (i, button) in tabs.iter().enumerate() {
                button.set_focus_on_click(false);
                button.style_context().add_class("launch-tab");
                button.set_tooltip_text(Some(if i == 0 {
                    "All apps (Ctrl+1)"
                } else {
                    "Favorites (Ctrl+2)"
                }));
                button.connect_clicked(clone!(@weak self as ui => move |_| ui.tab(i == 1)));
                row.add(button);
            }
        } else {
            let hints = gtk::Label::new(Some("↑ ↓   Navigate       ↵   Open"));
            hints.style_context().add_class("launch-note");
            row.add(&hints);
        }
        self.status.style_context().add_class("launch-note");
        self.status.set_ellipsize(pango::EllipsizeMode::End);
        self.status.set_max_width_chars(18);
        self.status.set_single_line_mode(true);
        self.status.set_xalign(1.0);
        self.status.set_margin_end(4);
        row.pack_start(&self.status, true, true, 0);
        for (forward, button) in [(false, &self.previous), (true, &self.next)] {
            button.set_focus_on_click(false);
            button.connect_clicked(clone!(@weak self as ui => move |_| ui.page(forward)));
            row.add(button);
        }
        row
    }

    fn key(self: &Rc<Self>, event: &gdk::EventKey) -> Propagation {
        let ctrl = event.state().contains(ModifierType::CONTROL_MASK);
        let cols = self.layout.cols as isize;
        // Preserve caret editing. Alt+Left/Right always moves between tiles;
        // plain Left/Right does so only when the text field is empty.
        let tiles = cols > 1
            && (self.entry.text().is_empty() || event.state().contains(ModifierType::MOD1_MASK));
        match event.keyval() {
            key::Down | key::KP_Down => self.step(cols),
            key::Up | key::KP_Up => self.step(-cols),
            key::Right if tiles => self.step(1),
            key::Left if tiles => self.step(-1),
            key::Page_Down => self.page(true),
            key::Page_Up => self.page(false),
            key::_1 if ctrl && self.tabs.is_some() => self.tab(false),
            key::_2 if ctrl && self.tabs.is_some() => self.tab(true),
            key::p | key::P if ctrl && self.tabs.is_some() => {
                if let Some(index) = self.selected() {
                    self.pin(index);
                }
            }
            key::d | key::D if ctrl && self.tabs.is_some() => {
                if let Some(index) = self.selected() {
                    self.toggle(index);
                }
            }
            _ => return Propagation::Proceed,
        }
        Propagation::Stop
    }

    /// Copy the catalog index before an action can replace the filtered list.
    fn selected(&self) -> Option<usize> {
        self.matches.borrow().get(self.cursor.get()).copied()
    }

    fn tab(self: &Rc<Self>, favorites: bool) {
        self.favorites.set(favorites);
        self.filter(0);
        self.entry.grab_focus();
    }

    fn step(self: &Rc<Self>, offset: isize) {
        let next = self.cursor.get().saturating_add_signed(offset);
        let Some(last) = self.matches.borrow().len().checked_sub(1) else {
            return;
        };
        let current = self.cursor.replace(next.min(last));
        if self.layout.page_start(current) != self.layout.page_start(self.cursor.get()) {
            self.render();
        } else {
            self.highlight(current, false);
            self.highlight(self.cursor.get(), true);
        }
    }

    fn highlight(&self, index: usize, active: bool) {
        let (x, y) = self.layout.position(index);
        if let Some(cell) = self.grid.child_at(x, y) {
            mark(&cell, active);
        }
    }

    fn page(self: &Rc<Self>, forward: bool) {
        let start = self.layout.page_start(self.cursor.get());
        let stride = self.layout.capacity();
        let target = if forward {
            start + stride
        } else {
            start.saturating_sub(stride)
        };
        if target != start && target < self.matches.borrow().len() {
            self.cursor.set(target);
            self.render();
        }
    }

    fn filter(self: &Rc<Self>, cursor: usize) {
        let prefs = self.launcher.prefs.borrow();
        let matches = catalog::search(&self.apps, &self.entry.text(), |id| {
            !self.favorites.get() || prefs.favorites.contains(id)
        });
        self.cursor.set(cursor.min(matches.len().saturating_sub(1)));
        self.matches.replace(matches);
        if let Some([all, favorites]) = &self.tabs {
            mark(all, !self.favorites.get());
            mark(favorites, self.favorites.get());
        }
        self.render();
    }

    fn render(self: &Rc<Self>) {
        for child in self.grid.children() {
            self.grid.remove(&child);
        }
        let matches = self.matches.borrow();
        let total = matches.len();
        let start = self.layout.page_start(self.cursor.get());
        let end = (start + self.layout.capacity()).min(total);
        self.previous.set_sensitive(start > 0);
        self.next.set_sensitive(end < total);
        self.status.style_context().remove_class("launch-error");
        self.status.set_tooltip_text(None);

        if total == 0 {
            self.status.set_text("0 apps");
            let message = if self.favorites.get() && self.entry.text().is_empty() {
                "Star an app in All apps to add it here."
            } else {
                "No matching applications"
            };
            let empty = gtk::Label::new(Some(message));
            empty.style_context().add_class("launch-note");
            empty.set_size_request(-1, self.layout.viewport_height());
            self.grid.attach(&empty, 0, 0, 1, 1);
        } else {
            let count = match total {
                1 => "1 app".to_string(),
                n if n <= self.layout.capacity() => format!("{n} apps"),
                _ => format!("{}–{end} of {total}", start + 1),
            };
            self.status.set_text(&count);
            for index in start..end {
                let item = self.item(matches[index]);
                let (x, y) = self.layout.position(index);
                self.grid.attach(&item, x, y, 1, 1);
                mark(&item, index == self.cursor.get());
            }
            // GTK Grid collapses absent columns. Retain tile width even if
            // only one app matches by explicitly allocating the empty cells.
            for x in end - start..self.layout.cols {
                self.grid
                    .attach(&gtk::Box::new(Horizontal, 0), x as i32, 0, 1, 1);
            }
        }
        self.grid.show_all();
    }

    fn item(self: &Rc<Self>, index: usize) -> gtk::Overlay {
        let app = &self.apps[index];
        let tile = self.layout.cols > 1;
        let cell = gtk::Overlay::new();
        cell.set_size_request(-1, self.layout.height);
        let open = gtk::Button::new();
        open.style_context().add_class("launch-app");
        open.set_focus_on_click(false);
        open.set_tooltip_text(Some(&app.name));
        if let Some(accessible) = open.accessible() {
            accessible.set_name(&app.name);
        }
        open.connect_clicked(clone!(@weak self as ui => move |_| ui.open(index)));
        let content = gtk::Box::new(
            if tile { Vertical } else { Horizontal },
            if tile { 6 } else { 12 },
        );
        content.set_valign(gtk::Align::Center);
        let image = if let Some(gicon) = app.info.icon() {
            let image = gtk::Image::from_gicon(&gicon, gtk::IconSize::Dialog);
            image.set_pixel_size(self.layout.icon);
            image
        } else {
            icon("application-x-executable-symbolic", self.layout.icon)
        };
        content.add(&image);
        let name = gtk::Label::new(Some(&app.name));
        name.set_ellipsize(pango::EllipsizeMode::End);
        name.set_single_line_mode(true);
        // Width comes from the fixed panel, never an arbitrarily long name.
        name.set_max_width_chars(1);
        if tile {
            open.style_context().add_class("launch-tile");
            content.add(&name);
        } else {
            name.set_xalign(0.0);
            content.pack_start(&name, true, true, 0);
            if !app.detail.is_empty() && app.detail != app.name {
                let detail = gtk::Label::new(Some(&app.detail));
                detail.set_ellipsize(pango::EllipsizeMode::End);
                detail.set_max_width_chars(16);
                detail.set_single_line_mode(true);
                detail.style_context().add_class("launch-note");
                content.pack_end(&detail, false, false, 0);
            }
        }
        open.add(&content);
        cell.add(&open);
        if self.tabs.is_some() {
            let favorite = self.launcher.prefs.borrow().favorites.contains(&app.id);
            let (symbol, tip) = if favorite {
                ("starred-symbolic", "Remove from favorites")
            } else {
                ("non-starred-symbolic", "Add to favorites")
            };
            let star = icon_button(symbol, tip);
            if let Some(accessible) = star.accessible() {
                accessible.set_name(&format!("{tip}, {}", app.name));
            }
            star.set_halign(gtk::Align::End);
            star.set_valign(if tile {
                gtk::Align::Start
            } else {
                gtk::Align::Center
            });
            star.set_focus_on_click(false);
            star.style_context().add_class("launch-star");
            if favorite {
                star.style_context().add_class("launch-pinned");
            }
            star.connect_clicked(clone!(@weak self as ui => move |_| ui.toggle(index)));
            cell.add_overlay(&star);

            let pinned = self.launcher.pinned(&app.id);
            let title = if pinned {
                "Unpin from taskbar"
            } else {
                "Pin to taskbar"
            };
            let pin = icon_button("view-pin-symbolic", title);
            pin.style_context().add_class("launch-pin");
            if pinned {
                pin.style_context().add_class("launch-pinned");
            }
            if let Some(accessible) = pin.accessible() {
                accessible.set_name(&format!("{title}, {}", app.name));
            }
            pin.set_focus_on_click(false);
            pin.set_halign(if tile {
                gtk::Align::Start
            } else {
                gtk::Align::End
            });
            pin.set_valign(star.valign());
            if !tile {
                content.set_margin_end(56);
                pin.set_margin_end(31);
            }
            pin.connect_clicked(clone!(@weak self as ui => move |_| ui.pin(index)));
            cell.add_overlay(&pin);
            open.connect_button_press_event(clone!(@weak self as ui => @default-return Propagation::Proceed, move |button, event| {
                if event.button() == 3 {
                    ui.context(button, index);
                    return Propagation::Stop;
                }
                Propagation::Proceed
            }));
            open.connect_popup_menu(
                clone!(@weak self as ui => @default-return false, move |button| {
                    ui.context(button, index);
                    true
                }),
            );
        }
        cell
    }

    fn context(self: &Rc<Self>, button: &gtk::Button, index: usize) {
        let app = &self.apps[index];
        let menu = actions::popup(&self.grid, button);
        let body = crate::ui::vbox(2);
        let pin = if self.launcher.pinned(&app.id) {
            "Unpin from taskbar"
        } else {
            "Pin to taskbar"
        };
        let star = if self.launcher.prefs.borrow().favorites.contains(&app.id) {
            "Remove from favorites"
        } else {
            "Add to favorites"
        };
        body.add(&actions::action(
            &menu,
            "view-pin-symbolic",
            pin,
            clone!(@weak self as ui => move || ui.pin(index)),
        ));
        body.add(&actions::action(
            &menu,
            "starred-symbolic",
            star,
            clone!(@weak self as ui => move || ui.toggle(index)),
        ));
        actions::present(&menu, &body);
    }

    fn pin(&self, index: usize) {
        if self.workspace.upgrade().is_none() {
            return;
        }
        let id = &self.apps[index].id;
        if !self.launcher.set_pin(id, !self.launcher.pinned(id)) {
            self.error("Couldn’t save pin");
        }
        self.entry.grab_focus();
    }

    fn toggle(self: &Rc<Self>, index: usize) {
        if self.workspace.upgrade().is_none() {
            return;
        }
        self.launcher.edit(|p| p.toggle(&self.apps[index].id));
        self.filter(self.cursor.get());
        self.entry.grab_focus();
        if self.launcher.prefs.borrow().unsaved {
            self.error("Couldn’t save favorites");
        }
    }

    fn open(&self, index: usize) {
        if self.workspace.upgrade().is_none() {
            return;
        }
        if let Err(error) = self.apps[index].launch(&self.entry.display()) {
            self.error(&format!("Couldn’t launch · {error}"));
            return;
        }
        if self.tabs.is_none() || !self.launcher.prefs.borrow().keep_open {
            (self.close)();
        }
    }

    fn error(&self, message: &str) {
        self.status.style_context().add_class("launch-error");
        self.status.set_text(message);
        self.status.set_tooltip_text(Some(message));
    }
}

fn mark(widget: &impl IsA<gtk::Widget>, active: bool) {
    if active {
        widget.style_context().add_class("launch-active");
    } else {
        widget.style_context().remove_class("launch-active");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_has_bounded_viewport_and_consistent_page_indices() {
        for quick in [true, false] {
            for grid in [true, false] {
                for compact in [true, false] {
                    let prefs = Preferences {
                        grid,
                        compact,
                        ..Preferences::default()
                    };
                    let layout = Layout::new(quick, &prefs);
                    assert!(layout.viewport_height() <= 304);
                    for index in 0..500 {
                        let (x, y) = layout.position(index);
                        assert!(x >= 0 && x < layout.cols as i32);
                        assert!(y >= 0 && y < layout.rows as i32);
                        let offset = y as usize * layout.cols + x as usize;
                        assert_eq!(layout.page_start(index) + offset, index);
                    }
                }
            }
        }
    }
}
