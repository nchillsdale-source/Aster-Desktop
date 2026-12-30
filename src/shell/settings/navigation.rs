//! Navigation is a shallow index or a page with its related controls.
//! History stores only static catalog entries, never a live hardware page.
use super::*;
use catalog::{Group, GROUPS};

pub(super) struct SavedInput {
    entry: glib::WeakRef<gtk::Entry>,
    anchor: i32,
    cursor: i32,
}

/// Reflow the seven existing cards in place. Rebuilding every link on
/// every breakpoint discarded the current tab stop and scroll position.
pub(super) struct Index {
    grid: gtk::Grid,
    left: gtk::Box,
    cards: Vec<(gtk::Box, gtk::Box)>,
}

impl Index {
    fn compact(&self, compact: bool) {
        // Keep both text lines and the full target on short screens.
        let gap = if compact { 5 } else { 9 };
        self.grid.set_row_spacing(gap);
        self.left.set_spacing(gap as i32);
        for (_, links) in self.cards.iter().take(self.cards.len() - 1) {
            links.set_spacing(if compact { 0 } else { 1 });
        }
    }

    fn arrange(&self, columns: i32) {
        // The left column's most useful split is 9 + 3 links. The other
        // columns break at 4 + 6 and 5 + 5. One vertical box keeps GTK
        // from expanding all three columns to the longest group.
        let wide = columns == 3;
        let focused = self
            .grid
            .toplevel()
            .and_then(|w| w.downcast::<gtk::Window>().ok())
            .and_then(|window| window.focused_widget())
            .filter(|w| w.is_ancestor(&self.grid));
        if wide && self.left.parent().is_none() {
            self.grid.attach(&self.left, 0, 0, 1, 2);
            self.left.show();
        }
        for (i, (card, links)) in self.cards.iter().enumerate() {
            if matches!(GROUPS[i].id, "desktop" | "connections") {
                if wide {
                    if card.parent().is_none_or(|p| p != self.left) {
                        if card.parent().is_some() {
                            self.grid.remove(card);
                        }
                        self.left.pack_start(card, true, true, 0);
                    }
                    continue;
                }
                if card.parent().is_some_and(|p| p == self.left) {
                    self.left.remove(card);
                }
            }
            let (col, row) = match (wide, GROUPS[i].id) {
                (true, "input") => (2, 0),
                _ => (i as i32 % columns, i as i32 / columns),
            };
            let last = i == self.cards.len() - 1;
            let span = if last && col == 0 { columns } else { 1 };
            if last {
                // Only the common system row runs horizontally on wide screens.
                let across = columns == 3;
                card.set_orientation(if across {
                    gtk::Orientation::Horizontal
                } else {
                    gtk::Orientation::Vertical
                });
                links.set_hexpand(across);
                links.set_orientation(if across {
                    gtk::Orientation::Horizontal
                } else {
                    gtk::Orientation::Vertical
                });
                links.set_spacing(if across { 7 } else { 1 });
                links.set_homogeneous(across);
            }
            if card.parent().is_none() {
                self.grid.attach(card, col, row, span, 1);
            } else {
                self.grid.child_set_property(card, "left-attach", &col);
                self.grid.child_set_property(card, "top-attach", &row);
                self.grid.child_set_property(card, "width", &span);
            }
        }
        if !wide && self.left.parent().is_some() {
            self.grid.remove(&self.left);
        }
        if let Some(target) = focused.filter(|w| w.is_mapped() && !w.is_focus()) {
            target.grab_focus();
        }
    }
}

#[derive(Default)]
pub(super) struct History {
    back: Vec<Destination>,
    forward: Vec<Destination>,
}

impl History {
    fn visit(&mut self, previous: Destination) {
        self.forward.clear();
        if self.back.len() >= 48 {
            self.back.remove(0);
        }
        self.back.push(previous);
    }

    fn step(&mut self, current: Destination, forward: bool) -> Option<Destination> {
        let (from, to) = if forward {
            (&mut self.forward, &mut self.back)
        } else {
            (&mut self.back, &mut self.forward)
        };
        let target = from.pop()?;
        to.push(current);
        Some(target)
    }
}

