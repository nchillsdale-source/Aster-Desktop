//! Navigation is a shallow index or a page with its related controls.
//! History stores only static catalog entries, never a live hardware page.
use super::*;
use catalog::{Group, GROUPS};

// Keep the group title and its three links within a comfortable reading
// distance on ultrawide monitors. The sidebar and search results use this
// same column. Only the natural width changes, so restoring a small window
// from maximized never inherits a minimum width from the previous layout.
mod column {
    use gtk::subclass::prelude::*;

    #[derive(Default)]
    pub struct Layout;

    #[glib::object_subclass]
    impl ObjectSubclass for Layout {
        const NAME: &'static str = "AsterSettingsBody";
        type Type = super::Body;
        type ParentType = gtk::Box;
    }
    impl ObjectImpl for Layout {}
    impl ContainerImpl for Layout {}
    impl BoxImpl for Layout {}
    impl WidgetImpl for Layout {
        fn preferred_width(&self) -> (i32, i32) {
            let (min, _) = self.parent_preferred_width();
            (min, min.max(crate::accessibility::font_pixels(1560)))
        }
    }
}

glib::wrapper! {
    pub struct Body(ObjectSubclass<column::Layout>)
        @extends gtk::Box, gtk::Container, gtk::Widget,
        @implements gtk::Buildable, gtk::Orientable;
}

pub(super) fn body() -> gtk::Box {
    let body = glib::Object::new::<Body>();
    body.set_orientation(gtk::Orientation::Vertical);
    body.set_halign(gtk::Align::Center);
    body.upcast()
}

pub(super) struct SavedInput {
    entry: glib::WeakRef<gtk::Entry>,
    anchor: i32,
    cursor: i32,
}

/// A category keeps one position in the list at every window size.
/// Reflow its existing links in reading order without replacing focused
/// buttons or rebuilding Settings while the user drags a window edge.
pub(super) struct Index {
    body: gtk::Box,
    cards: Vec<Card>,
    compact: std::cell::Cell<bool>,
}

struct Card {
    root: gtk::Box,
    grid: gtk::Grid,
    links: Vec<gtk::Button>,
}

impl Index {
    fn compact(&self, compact: bool) {
        self.compact.set(compact);
        self.body.set_spacing(if compact { 5 } else { 9 });
        for card in &self.cards {
            card.grid.set_row_spacing(if compact { 0 } else { 1 });
        }
    }

