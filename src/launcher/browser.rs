//! A bounded result viewport for both launchers. Only the current page gets
//! GTK widgets and icons; a long application list costs a vector of indices.

mod navigation;

use super::{
    actions,
    catalog::{self, Hit, SETTINGS},
    folders::{Folder, GroupBy, View},
    Callback, Launcher, Preferences,
};
use crate::locale::tr;
use crate::ui::{icon, icon_button};
use gdk::{keys::constants as key, ModifierType, ScrollDirection};
use glib::{clone, Propagation};
use gtk::{prelude::*, EntryIconPosition, Orientation::Horizontal, Orientation::Vertical};
use navigation::Navigation;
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

/// The Start editor previews the real menu's page density without
/// allocating a duplicate app list or reading any user favorites.
pub(super) fn menu_shape(prefs: &Preferences) -> (usize, usize) {
    let layout = match prefs.opening_view() {
        View::Folders(by) => Layout::index(by),
        _ => Layout::new(false, prefs),
    };
    (layout.cols, layout.rows)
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

    fn index(by: GroupBy) -> Self {
        Self {
            cols: if by == GroupBy::Category { 2 } else { 5 },
            rows: 6,
            height: 46,
            icon: 21,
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
    apps: Rc<catalog::Apps>,
    matches: RefCell<Vec<Hit>>,
    cursor: Cell<usize>,
    view: Cell<View>,
    // Active group and index to restore on the way back.
    folder: Cell<Option<(Folder, usize)>>,
    app_layout: Layout,
    close: Callback,
    entry: gtk::Entry,
    grid: gtk::Grid,
    status: gtk::Label,
    previous: gtk::Button,
    next: gtk::Button,
    navigation: Option<Navigation>,
    _pin_watch: Option<Rc<super::Observer>>,
}

/// A missing Start customization callback denotes Quick Launcher, which starts
/// in a compact, searchable list of *all* apps regardless of Start settings.
pub(super) fn build(
    launcher: &Launcher,
    customize_start: Option<Callback>,
    close: Callback,
) -> gtk::Widget {
    let quick = customize_start.is_none();
    let prefs = launcher.prefs.borrow();
    let root = gtk::Box::new(Vertical, 10);
    root.set_widget_name("application-browser");
    root.set_size_request(if quick { 456 } else { 448 }, -1);
    root.style_context().add_class(prefs.accent.class());
    let search = gtk::Box::new(Horizontal, 8);
    let entry = gtk::Entry::new();
    // Let the search field absorb the difference between translated
    // button labels instead of widening Start past its grid.
    entry.set_width_chars(12);
    if !quick {
        // Leave enough room for the search hint on a normal display. The
        // toolbar can still contract with a narrow window or larger labels.
        entry.set_max_width_chars(18);
    }
    entry.set_icon_from_icon_name(EntryIconPosition::Primary, Some("edit-find-symbolic"));
    entry.set_placeholder_text(Some(tr("Search applications")));
    entry.set_max_length(256);
    if let Some(accessible) = entry.accessible() {
        accessible.set_name(tr("Search applications"));
    }
    entry.style_context().add_class("launch-search");
    entry.style_context().add_class("aster-search");
    search.pack_start(&entry, true, true, 0);
    if !quick {
        if let Some(open) = launcher.open_help.borrow().clone() {
            let guide = icon_button("aster-user-guide", tr("Aster User Guide · F1"));
            guide.set_widget_name("start-user-guide");
            guide.connect_clicked(clone!(@weak prefs.workspace as _current => move |b| {
                if b.is_mapped() { open(false); }
            }));
            search.add(&guide);
        }
        if let Some(open) = launcher.open_overview.borrow().clone() {
            let overview = icon_button("aster-overview", tr("Window Overview · Super+Tab"));
            overview.set_widget_name("open-window-overview");
            overview.connect_clicked(clone!(@weak prefs.workspace as _current => move |b| {
                if b.is_mapped() { open(); }
            }));
            search.add(&overview);
        }
    }
    if let Some(open) = launcher.open_palette.borrow().clone() {
        let palette = icon_button("system-run-symbolic", tr("Command Palette · Ctrl+Shift+P"));
        palette.set_widget_name("open-command-palette");
        palette.connect_clicked(clone!(@weak prefs.workspace as _current => move |b|{
            if b.is_mapped() {open();}
        }));
        search.add(&palette);
    }
    if let Some(show) = customize_start {
        if let Some(open) = launcher.open_settings.borrow().clone() {
            let button = gtk::Button::with_label(tr(SETTINGS));
            button.set_widget_name("start-aster-settings");
            button.set_tooltip_text(Some(tr("Open Aster Settings · Ctrl+Alt+S")));
            button.style_context().add_class("launch-tab");
            if let Some(accessible) = button.accessible() {
                accessible.set_name(tr(SETTINGS));
                accessible.set_description(tr("Open Desktop Preferences"));
            }
            button.connect_clicked(clone!(@weak prefs.workspace as _current => move |button| {
                if button.is_mapped() {
                    open();
                }
            }));
            search.add(&button);
            // Make the two adjacent controls distinct. The tool icon
            // customizes Start, while the text button opens all settings.
            let divider = gtk::Separator::new(Vertical);
            divider.set_margin_top(8);
            divider.set_margin_bottom(8);
            search.add(&divider);
        }
        let customize = icon_button("preferences-system-symbolic", tr("Customize Start Menu"));
        customize.connect_clicked(move |_| show());
        search.add(&customize);
        if let Some(open) = launcher
            .open_power
            .borrow()
            .clone()
            .filter(|_| !prefs.hide_power)
        {
            let button = gtk::Button::with_label(tr("Power"));
            button.set_widget_name("start-power");
            button.style_context().add_class("secondary");
            button.set_height_request(44);
            let glyph = icon("aster-power", 16);
            glyph.set_margin_end(4);
            button.set_image(Some(&glyph));
            button.set_always_show_image(true);
            let help = tr("Lock, suspend, sign out, restart or shut down");
            button.set_tooltip_text(Some(help));
            if let Some(info) = button.accessible() {
                info.set_name(tr("Power"));
                info.set_description(help);
            }
            button.connect_clicked(clone!(@weak prefs.workspace as _current => move |button| {
                if button.is_mapped() { open(); }
            }));
            search.add(&button);
        }
    }

    let browser = Rc::new_cyclic(|weak: &std::rc::Weak<Browser>| Browser {
        _pin_watch: (!quick).then(|| {
            launcher.watch(
                clone!(@weak prefs.workspace as _current, @strong weak => move |change| {
                    if !matches!(change, super::Change::Shortcuts) {
                        return; // Keep the open menu's original catalog.
                    }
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
        view: Cell::new(if quick {
            View::All
        } else {
            prefs.opening_view()
        }),
        folder: Cell::new(None),
        app_layout: Layout::new(quick, &prefs),
        close,
        entry: entry.clone(),
        grid: gtk::Grid::new(),
        status: gtk::Label::new(None),
        previous: icon_button("go-previous-symbolic", tr("Previous Page (Page Up)")),
        next: icon_button("go-next-symbolic", tr("Next Page (Page Down)")),
        navigation: (!quick).then(Navigation::new),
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
    viewport.set_size_request(-1, browser.app_layout.viewport_height());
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
        if let Some(hit) = browser.selected() {
            browser.open(hit);
        }
    }));
    entry.connect_key_press_event(
        clone!(@weak browser => @default-return Propagation::Proceed,
            move |_, event| browser.key(event)
        ),
    );
    // Focus can move to a tile, a page button or a pin via Tab. Keep the
    // search shortcut local so it never takes over an unrelated text field.
    root.connect_key_press_event(clone!(@weak entry, @weak browser => @default-return Propagation::Proceed, move |_, event| {
        if browser.view_key(event) { return Propagation::Stop; }
        if event.keyval().to_lower() == key::f
            && event.state() & gtk::accelerator_get_default_mod_mask() == ModifierType::CONTROL_MASK
        {
            entry.grab_focus();
            entry.select_region(0, -1);
            return Propagation::Stop;
        }
        Propagation::Proceed
    }));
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
        if let Some(navigation) = &self.navigation {
            row.add(navigation.connect(self));
        } else {
            let hints = gtk::Label::new(Some(tr("↑ ↓   Navigate       ↵   Open")));
            hints.style_context().add_class("launch-note");
            row.add(&hints);
        }
        self.status.style_context().add_class("launch-note");
        self.status.set_ellipsize(pango::EllipsizeMode::End);
        self.status
            .set_max_width_chars(if self.navigation.is_some() { 11 } else { 18 });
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

    fn layout(&self) -> Layout {
        match (self.view.get(), self.matches.borrow().first()) {
            (View::Folders(by), Some(Hit::Folder(..))) => Layout::index(by),
            _ => self.app_layout,
        }
    }

    fn key(self: &Rc<Self>, event: &gdk::EventKey) -> Propagation {
        if self.view_key(event) {
            return Propagation::Stop;
        }
        let modifiers =
            event.state() & (gtk::accelerator_get_default_mod_mask() | ModifierType::MOD4_MASK);
        if self.navigation.is_some()
            && ((event.keyval() == key::Menu && modifiers.is_empty())
                || (event.keyval() == key::F10 && modifiers == ModifierType::SHIFT_MASK))
        {
            // Keep the caret in the entry while navigating results, but
            // anchor the keyboard menu at the highlighted app. Preserve
            // GTK's own editing menu if there is no app to act on.
            let (col, row) = self.layout().position(self.cursor.get());
            if let (Some(Hit::App(index)), Some(cell)) =
                (self.selected(), self.grid.child_at(col, row))
            {
                self.context(&cell, index);
                return Propagation::Stop;
            }
        }
        let ctrl = modifiers == ModifierType::CONTROL_MASK;
        let plain = modifiers.is_empty();
        let cols = self.layout().cols as isize;
        // Keep Ctrl+Left/Right for word navigation and Ctrl+Alt+Left/Right
        // for workspace switching. Only the exact advertised chords move
        // the selection or change a pin or favorite.
        let tiles = cols > 1
            && ((plain && self.entry.text().is_empty()) || modifiers == ModifierType::MOD1_MASK);
        match event.keyval() {
            key::Down | key::KP_Down if plain => self.step(cols),
            key::Up | key::KP_Up if plain => self.step(-cols),
            key::Right if tiles => self.step(1),
            key::Left if tiles => self.step(-1),
            key::Page_Down if plain => self.page(true),
            key::Page_Up if plain => self.page(false),
            key::p | key::P if ctrl && self.navigation.is_some() => {
                if let Some(Hit::App(index)) = self.selected() {
                    self.pin(index);
                }
            }
            key::d | key::D if ctrl && self.navigation.is_some() => {
                if let Some(Hit::App(index)) = self.selected() {
                    self.toggle(index);
                }
            }
            _ => return Propagation::Proceed,
        }
        Propagation::Stop
    }

    /// Copy the selection before an action can replace the filtered list.
    fn selected(&self) -> Option<Hit> {
        self.matches.borrow().get(self.cursor.get()).copied()
    }

    /// Arrow navigation keeps the caret in the entry. Publish the current
    /// result to assistive technology as well as moving the visible mark.
    fn describe_selection(&self) {
        let Some(search) = self.entry.accessible() else {
            return;
        };
        let folder_title;
        let title = match self.selected() {
            Some(Hit::Folder(folder, count)) => {
                folder_title = format!("{}, {}", folder.label(), app_count(count));
                &folder_title
            }
            Some(Hit::App(index)) => self.apps[index].name.as_str(),
            Some(Hit::Settings) => tr(SETTINGS),
            Some(Hit::Files) => "Lumen",
            Some(Hit::Guide) => tr("Aster User Guide"),
            Some(Hit::Setup) => tr("Quick Setup"),
            None => {
                search.set_description(self.empty_message());
                return;
            }
        };
        let mut text = format!(
            "{title}, {} {} {}",
            self.cursor.get() + 1,
            tr("of"),
            self.matches.borrow().len(),
        );
        if self.cursor.get() == 0 && self.entry.text().is_empty() {
            text.push_str(". ");
            text.push_str(if matches!(self.selected(), Some(Hit::Folder(..))) {
                tr("Use the arrow keys to select a folder and Enter to open it.")
            } else if self.folder.get().is_some() {
                tr("Enter opens the app. Backspace returns to folders.")
            } else {
                tr("Use the arrow keys to select an app and Enter to open it.")
            });
        }
        search.set_description(&text);
    }

    fn step(self: &Rc<Self>, offset: isize) {
        let next = self.cursor.get().saturating_add_signed(offset);
        let Some(last) = self.matches.borrow().len().checked_sub(1) else {
            return;
        };
        let current = self.cursor.replace(next.min(last));
        if self.layout().page_start(current) != self.layout().page_start(self.cursor.get()) {
            self.render();
        } else {
            self.highlight(current, false);
            self.highlight(self.cursor.get(), true);
            self.describe_selection();
        }
    }

    fn highlight(&self, index: usize, active: bool) {
        let (x, y) = self.layout().position(index);
        if let Some(cell) = self.grid.child_at(x, y) {
            mark(&cell, active);
        }
    }

    fn page(self: &Rc<Self>, forward: bool) {
        let start = self.layout().page_start(self.cursor.get());
        let stride = self.layout().capacity();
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
        let view = self.view.get();
        let folder = self.folder.get();
        let text = self.entry.text();
        let query = text.trim().to_lowercase();
        let mut matches = if let (View::Folders(by), None, true) = (view, folder, query.is_empty())
        {
            by.index(&self.apps)
                .into_iter()
                .map(|(key, count)| Hit::Folder(key, count))
                .collect()
        } else {
            let prefs = self.launcher.prefs.borrow();
            let settings =
                self.navigation.is_none() && self.launcher.open_settings.borrow().is_some();
            catalog::search(&self.apps, &text, settings, |app| {
                (view != View::Favorites || prefs.favorites.contains(&app.id))
                    && folder.is_none_or(|(key, _)| key.contains(app))
            })
        };
        // Root indexes search all apps. A folder and Favorites stay scoped,
        // so a shell action can never replace an app in a filtered group.
        if view != View::Favorites && folder.is_none() && query.len() >= 2 {
            self.add_actions(&mut matches, &query);
        }
        self.cursor.set(cursor.min(matches.len().saturating_sub(1)));
        self.matches.replace(matches);
        if let Some(navigation) = &self.navigation {
            navigation.show(view, folder);
            let scope = if let Some((key, _)) = folder {
                format!("{} {}", tr("Search in"), key.label())
            } else if view == View::Favorites {
                tr("Search favorites").to_string()
            } else if matches!(view, View::Folders(_)) {
                tr("Search all apps").to_string()
            } else {
                tr("Search applications").to_string()
            };
            if self.entry.placeholder_text().as_deref() != Some(&scope) {
                self.entry.set_placeholder_text(Some(&scope));
                crate::ui::accessible_name(&self.entry, &scope);
            }
        }
        self.render();
    }

    fn add_actions(&self, matches: &mut Vec<Hit>, query: &str) {
        if self.launcher.open_files.borrow().is_some()
            && [
                "lumen",
                "aster lumen",
                "files",
                "file browser",
                "file manager",
                &tr("File Browser").to_lowercase(),
                &tr("Files").to_lowercase(),
            ]
            .iter()
            .any(|label| label.starts_with(query))
        {
            // Keep the workspace-aware action when search finds the installed
            // file manager too. Its desktop entry is still available in All
            // apps and Favorites, where the user can pin or unpin it.
            matches.retain(|hit| !matches!(hit, Hit::App(i) if self.apps[*i].is_lumen()));
            matches.insert(0, Hit::Files);
        }
        if self.launcher.open_help.borrow().is_some() {
            for (hit, name, terms) in [
                (
                    Hit::Setup,
                    "Quick Setup",
                    &["setup", "welcome", "first launch", "inicio"][..],
                ),
                (
                    Hit::Guide,
                    "Aster User Guide",
                    &[
                        "guide",
                        "help",
                        "user guide",
                        "manual",
                        "aster guide",
                        "guía",
                        "ayuda",
                    ][..],
                ),
            ] {
                if tr(name).to_lowercase().starts_with(query)
                    || terms.iter().any(|key| key.starts_with(query))
                {
                    matches.insert(0, hit);
                }
            }
        }
    }

    fn empty_message(&self) -> &'static str {
        if !self.entry.text().trim().is_empty() {
            tr("No matching applications")
        } else if self.view.get() == View::Favorites {
            tr("Star an app in All Apps to add it here.")
        } else {
            tr("No applications available")
        }
    }

    fn render(self: &Rc<Self>) {
        for child in self.grid.children() {
            self.grid.remove(&child);
        }
        let layout = self.layout();
        let matches = self.matches.borrow();
        let total = matches.len();
        let start = layout.page_start(self.cursor.get());
        let end = (start + layout.capacity()).min(total);
        self.previous.set_sensitive(start > 0);
        self.next.set_sensitive(end < total);
        self.status.style_context().remove_class("launch-error");
        self.status.set_tooltip_text(None);

        if total == 0 {
            self.status.set_text(&app_count(0));
            let empty = gtk::Label::new(Some(self.empty_message()));
            empty.set_line_wrap(true);
            empty.set_max_width_chars(34);
            empty.set_justify(gtk::Justification::Center);
            empty.style_context().add_class("launch-note");
            empty.set_size_request(-1, layout.viewport_height());
            self.grid.attach(&empty, 0, 0, 1, 1);
        } else {
            let count = match total {
                1 if matches!(
                    matches[0],
                    Hit::Settings | Hit::Files | Hit::Guide | Hit::Setup
                ) =>
                {
                    tr("1 result").to_string()
                }
                n if matches!(
                    matches[0],
                    Hit::Settings | Hit::Files | Hit::Guide | Hit::Setup
                ) && n <= layout.capacity() =>
                {
                    format!("{n} {}", tr("results"))
                }
                n if n <= layout.capacity() && matches!(matches[0], Hit::Folder(..)) => {
                    app_count(self.apps.len())
                }
                n if n <= layout.capacity() => app_count(n),
                _ => format!("{}–{end} {} {total}", start + 1, tr("of")),
            };
            self.status.set_text(&count);
            self.status.set_tooltip_text(Some(&count));
            for index in start..end {
                let item = self.item(matches[index], layout);
                let (x, y) = layout.position(index);
                self.grid.attach(&item, x, y, 1, 1);
                mark(&item, index == self.cursor.get());
            }
            // GTK Grid collapses absent columns. Retain tile width even if
            // only one app matches by explicitly allocating the empty cells.
            for x in end - start..layout.cols {
                self.grid
                    .attach(&gtk::Box::new(Horizontal, 0), x as i32, 0, 1, 1);
            }
        }
        self.grid.show_all();
        self.describe_selection();
    }

    fn item(self: &Rc<Self>, hit: Hit, layout: Layout) -> gtk::Overlay {
        let app = match hit {
            Hit::App(index) => Some((index, &self.apps[index])),
            Hit::Folder(folder, count) => return self.folder_item(folder, count),
            Hit::Settings | Hit::Files | Hit::Guide | Hit::Setup => None,
        };
        let builtin = if hit == Hit::Guide {
            (tr("Aster User Guide"), "F1")
        } else if hit == Hit::Setup {
            (tr("Quick Setup"), tr("Desktop"))
        } else if hit == Hit::Files {
            ("Lumen", tr("File Browser"))
        } else {
            (tr(SETTINGS), tr("Desktop"))
        };
        let (title, subtitle) =
            app.map_or(builtin, |(_, app)| (app.name.as_str(), app.detail.as_str()));
        let tile = layout.cols > 1;
        let cell = gtk::Overlay::new();
        cell.set_size_request(-1, layout.height);
        let open = gtk::Button::new();
        open.style_context().add_class("launch-app");
        open.set_focus_on_click(false);
        open.set_tooltip_text(Some(title));
        if let Some(accessible) = open.accessible() {
            accessible.set_name(title);
        }
        // GTK may finish a delayed keyboard activation after the search
        // replaced these rows. The entry can still be mapped in that case.
        open.connect_clicked(clone!(@weak self as ui => move |button| {
            if button.is_mapped() && button.is_sensitive() { ui.open(hit); }
        }));
        let content = gtk::Box::new(
            if tile { Vertical } else { Horizontal },
            if tile { 6 } else { 12 },
        );
        content.set_valign(gtk::Align::Center);
        let image = if hit == Hit::Guide {
            icon("aster-user-guide", layout.icon)
        } else if hit == Hit::Files {
            icon("folder-open-symbolic", layout.icon)
        } else if matches!(hit, Hit::Settings | Hit::Setup) {
            icon("preferences-system-symbolic", layout.icon)
        } else if let Some(gicon) = app.and_then(|(_, app)| app.info.icon()) {
            let image = gtk::Image::from_gicon(&gicon, gtk::IconSize::Dialog);
            image.set_pixel_size(layout.icon);
            image
        } else {
            icon("application-x-executable-symbolic", layout.icon)
        };
        content.add(&image);
        let name = gtk::Label::new(Some(title));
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
            if !subtitle.is_empty() && subtitle != title {
                let detail = gtk::Label::new(Some(subtitle));
                detail.set_ellipsize(pango::EllipsizeMode::End);
                detail.set_max_width_chars(16);
                detail.set_single_line_mode(true);
                detail.style_context().add_class("launch-note");
                content.pack_end(&detail, false, false, 0);
            }
        }
        open.add(&content);
        cell.add(&open);
        if let Some((index, app)) = app.filter(|_| self.navigation.is_some()) {
            let favorite = self.launcher.prefs.borrow().favorites.contains(&app.id);
            let tip = if favorite {
                tr("Remove from Favorites")
            } else {
                tr("Add to Favorites")
            };
            let star = gtk::Button::new();
            star.style_context().add_class("icon-button");
            star.set_tooltip_text(Some(tip));
            star.add(&favorite_icon(favorite));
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
            star.connect_clicked(clone!(@weak self as ui => move |button| {
                if button.is_mapped() && button.is_sensitive() { ui.toggle(index); }
            }));
            cell.add_overlay(&star);

            let pinned = self.launcher.pinned(&app.id);
            let title = if pinned {
                tr("Unpin from Taskbar")
            } else {
                tr("Pin to Taskbar")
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
            pin.connect_clicked(clone!(@weak self as ui => move |button| {
                if button.is_mapped() && button.is_sensitive() { ui.pin(index); }
            }));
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

    fn context(self: &Rc<Self>, button: &impl IsA<gtk::Widget>, index: usize) {
        if !button.is_mapped() || !button.is_sensitive() || !self.current() {
            return;
        }
        let app = &self.apps[index];
        let menu = actions::popup(&self.grid, button);
        let body = crate::ui::vbox(2);
        let pin = if self.launcher.pinned(&app.id) {
            tr("Unpin from Taskbar")
        } else {
            tr("Pin to Taskbar")
        };
        let star = if self.launcher.prefs.borrow().favorites.contains(&app.id) {
            tr("Remove from Favorites")
        } else {
            tr("Add to Favorites")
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

    fn current(&self) -> bool {
        self.workspace.upgrade().is_some() && self.entry.is_mapped() && self.entry.is_sensitive()
    }

    fn pin(&self, index: usize) {
        if !self.current() {
            return;
        }
        let id = &self.apps[index].id;
        if !self.launcher.set_pin(id, !self.launcher.pinned(id)) {
            self.error(tr("Couldn’t save pin"));
        }
        self.entry.grab_focus();
    }

    fn toggle(self: &Rc<Self>, index: usize) {
        if !self.current() {
            return;
        }
        self.launcher.edit(|p| p.toggle(&self.apps[index].id));
        self.filter(self.cursor.get());
        self.entry.grab_focus();
        if self.launcher.prefs.borrow().unsaved {
            self.error(tr("Couldn’t save favorites"));
        }
    }

    fn open(self: &Rc<Self>, hit: Hit) {
        if !self.current() {
            return;
        }
        if let Hit::Folder(folder, _) = hit {
            self.enter(hit, folder);
            return;
        }
        let Hit::App(index) = hit else {
            if matches!(hit, Hit::Guide | Hit::Setup) {
                if let Some(open) = self.launcher.open_help.borrow().clone() {
                    open(hit == Hit::Setup);
                }
                return;
            }
            let action = if hit == Hit::Files {
                self.launcher.open_files.borrow().clone()
            } else {
                self.launcher.open_settings.borrow().clone()
            };
            if let Some(open) = action {
                open();
            }
            return;
        };
        if let Err(error) = self
            .launcher
            .launch_id(&self.apps[index].id, &self.entry.display())
        {
            self.error(&format!("{} · {error}", tr("Couldn’t launch")));
            return;
        }
        if self.navigation.is_none() || !self.launcher.prefs.borrow().keep_open {
            (self.close)();
        }
    }

    fn error(&self, message: &str) {
        self.status.style_context().add_class("launch-error");
        self.status.set_text(message);
        self.status.set_tooltip_text(Some(message));
    }
}

/// Some themes bake low opacity into non-starred-symbolic. Use one outline
/// at full contrast and fill it when starred, independent of the accent.
fn favorite_icon(starred: bool) -> gtk::Image {
    let image = gtk::Image::new();
    image.set_size_request(16, 16);
    image.set_halign(gtk::Align::Center);
    image.set_valign(gtk::Align::Center);
    image.connect_draw(move |image, cr| {
        let color = image.style_context().color(image.state_flags());
        cr.set_source_rgba(color.red(), color.green(), color.blue(), color.alpha());
        cr.move_to(8., 1.);
        for (x, y) in [
            (10.2, 5.5),
            (15., 6.1),
            (11.5, 9.6),
            (12.3, 14.5),
            (8., 12.1),
            (3.7, 14.5),
            (4.5, 9.6),
            (1., 6.1),
            (5.8, 5.5),
        ] {
            cr.line_to(x, y);
        }
        cr.close_path();
        cr.set_line_join(cairo::LineJoin::Round);
        cr.set_line_width(1.5);
        if starred {
            let _ = cr.fill_preserve();
        }
        let _ = cr.stroke();
        Propagation::Stop
    });
    image
}

fn app_count(count: usize) -> String {
    format!(
        "{count} {}",
        if count == 1 { tr("app") } else { tr("apps") }
    )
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
    fn folder_indexes_fit_the_app_viewport_without_moving_search() {
        for by in [GroupBy::Category, GroupBy::Initial] {
            let index = Layout::index(by);
            assert!(index.height >= 44);
            for grid in [true, false] {
                for compact in [true, false] {
                    let prefs = Preferences {
                        grid,
                        compact,
                        group_by: Some(by),
                        ..Preferences::default()
                    };
                    assert_eq!(menu_shape(&prefs), (index.cols, index.rows));
                    assert!(
                        index.viewport_height() <= Layout::new(false, &prefs).viewport_height()
                    );
                    assert_eq!(Layout::new(true, &prefs).capacity(), 5);
                }
            }
            for i in 0..100 {
                let (col, row) = index.position(i);
                assert_eq!(
                    index.page_start(i) + row as usize * index.cols + col as usize,
                    i
                );
            }
        }
    }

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