impl Browser {
    /// Save only an editable focus target, never an approval or destructive
    /// action. A weak reference lets a page replace any obsolete fields.
    pub(in crate::shell) fn remember_input(&self, controls: &gtk::Window, surface: &gtk::Box) {
        let input = controls
            .focused_widget()
            .and_then(|widget| widget.downcast::<gtk::Entry>().ok())
            .filter(|entry| entry.is_ancestor(surface))
            .map(|entry| SavedInput {
                entry: entry.downgrade(),
                anchor: entry.selection_bound(),
                cursor: entry.position(),
            });
        self.saved_input.replace(input);
    }

    pub(in crate::shell) fn restore_input(&self, controls: &gtk::Window) {
        let input = self.saved_input.take();
        // Respect a file chooser or review that took focus while remapping.
        if controls
            .focused_widget()
            .is_some_and(|w| w.is_mapped() && w.is_ancestor(&self.stack))
        {
            return;
        }
        if let Some(saved) = input {
            if let Some(entry) = saved
                .entry
                .upgrade()
                .filter(|e| e.is_mapped() && e.is_sensitive())
            {
                entry.grab_focus_without_selecting();
                entry.select_region(saved.anchor, saved.cursor);
                return;
            }
        }
        if let Some(search) = self.search.upgrade().filter(|s| s.is_mapped()) {
            search.grab_focus_without_selecting();
        }
    }

    pub(super) fn bind(
        self: &Rc<Self>,
        home: &gtk::Button,
        window: &gtk::Box,
        search: &gtk::SearchEntry,
    ) {
        home.connect_clicked(glib::clone!(@weak self as browser => move |_| browser.go(None)));
        for (button, forward) in [(&self.back, false), (&self.forward, true)] {
            button.connect_clicked(
                glib::clone!(@weak self as browser => move |_| browser.step(forward)),
            );
        }
        search.connect_activate(glib::clone!(@weak self as browser => move |entry| {
            if let Some(item) = catalog::results(&entry.text()).first() {
                browser.go(Some(item));
                browser.detail.child_focus(gtk::DirectionType::TabForward);
            }
        }));
        search.connect_key_press_event(glib::clone!(@weak self as browser => @default-return glib::Propagation::Proceed, move |entry, event| {
            if event.keyval() == key::Down && !entry.text().is_empty() {
                if let Some(first) = browser.first_result.upgrade().filter(|b| b.is_mapped()) {
                    first.grab_focus();
                    return glib::Propagation::Stop;
                }
            }
            glib::Propagation::Proceed
        }));
        // Resize only at breakpoints. The detail view is never recreated
        // during a drag and stays wide enough for meaningful labels.
        window.connect_size_allocate(glib::clone!(@weak self as browser => move |_, rect| {
            let width = crate::accessibility::reading_width(rect.width());
            let rail_width = crate::accessibility::sidebar_width();
            if browser.sidebar.max_content_width() != rail_width {
                glib::idle_add_local_once(glib::clone!(@weak browser=>move || {
                    browser.sidebar.set_max_content_width(crate::accessibility::sidebar_width());
                }));
            }
            let compact = width < 820;
            let columns = if width >= 955 { 3 } else if width >= 585 { 2 } else { 1 };
            let rail_changed = browser.compact.replace(compact) != compact;
            let columns_changed = browser.columns.replace(columns) != columns;
            if rail_changed || columns_changed {
                glib::idle_add_local_once(glib::clone!(@weak browser => move || {
                    if rail_changed && browser.selected.get().is_some() {
                        let losing_focus = browser.compact.get() && browser.sidebar.focus_child().is_some();
                        browser.sidebar.set_visible(!browser.compact.get());
                        if losing_focus {
                            if let Some(search) = browser.search.upgrade().filter(|s| s.is_mapped()) {
                                search.grab_focus_without_selecting();
                            }
                        }
                    } else if columns_changed {
                        if let Some(index) = browser.home.borrow().as_ref() {
                            index.arrange(browser.columns.get() as i32);
                        }
                    }
                }));
            }
        }));
    }