    fn arrange(&self, columns: i32) {
        let columns = columns.clamp(1, 3);
        // Once groups stack vertically the index always scrolls. Restore
        // full-height controls instead of compressing the rows further.
        if columns < 3 {
            self.body.style_context().add_class("stacked-index");
        } else {
            self.body.style_context().remove_class("stacked-index");
        }
        for card in &self.cards {
            card.root.set_orientation(if columns == 3 {
                gtk::Orientation::Horizontal
            } else {
                gtk::Orientation::Vertical
            });
            // In the three-column laptop layout a fourth compact device
            // link fits next to its peers. This avoids a single orphan row
            // while preserving the full target size on the Settings index.
            let columns = if columns == 3 && card.links.len() == 4 && self.compact.get() {
                4
            } else {
                columns
            };
            for (i, link) in card.links.iter().enumerate() {
                let i = i as i32;
                card.grid
                    .child_set_property(link, "left-attach", &(i % columns));
                card.grid
                    .child_set_property(link, "top-attach", &(i / columns));
            }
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
        self.bind_results();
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
        // Do this after the normal focus transfer from the result. The
        // page may keep an unsaved draft, so reveal controls in place.
        if let Some(content) = self.content.upgrade() {
            if let (Some(group), Some(search)) = (
                content.action_group("settings-search"),
                self.search.upgrade(),
            ) {
                let query = search.text();
                if !query.trim().is_empty() {
                    glib::idle_add_local_once(
                        glib::clone!(@weak content, @weak search => move || {
                            if content.is_mapped() && search.text().is_empty() {
                                group.activate_action("reveal", Some(&query.as_str().to_variant()));
                            }
                        }),
                    );
                }
            }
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
            if let Some(info) = self.title.accessible() {
                info.set_description(&description);
            }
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
        let visible = mode.caption(item);
        let caption = if matches!(mode, Link::Result) {
            ui::paragraph(visible, "settings-caption")
        } else {
            let label = ui::label(visible, "settings-caption");
            label.set_ellipsize(pango::EllipsizeMode::End);
            label
        };
        text.add(&caption);
        let selected = self.selected.get().is_some_and(|p| p.id == item.id);
        if let Some(info) = row.accessible() {
            // Keep the spoken command identical to the label on screen.
            // A short sidebar name still describes its full destination.
            info.set_name(visible);
            let detail = if selected {
                tr("Current Settings Page")
            } else {
                tr(item.summary)
            };
            let title = tr(item.label);
            if visible == title {
                info.set_description(detail);
            } else {
                info.set_description(&format!("{title} · {detail}"));
            }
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
                // Retain complete descriptions in search, tooltips and AT-SPI.
                let description = if matches!(mode, Link::Index) {
                    item.index_summary()
                } else {
                    item.summary
                };
                let summary = ui::paragraph(tr(description), "pref-help");
                // Keep both lines and the 33 px compact target. Noto Sans
                // includes generous leading above and below each single-line
                // label. Trim only that leading, preserving the user's font
                // size and allowing all links to grow at larger text sizes.
                if matches!(mode, Link::Index) {
                    summary.set_line_wrap(false);
                    summary.set_ellipsize(pango::EllipsizeMode::End);
                    let metrics = pango::AttrList::new();
                    metrics.insert(pango::AttrFloat::new_line_height(0.88));
                    caption.set_attributes(Some(&metrics));
                    summary.set_attributes(Some(&metrics));
                }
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
        let body = ui::vbox(9);
        body.set_margin_end(10);
        body.set_valign(gtk::Align::Start);
        let headings = gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal);
        let mut cards = Vec::with_capacity(GROUPS.len());
        for (i, group) in catalog::groups() {
            let root = ui::vbox(1);
            root.set_widget_name(&format!("settings-card-{}", group.id));
            root.style_context().add_class("settings-card");
            let title = ui::hbox(10);
            title.set_valign(gtk::Align::Start);
            title.style_context().add_class("index-title");
            title.add(&ui::icon(group.icon, 20));
            title.add(&ui::label(tr(group.label), "index-group"));
            headings.add_widget(&title);
            root.add(&title);
            let grid = gtk::Grid::new();
            grid.set_column_homogeneous(true);
            grid.set_column_spacing(7);
            grid.set_row_spacing(1);
            let links = Link::Index
                .pages(i)
                .into_iter()
                .enumerate()
                .map(|(row, item)| {
                    let button = self.link(item, Link::Index);
                    grid.attach(&button, 0, row as i32, 1, 1);
                    button
                })
                .collect();
            root.pack_start(&grid, true, true, 0);
            body.add(&root);
            cards.push(Card { root, grid, links });
        }
        let view = ui::scroll(&body);
        let index = Index {
            body,
            cards,
            compact: std::cell::Cell::new(false),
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
                        index.arrange(browser.columns.get() as i32);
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
        for (i, group) in catalog::groups() {
            let expanded = self.expanded.get() == i;
            let row = Self::group_button(group, expanded);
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
                for item in Link::Side.pages(i) {
                    self.navigation.add(&self.link(item, Link::Side));
                }
            }
        }
        if let Some(viewport) = self.sidebar.child() {
            viewport.show_all();
        }
    }

    fn group_button(group: &Group, expanded: bool) -> gtk::Button {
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

    /// Keep the status object and Clear button stable while typing. Only
    /// matching links are replaced, without moving focus out of search.
    fn bind_results(self: &Rc<Self>) {
        let head = ui::hbox(8);
        let labels = ui::vbox(2);
        self.result_count.set_widget_name("settings-result-count");
        if let Some(info) = self.result_count.accessible() {
            info.set_role(gtk::atk::Role::Statusbar);
        }
        labels.add(&self.result_count);
        labels.add(&self.result_hint);
        head.pack_start(&labels, true, true, 0);
        let reset = ui::preferences::form::action("settings-clear", "Clear Search", false);
        reset.set_valign(gtk::Align::Center);
        reset.connect_clicked(glib::clone!(@weak self as browser => move |_| {
            browser.clear_query();
            if let Some(search) = browser.search.upgrade() {search.grab_focus();}
        }));
        head.add(&reset);
        head.set_margin_end(10);
        self.results.add(&head);
        self.results.pack_start(&self.result_list, true, true, 0);
    }

    pub(super) fn filter(self: &Rc<Self>, text: &str) {
        self.first_result.set(None);
        clear(&self.result_list);
        if text.trim().is_empty() {
            self.stack.set_visible_child_name("page");
            return;
        }
        // A cached editor must not remap an abandoned picker on Back.
        if let Some(picker) = ui::picker::actions(&self.detail) {
            picker.activate_action("cancel", None);
        }
        let entries = catalog::results(text);
        let count = match entries.len() {
            0 => tr("No matching settings").to_string(),
            1 => tr("1 matching setting").to_string(),
            n => format!("{n} {}", tr("matching settings")),
        };
        self.result_count.set_text(&count);
        ui::accessible_name(&self.result_count, &count);
        if entries.is_empty() {
            self.result_hint.set_widget_name("settings-empty");
            self.result_hint.set_text(tr(
                "Try a shorter phrase, such as “volume”, “font” or “Wi-Fi”.",
            ));
        } else {
            self.result_hint.set_widget_name("settings-result-keys");
            self.result_hint.set_text(tr(SEARCH_KEYS));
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
            self.result_list
                .pack_start(&ui::scroll(&list), true, true, 0);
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

impl Link {
    /// Sort by exactly the name shown. For example, the sidebar shortens
    /// App Compatibility to Compatibility. IDs and full names stay intact
    /// for links, screen readers, search and navigation history.
    fn caption(&self, item: &Entry) -> &'static str {
        tr(if matches!(self, Self::Side) {
            item.sidebar_label()
        } else {
            item.label
        })
    }

    fn pages(&self, group: usize) -> Vec<&'static Entry> {
        let mut pages: Vec<_> = ENTRIES.iter().filter(|e| e.group == group).collect();
        pages.sort_by_cached_key(|item| catalog::alphabetic_key(self.caption(item)));
        pages
    }
}