    pub(in crate::shell) fn key(self: &Rc<Self>, k: gdk::keys::Key) -> bool {
        let previous = self.selected.get().map(|p| p.section);
        let leaving_results = self.results.focus_child().is_some();
        match k {
            key::Left => self.step(false),
            key::Right => self.step(true),
            key::Home => self.go(None),
            _ => return false,
        }
        // Navigation replaces the entire detail and sidebar. The search
        // entry survives both and is safe to activate on every page. Keep
        // the current field when there was no history to traverse.
        if leaving_results || previous != self.selected.get().map(|p| p.section) {
            if let Some(search) = self.search.upgrade().filter(|s| s.is_mapped()) {
                search.grab_focus_without_selecting();
            }
        }
        true
    }

    fn clear_query(&self) {
        if let Some(search) = self.search.upgrade() {
            if !search.text().is_empty() {
                search.set_text("");
            }
        }
    }

    pub(in crate::shell) fn go(self: &Rc<Self>, target: Destination) {
        let previous = self.selected.get();
        if previous.map(|p| p.section) != target.map(|p| p.section) {
            self.history.borrow_mut().visit(previous);
            self.display(target);
        }
        // Replacing the hidden page first avoids restarting its observers
        // for a single map/unmap cycle when opening a search result.
        self.clear_query();
    }

    fn step(self: &Rc<Self>, forward: bool) {
        let target = self.history.borrow_mut().step(self.selected.get(), forward);
        if let Some(target) = target {
            self.display(target);
        }
        self.clear_query();
    }

    pub(super) fn navigation_state(&self) {
        let history = self.history.borrow();
        self.back.set_sensitive(!history.back.is_empty());
        self.forward.set_sensitive(!history.forward.is_empty());
        if let Some(page) = self.selected.get() {
            let description = if page.effect.is_empty() {
                tr(page.scope).to_string()
            } else {
                format!("{}  ·  {}", tr(page.scope), tr(page.effect))
            };
            self.scope.set_text(&description);
            self.header.children().iter().for_each(|child| child.show());
        }
    }

    fn link(self: &Rc<Self>, item: &'static Entry, mode: Link) -> gtk::Button {
        let row = gtk::Button::new();
        row.set_widget_name(&format!("settings-nav-{}", item.id));
        row.style_context().add_class("settings-link");
        let line = ui::hbox(10);
        line.add(&ui::icon(
            item.icon,
            if matches!(mode, Link::Side) { 16 } else { 19 },
        ));
        // On Home, pair the caption and its summary using the fonts' own
        // line spacing. Keep the extra space between separate hit targets.
        let text = ui::vbox(if matches!(mode, Link::Index) { 0 } else { 3 });
        // Compact sidebar aliases keep long page names legible. Search,
        // headings and accessible names retain the complete destination.
        let title = match (&mode, item.section) {
            (Link::Side, Windows) => "Windows",
            (Link::Side, Effects) => "Effects",
            (Link::Side, Compatibility) => "Compatibility",
            (Link::Side, Updates) => "Updates",
            _ => item.label,
        };
        let caption = ui::label(tr(title), "settings-caption");
        caption.set_ellipsize(pango::EllipsizeMode::End);
        text.add(&caption);
        let selected = self.selected.get().is_some_and(|p| p.id == item.id);
        if let Some(info) = row.accessible() {
            info.set_name(tr(item.label));
            info.set_description(if selected {
                tr("Current Settings Page")
            } else {
                tr(item.summary)
            });
        }
        match mode {
            Link::Side => {
                row.style_context().add_class("settings-subpage");
                row.set_tooltip_text(Some(tr(item.summary)));
                if selected {
                    row.style_context().add_class("current");
                }
            }
            Link::Index | Link::Result => {
                row.set_tooltip_text(Some(tr(item.summary)));
                // The System group shares one row on wide screens. Keep
                // complete descriptions in search, tooltips and AT-SPI.
                let caption = match (&mode, item.section) {
                    (Link::Index, Help) => "Guide and setup",
                    (Link::Index, System) => "Tasks and graphs",
                    (Link::Index, Updates) => "RPM and Safe Mode",
                    _ => item.summary,
                };
                let summary = ui::label(tr(caption), "pref-help");
                summary.set_ellipsize(pango::EllipsizeMode::End);
                text.add(&summary);
            }
        }
        line.pack_start(&text, true, true, 0);
        if matches!(mode, Link::Result) {
            line.add(&ui::label(tr(GROUPS[item.group].label), "settings-scope"));
            line.add(&ui::icon("go-next-symbolic", 15));
        }
        row.add(&line);
        row.connect_clicked(glib::clone!(@weak self as browser => move |button| {
            if button.is_mapped() {
                browser.go(Some(item));
                browser.focus_current();
            }
        }));
        row
    }

    fn focus_current(&self) {
        // The clicked row belonged to the old index. Move keyboard focus to
        // its replacement so Tab / Shift+Tab now traverse the new context.
        let Some(current) = self.selected.get() else {
            return;
        };
        if self.sidebar.is_mapped() {
            let id = format!("settings-nav-{}", current.id);
            if let Some(child) = self
                .navigation
                .children()
                .into_iter()
                .find(|w| w.widget_name() == id)
            {
                child.grab_focus();
            }
        } else {
            self.detail.child_focus(gtk::DirectionType::TabForward);
        }
    }

    /// All destinations are one click away at Home and have no observers.
    pub(super) fn index(self: &Rc<Self>) {
        self.detail.set_widget_name("settings-page-home");
        let grid = gtk::Grid::new();
        let mut cards = Vec::with_capacity(GROUPS.len());
        grid.set_column_homogeneous(true);
        grid.set_column_spacing(14);
        grid.set_row_spacing(9);
        grid.set_margin_end(10);
        grid.set_valign(gtk::Align::Start);
        for (i, group) in GROUPS.iter().enumerate() {
            let card = ui::vbox(1);
            card.style_context().add_class("settings-card");
            let title = ui::hbox(10);
            title.style_context().add_class("index-title");
            title.add(&ui::icon(group.icon, 20));
            title.add(&ui::label(tr(group.label), "index-group"));
            card.add(&title);
            let list = ui::vbox(1);
            let mut entries = ENTRIES.iter().filter(|e| e.group == i);
            if group.id == "system" {
                // Pairs stay vertical on small screens. Across the bottom
                // they make three readable columns instead of six clipped
                // labels, preserving keyboard order and accessible text.
                while let Some(first) = entries.next() {
                    let pair = ui::vbox(0);
                    pair.add(&self.link(first, Link::Index));
                    if let Some(second) = entries.next() {
                        pair.add(&self.link(second, Link::Index));
                    }
                    list.add(&pair);
                }
            } else {
                for item in entries {
                    list.add(&self.link(item, Link::Index));
                }
            }
            card.add(&list);
            cards.push((card, list));
        }
        let view = ui::scroll(&grid);
        let index = Index {
            grid,
            left: ui::vbox(9),
            cards,
        };
        index.arrange(self.columns.get() as i32);
        self.home.replace(Some(index));
        view.set_widget_name("settings-index");
        // On laptop-size screens the title of the last group used to be
        // visible while every System link was below the fold. Reclaim
        // vertical space using a compact pair of text lines. Accessibility
        // scaling still applies, and longer pages can scroll.
        // The viewport's height is independent of the scrollable grid.
        view.connect_size_allocate(glib::clone!(@weak self as browser => move |view, rect| {
            let style = view.style_context();
            for (class, height) in [("short-index", 735), ("compact-index", 640)] {
                let needed = rect.height() < height;
                if needed == style.has_class(class) {
                    continue;
                }
                if class == "compact-index" {
                    if let Some(index) = browser.home.borrow().as_ref() {
                        index.compact(needed);
                    }
                }
                if needed {
                    style.add_class(class);
                } else {
                    style.remove_class(class);
                }
            }
        }));
        self.detail.pack_start(&view, true, true, 0);
        self.detail.show_all();
    }

    /// Expanding another category only reveals the links. This way a
    /// keyboard user can browse every group without probing any hardware.
    pub(super) fn sections(self: &Rc<Self>) {
        clear(&self.navigation);
        for (i, group) in GROUPS.iter().enumerate() {
            let expanded = self.expanded.get() == i;
            let row = self.group_button(group, expanded);
            if self.selected.get().is_some_and(|item| item.group == i) {
                row.style_context().add_class("selected-group");
            }
            row.connect_clicked(glib::clone!(@weak self as browser => move |b| {
                if !b.is_mapped() { return; }
                let expanded = browser.expanded.get();
                browser.expanded.set(if expanded == i {usize::MAX} else {i});
                browser.sections();
                if let Some(target) = browser.navigation.children().into_iter().find(|child| child.widget_name() == b.widget_name()) {
                    target.grab_focus();
                }
            }));
            self.navigation.add(&row);
            if expanded {
                for item in ENTRIES.iter().filter(|e| e.group == i) {
                    self.navigation.add(&self.link(item, Link::Side));
                }
            }
        }
        if let Some(viewport) = self.sidebar.child() {
            viewport.show_all();
        }
    }

    fn group_button(&self, group: &Group, expanded: bool) -> gtk::Button {
        let row = gtk::Button::new();
        row.set_widget_name(&format!("settings-group-{}", group.id));
        row.style_context().add_class("settings-category");
        if let Some(a) = row.accessible() {
            a.set_name(tr(group.label));
            a.set_description(if expanded {
                tr("Collapse Section")
            } else {
                tr("Expand Section")
            });
        }
        let line = ui::hbox(9);
        line.add(&ui::icon(group.icon, 18));
        line.pack_start(
            &ui::label(tr(group.label), "settings-category-title"),
            true,
            true,
            0,
        );
        line.add(&ui::icon(
            if expanded {
                "go-down-symbolic"
            } else {
                "go-next-symbolic"
            },
            13,
        ));
        row.add(&line);
        row
    }

    pub(super) fn filter(self: &Rc<Self>, text: &str) {
        self.first_result.set(None);
        clear(&self.results);
        if text.trim().is_empty() {
            self.stack.set_visible_child_name("page");
            return;
        }
        let entries = catalog::results(text);
        let count = match entries.len() {
            0 => tr("No matching settings").to_string(),
            1 => tr("1 matching setting").to_string(),
            n => format!("{n} {}", tr("matching settings")),
        };
        let head = ui::hbox(8);
        head.pack_start(&ui::label(&count, "settings-title"), true, true, 0);
        let reset = ui::button(tr("Clear Search"), "secondary");
        reset.set_widget_name("settings-clear");
        reset.connect_clicked(glib::clone!(@weak self as browser => move |_| {
            browser.clear_query();
            if let Some(search) = browser.search.upgrade() {search.grab_focus();}
        }));
        head.add(&reset);
        head.set_margin_end(10);
        self.results.add(&head);
        if entries.is_empty() {
            let empty = ui::paragraph(
                tr("Try a shorter phrase, such as “volume”, “font” or “Wi-Fi”."),
                "pref-help",
            );
            empty.set_widget_name("settings-empty");
            self.results.add(&empty);
        } else {
            let list = ui::vbox(2);
            list.set_margin_end(10);
            list.style_context().add_class("settings-results");
            for (index, item) in entries.into_iter().enumerate() {
                let link = self.link(item, Link::Result);
                if index == 0 {
                    self.first_result.set(Some(&link));
                    link.connect_key_press_event(glib::clone!(@weak self as browser => @default-return glib::Propagation::Proceed, move |_, event| {
                        if event.keyval() == key::Up {
                            if let Some(search) = browser.search.upgrade() {
                                search.grab_focus_without_selecting();
                                return glib::Propagation::Stop;
                            }
                        }
                        glib::Propagation::Proceed
                    }));
                }
                list.add(&link);
            }
            self.results.pack_start(&ui::scroll(&list), true, true, 0);
        }
        self.results.show_all();
        self.stack.set_visible_child_name("results");
    }
}

enum Link {
    Side,
    Index,
    Result,
}
