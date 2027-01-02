//! All tabs share these GTK controls. Only the displayed view is connected
//! to the model, avoiding a second, hidden icon layout on every refresh.
use super::model::{Order, Preferences};
use crate::{locale::tr, ui};
use gtk::prelude::*;

/// The title bar, operation strip and pane divider belong to the window.
/// Only the tabs for the active pane occupy the title bar.
pub(super) struct Frame {
    pub root: gtk::Box,
    pub columns: gtk::Paned,
    pub tabs: gtk::Stack,
    pub more: gtk::Button,
    pub dual: gtk::Button,
    pub tools: gtk::Button,
    pub popup: glib::WeakRef<gtk::Popover>,
    pub active_right: std::cell::Cell<bool>,
    pub divided: std::cell::Cell<bool>,
}

impl Frame {
    pub fn new(window: &gtk::Window, prefs: &Preferences) -> Self {
        window.set_title("Lumen");
        window.connect_delete_event(dismiss_tooltip);
        window.set_icon_name(Some("system-file-manager"));
        let size = if crate::shell::remember_app_windows() {
            (prefs.width, prefs.height)
        } else {
            let defaults = Preferences::default();
            (defaults.width, defaults.height)
        };
        ui::window::native_size(window, size, (530, 380));
        window.style_context().add_class("lumen");
        let header = ui::window::native(window, "Lumen", "folder-open-symbolic", false);
        let tabs = gtk::Stack::new();
        tabs.set_homogeneous(false);
        header.pack_start(&tabs);
        let more = button("menu", "open-menu-symbolic", tr("Lumen Menu · F10"));
        let dual = button(
            "split-view",
            ui::symbolic::SPLIT_VIEW,
            tr("Split View · F3"),
        );
        let tools = button("tools", "aster-tools", tr("File Tools · F8"));
        header.pack_end(&more);
        header.pack_end(&tools);
        header.pack_end(&dual);
        header.show_all();
        let root = ui::vbox(0);
        let columns = gtk::Paned::new(gtk::Orientation::Horizontal);
        columns.set_widget_name("lumen-panes");
        columns.set_wide_handle(true);
        ui::accessible_name(&columns, tr("File pane widths"));
        root.pack_start(&columns, true, true, 0);
        root.show_all();
        window.add(&root);
        Self {
            root,
            columns,
            tabs,
            more,
            dual,
            tools,
            popup: Default::default(),
            active_right: Default::default(),
            divided: Default::default(),
        }
    }
}

pub(super) struct View {
    pub root: gtk::Box,
    pub sidebar: gtk::Box,
    pub places_split: gtk::Paned,
    pub places: gtk::Box,
    pub drive_list: gtk::Box,
    pub tabs: gtk::Box,
    pub bar: gtk::Box,
    pub path: gtk::Stack,
    pub crumbs: gtk::Box,
    pub location: gtk::Entry,
    pub search_row: gtk::Box,
    pub search: gtk::SearchEntry,
    pub below: gtk::CheckButton,
    pub filters: gtk::Button,
    pub split: gtk::Paned,
    pub body: gtk::Stack,
    pub table: gtk::TreeView,
    pub icons: gtk::IconView,
    pub model: gtk::ListStore,
    pub details: gtk::ScrolledWindow,
    pub tiles: gtk::ScrolledWindow,
    pub empty: gtk::Label,
    pub empty_area: gtk::EventBox,
    pub spinner: gtk::Spinner,
    pub notice: gtk::Box,
    pub message: gtk::Label,
    pub status: gtk::Label,
    pub space: gtk::Label,
    pub empty_bin: gtk::Button,
    pub paging: gtk::Box,
    pub range: gtk::Label,
    pub previous: gtk::Button,
    pub next: gtk::Button,
    pub back: gtk::Button,
    pub forward: gtk::Button,
    pub up: gtk::Button,
    pub reload: gtk::Button,
    pub bookmark: gtk::Button,
    pub list: gtk::Button,
    pub grid: gtk::Button,
    pub preview: gtk::Button,
    pub toggle: gtk::Button,
    pub find: gtk::Button,
    pub add: gtk::Button,
    pub more: gtk::Button,
    pub new_tab: gtk::Button,
}

pub(super) fn button(name: &str, icon: &str, hint: &str) -> gtk::Button {
    let button = ui::icon_button(icon, hint);
    button.set_widget_name(&format!("lumen-{name}"));
    button
}

pub(super) fn state(button: &gtk::Button, selected: bool) {
    let style = button.style_context();
    if selected {
        style.add_class("current");
    } else {
        style.remove_class("current");
    }
}

/// Wayland requires child popups to unmap first. On a keyboard close the
/// pointer may still be resting on a file row, leaving GTK's tooltip mapped
/// while GTK hides the top-level. Only dismiss that window's own tooltip.
fn dismiss_tooltip(window: &gtk::Window, _: &gdk::Event) -> glib::Propagation {
    for widget in gtk::Window::list_toplevels() {
        if let Some(popup) = widget.downcast_ref::<gtk::Window>() {
            if popup.is_mapped()
                && popup.type_hint() == gdk::WindowTypeHint::Tooltip
                && popup.transient_for().as_ref() == Some(window)
            {
                popup.hide();
            }
        }
    }
    glib::Propagation::Proceed
}

/// GTK must know the owner before choosing an output and allocating the
/// title bar. Keep mode and lifetime identical for prompts, the app chooser
/// and the larger preview. A transient never outlives its browser window.
pub(super) fn modal(
    window: &gtk::Window,
    parent: &gtk::Window,
    title: &str,
    icon: &str,
    size: (i32, i32),
) {
    window.set_title(title);
    window.set_transient_for(Some(parent));
    window.set_destroy_with_parent(true);
    window.set_modal(true);
    window.style_context().add_class("lumen");
    window.connect_delete_event(dismiss_tooltip);
    ui::window::native(window, title, icon, true).show_all();
    ui::window::native_size(window, size, (320, -1));
}

/// GtkSearchEntry consumes Escape even when empty. Keep the first Escape
/// useful for clearing a filter and let the next one dismiss its dialog.
pub(super) fn search_escape(search: &gtk::SearchEntry, dialog: &gtk::Dialog) {
    search.connect_stop_search(glib::clone!(@weak dialog=>move|entry|{
        if entry.text().is_empty(){dialog.response(gtk::ResponseType::Close);}else{entry.set_text("");}
    }));
}

/// Keep GtkDialog's response buttons in its footer. Otherwise GTK may place
/// them in a theme-provided header which gets replaced by our own header.
pub(super) fn dialog(
    parent: &gtk::Window,
    title: &str,
    icon: &str,
    size: (i32, i32),
    buttons: &[(&str, gtk::ResponseType)],
) -> gtk::Dialog {
    let dialog = gtk::Dialog::builder().use_header_bar(0).build();
    modal(dialog.upcast_ref(), parent, title, icon, size);
    // The title in our custom header isn't a label for GtkDialog itself.
    ui::accessible_name(&dialog, title);
    dialog.add_buttons(buttons);
    dialog.set_border_width(12);
    dialog
}

/// Show the content and buttons but keep the toplevel hidden until GTK's
/// future installs its response handler. A fast Cancel or Enter on the
/// first frame must not be lost between show_all() and a later main-loop
/// callback. The header was already made visible by modal().
pub(super) async fn dialog_response(dialog: &gtk::Dialog) -> gtk::ResponseType {
    if let Some(child) = dialog.child() {
        child.show_all();
    }
    dialog.run_future().await
}

/// Check the real, mapped header in the isolated Wayland tests. GTK owns
/// the decoration buttons and excludes them from ordinary children().
#[cfg(test)]
#[track_caller]
pub(super) fn title_button(window: &gtk::Window, class: &str) -> gtk::Button {
    fn find(widget: &gtk::Widget, class: &str, found: &mut Vec<gtk::Button>) {
        if let Some(button) = widget.downcast_ref::<gtk::Button>() {
            if button.style_context().has_class(class) && button.is_mapped() {
                found.push(button.clone());
            }
        } else if let Some(container) = widget.downcast_ref::<gtk::Container>() {
            container.forall(|child| find(child, class, found));
        }
    }
    let mut buttons = Vec::new();
    find(&window.titlebar().unwrap(), class, &mut buttons);
    assert_eq!(buttons.len(), 1, "{class} button");
    buttons.pop().unwrap()
}

#[cfg(test)]
#[track_caller]
pub(super) fn check_header(window: &gtk::Window, parent: Option<&gtk::Window>) -> gtk::Button {
    let header = window
        .titlebar()
        .unwrap()
        .downcast::<gtk::HeaderBar>()
        .unwrap();
    let layout = if let Some(parent) = parent {
        assert!(window.is_modal() && window.must_destroy_with_parent());
        assert_eq!(window.transient_for().as_ref(), Some(parent));
        ":close"
    } else {
        ":minimize,maximize,close"
    };
    assert_eq!(header.decoration_layout().as_deref(), Some(layout));
    assert!(header.style_context().has_class("window-header"));
    assert!(header.is_mapped() && header.shows_close_button());
    title_button(window, "close")
}

fn flat_box(class: &str, spacing: i32) -> gtk::Box {
    let row = ui::hbox(spacing);
    row.style_context().add_class(class);
    row
}

fn scroller(widget: &impl IsA<gtk::Widget>, horizontal: bool) -> gtk::ScrolledWindow {
    let scroller = ui::scroll(widget);
    if horizontal {
        scroller.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Never);
    }
    scroller
}

/// GTK starts a TreeView's vertical scrollbar below its headers, leaving
/// the corner above it transparent. Continue the header across just that
/// space without adding a column or covering any part of the drag target.
fn continue_header(scroll: &gtk::ScrolledWindow, tree: &gtk::TreeView) {
    let Some(header) = tree.column(0).and_then(|column| column.button()) else {
        return;
    };
    let Some(bar) = scroll.vscrollbar() else {
        return;
    };
    scroll.connect_draw(glib::clone!(@weak header, @weak bar => @default-return glib::Propagation::Proceed, move |scroll, cr| {
        if bar.is_mapped() && header.is_mapped() {
            // Use actual geometry for large text, different themes and RTL.
            if let Some((x, height)) = bar.translate_coordinates(scroll, 0, 0) {
                let width = f64::from(bar.allocated_width());
                let style = header.style_context();
                style.save();
                style.set_state(gtk::StateFlags::NORMAL);
                gtk::render_background(&style, cr, x.into(), 0., width, height.into());
                gtk::render_frame(&style, cr, x.into(), 0., width, height.into());
                style.restore();
            }
        }
        glib::Propagation::Proceed
    }));
}

/// GTK cell renderers have no CSS node. Keep metadata on the shared stack
/// so a theme change also reaches the layout that is currently hidden.
fn metadata_color(body: &gtk::Stack, cell: &gtk::CellRendererText) {
    body.connect_style_updated(glib::clone!(@weak cell => move |body| {
        cell.set_foreground_rgba(Some(&body.style_context().color(gtk::StateFlags::NORMAL)));
    }));
}

fn table(body: &gtk::Stack) -> gtk::TreeView {
    use gtk::prelude::TreeViewColumnExt as Column;
    let tree = gtk::TreeView::new();
    tree.set_widget_name("lumen-list");
    tree.set_enable_search(false);
    tree.set_rubber_banding(true);
    tree.selection().set_mode(gtk::SelectionMode::Multiple);
    tree.set_headers_clickable(true);
    tree.set_tooltip_column(5);
    for (number, (order, title)) in Order::ALL.iter().enumerate() {
        let column = gtk::TreeViewColumn::new();
        column.set_title(tr(title));
        column.set_clickable(true);
        column.set_resizable(true);
        column.set_expand(*order == Order::Name);
        let width = [155, 83, 132, 162][number];
        column.set_min_width(if number == 0 { 108 } else { 70 });
        column.set_sizing(gtk::TreeViewColumnSizing::Fixed);
        column.set_fixed_width(width);
        if *order == Order::Size {
            // Include cell padding and row separators. Measure once per
            // style change, never per file, and respect a manual resize.
            let automatic = std::cell::Cell::new(width);
            tree.connect_style_updated(glib::clone!(@weak column => move |tree| {
                if column.fixed_width() != automatic.get() {
                    return;
                }
                let sample = glib::format_size(999_900_000);
                let required = [tr("Counting…"), tr("Unknown"), tr("Limit"), sample.as_str()]
                    .into_iter()
                    .map(|s| tree.create_pango_layout(Some(s)).pixel_size().0 + 20)
                    .fold(width, i32::max);
                if automatic.replace(required) != required {
                    column.set_fixed_width(required);
                }
            }));
        }
        if *order == Order::Name {
            let image = gtk::CellRendererPixbuf::new();
            image.set_padding(9, 6);
            Column::pack_start(&column, &image, false);
            Column::add_attribute(&column, &image, "pixbuf", 0);
        }
        let text = gtk::CellRendererText::new();
        text.set_ellipsize(pango::EllipsizeMode::End);
        text.set_padding(5, 6);
        if number != 0 {
            metadata_color(body, &text);
        }
        Column::pack_start(&column, &text, true);
        if number == 0 {
            Column::add_attribute(&column, &text, "markup", 7);
        } else {
            Column::add_attribute(&column, &text, "text", number as i32 + 1);
        }
        tree.append_column(&column);
    }
    tree
}

impl View {
    pub(super) fn empty_message(&self, message: &str) {
        self.empty.set_text(message);
        // Keyboard focus rests on the event box, not its child label.
        ui::accessible_name(&self.empty_area, message);
    }

    pub fn new(frame: &Frame, right: bool) -> Self {
        let tabs = flat_box("lumen-tabs", 4);
        // Scroll full tab labels when space runs out. The default viewport
        // squeezes each ellipsized label to a single … before it scrolls.
        let viewport = gtk::Viewport::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
        viewport.set_shadow_type(gtk::ShadowType::None);
        viewport.set_hscroll_policy(gtk::ScrollablePolicy::Natural);
        viewport.add(&tabs);
        let strip = scroller(&viewport, true);
        // A scrollbar below the tabs would make this header taller than
        // the other native windows. Permit wheel and touchpad navigation,
        // with the active tab kept in view by Browser::tab_strip.
        strip.set_policy(gtk::PolicyType::External, gtk::PolicyType::Never);
        strip.add_events(gdk::EventMask::SCROLL_MASK | gdk::EventMask::SMOOTH_SCROLL_MASK);
        strip.connect_scroll_event(|strip, event| {
            use gdk::ScrollDirection::*;
            let shift = match event.direction() {
                Down | Right => 1.,
                Up | Left => -1.,
                Smooth => {
                    let (x, y) = event.delta();
                    if x.abs() > y.abs() {
                        x
                    } else {
                        y
                    }
                }
                _ => return glib::Propagation::Proceed,
            };
            let adjustment = strip.hadjustment();
            adjustment.set_value(adjustment.value() + shift * adjustment.page_size().min(110.));
            glib::Propagation::Stop
        });
        // Keep the tabs and + together beside the Lumen name. Only the
        // tabs scroll, so the button stays reachable on a narrow window
        // and the spare title-bar space after it stays available to drag.
        strip.set_propagate_natural_width(true);
        let new_tab = button("new-tab", "list-add-symbolic", tr("New Tab · Ctrl+T"));
        let row = ui::hbox(5);
        row.pack_start(&strip, true, true, 0);
        row.add(&new_tab);
        row.show_all();
        frame
            .tabs
            .add_named(&row, if right { "right" } else { "left" });
        let more = frame.more.clone();

        let root = ui::vbox(0);
        let bar = flat_box("lumen-bar", 3);
        let toggle = button(
            "sidebar",
            "sidebar-show-symbolic",
            tr("Show or Hide Places · F9"),
        );
        toggle.set_tooltip_text(Some(&format!(
            "{}\n{} · {}",
            tr("Show or Hide Places · F9"),
            tr("Resize Places"),
            tr("Shift+F9")
        )));
        let back = button("back", "go-previous-symbolic", tr("Back · Alt+Left"));
        let forward = button("forward", "go-next-symbolic", tr("Forward · Alt+Right"));
        let up = button("up", "go-up-symbolic", tr("Parent Folder · Alt+Up"));
        let reload = button("reload", "view-refresh-symbolic", tr("Refresh · F5"));
        for b in [&toggle, &back, &forward, &up, &reload] {
            bar.add(b);
        }
        let path = gtk::Stack::new();
        path.set_homogeneous(false);
        let crumbs = flat_box("lumen-crumbs", 1);
        let crumb_scroll = scroller(&crumbs, true);
        crumb_scroll.set_policy(gtk::PolicyType::External, gtk::PolicyType::Never);
        // Keep the leaf under the pointer when a deep path exceeds the bar.
        crumb_scroll
            .hadjustment()
            .connect_changed(|a| a.set_value(a.upper() - a.page_size()));
        path.add_named(&crumb_scroll, "crumbs");
        let location = gtk::Entry::new();
        ui::accessible_name(&location, tr("Folder Path"));
        location.set_widget_name("lumen-location");
        location.set_width_chars(6);
        location.set_placeholder_text(Some(tr("Enter a folder path")));
        path.add_named(&location, "location");
        bar.pack_start(&path, true, true, 3);
        let bookmark = button(
            "bookmark",
            "non-starred-symbolic",
            tr("Bookmark This Folder · Ctrl+D"),
        );
        let add = button(
            "new",
            "folder-new-symbolic",
            tr("New Folder · Ctrl+Shift+N"),
        );
        let find = button("find", "edit-find-symbolic", tr("Find Files · Ctrl+F"));
        let list = button(
            "view-list",
            "view-list-symbolic",
            tr("Details View · Ctrl+1"),
        );
        let grid = button("view-grid", "view-grid-symbolic", tr("Icon View · Ctrl+2"));
        let preview = button(
            "preview-toggle",
            ui::symbolic::PREVIEW_PANE,
            tr("Show or Hide Preview · F4"),
        );
        for b in [&bookmark, &add, &find, &list, &grid, &preview] {
            bar.add(b);
        }
        root.add(&bar);
        let notice = flat_box("lumen-notice", 5);
        let message = ui::paragraph("", "lumen-notice-text");
        message.set_widget_name("lumen-message");
        // Announce a changing status without taking focus from the files.
        // Keep Dismiss outside the status label as a distinct control.
        if let Some(info) = message.accessible() {
            info.set_role(gtk::atk::Role::Statusbar);
        }
        let close = button("dismiss", "window-close-symbolic", tr("Dismiss"));
        close.connect_clicked(glib::clone!(@weak notice => move |_| notice.hide()));
        notice.pack_start(&message, true, true, 0);
        notice.add(&close);
        root.add(&notice);

        let sidebar = ui::vbox(0);
        sidebar.style_context().add_class("lumen-sidebar");
        sidebar.set_width_request(super::dividers::MIN);
        let places = ui::vbox(2);
        sidebar.pack_start(&scroller(&places, false), true, true, 0);
        // Nest Places and Files together so dragging the left divider
        // never moves the outer Preview divider.
        let places_split = gtk::Paned::new(gtk::Orientation::Horizontal);
        places_split.set_widget_name("lumen-places-divider");
        places_split.set_wide_handle(true);
        ui::accessible_name(&places_split, tr("Places Sidebar Width"));
        places_split.pack1(&sidebar, false, false);
        let split = gtk::Paned::new(gtk::Orientation::Horizontal);
        ui::accessible_name(&split, tr("Preview Pane Width"));
        split.set_wide_handle(true);
        split.set_widget_name("lumen-divider");
        let center = ui::vbox(0);
        center.set_width_request(238);
        let search_row = flat_box("lumen-search", 7);
        let search = gtk::SearchEntry::new();
        ui::accessible_name(&search, tr("Filter by name"));
        search.style_context().add_class("aster-search");
        search.set_placeholder_text(Some(tr("Filter by name")));
        search.set_widget_name("lumen-search");
        search.set_width_chars(8);
        let below = gtk::CheckButton::with_label(tr("Subfolders"));
        ui::accessible_name(&below, tr("Subfolders"));
        below.set_tooltip_text(Some(tr(
            "Search descendants on this device. Skip symbolic links.",
        )));
        let clear = button("clear", "window-close-symbolic", tr("Close Search · Esc"));
        clear.connect_clicked(glib::clone!(@weak search => move |_| search.emit_stop_search()));
        let filters = ui::button(tr("Filters"), "secondary");
        filters.set_widget_name("lumen-filters");
        let help = tr("Advanced File Search · Ctrl+G");
        ui::accessible_name(&filters, help);
        filters.set_tooltip_text(Some(help));
        // In a narrow split, keep enough room to read and edit the
        // search words. The controls wrap together onto a second row.
        let options = ui::hbox(2);
        if let Some(text) = below.child().and_downcast::<gtk::Label>() {
            text.set_ellipsize(pango::EllipsizeMode::End);
        }
        options.pack_start(&below, true, true, 0);
        options.add(&filters);
        options.add(&clear);
        search_row.set_orientation(gtk::Orientation::Vertical);
        search_row.pack_start(&search, true, true, 0);
        search_row.add(&options);
        search_row.connect_size_allocate(|row,bounds|{
            let mode=if bounds.width()<460{gtk::Orientation::Vertical}else{gtk::Orientation::Horizontal};
            if row.orientation()!=mode {
                glib::idle_add_local_once(glib::clone!(@weak row=>move ||{
                    let narrow=row.allocated_width()<460;
                    row.set_orientation(if narrow{gtk::Orientation::Vertical}else{gtk::Orientation::Horizontal});
                }));
            }
        });
        center.add(&search_row);
        let body = gtk::Stack::new();
        body.style_context().add_class("lumen-file-view");
        body.set_homogeneous(false);
        let model = gtk::ListStore::new(&[
            gdk_pixbuf::Pixbuf::static_type(),
            String::static_type(),
            String::static_type(),
            String::static_type(),
            String::static_type(),
            String::static_type(),
            String::static_type(), // Optional, plain-text metadata for Tiles.
            String::static_type(), // Escaped name and optional color tag.
        ]);
        let table = table(&body);
        ui::accessible_name(&table, tr("Files and Folders"));
        let details = scroller(&table, false);
        details.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Automatic);
        continue_header(&details, &table);
        body.add_named(&details, "table");
        let icons = gtk::IconView::new();
        ui::accessible_name(&icons, tr("Files and Folders"));
        icons.set_widget_name("lumen-icons");
        icons.set_selection_mode(gtk::SelectionMode::Multiple);
        icons.set_pixbuf_column(0);
        icons.set_tooltip_column(5);
        // GTK's automatic text column guesses a wrap width from the first
        // icon and padding. That can make tighter spacing *wider*. Supply
        // our own reusable cells and keep the filename first for ATK.
        let name = gtk::CellRendererText::new();
        name.set_ellipsize(pango::EllipsizeMode::End);
        name.set_wrap_mode(pango::WrapMode::WordChar);
        icons.pack_start(&name, false);
        icons.add_attribute(&name, "markup", 7);
        let metadata = gtk::CellRendererText::new();
        metadata.set_ellipsize(pango::EllipsizeMode::End);
        metadata.set_single_paragraph_mode(true);
        metadata_color(&body, &metadata);
        CellRendererExt::set_alignment(&metadata, 0.5, 0.5);
        metadata.set_visible(false);
        icons.pack_start(&metadata, false);
        icons.add_attribute(&metadata, "text", 6);
        let tiles = scroller(&icons, false);
        body.add_named(&tiles, "icons");
        let empty = ui::paragraph("", "muted");
        empty.set_widget_name("lumen-empty");
        empty.set_margin(20);
        empty.set_halign(gtk::Align::Center);
        empty.set_justify(gtk::Justification::Center);
        // The label itself has no GDK window. Make the entire empty area
        // accept a context click or drop, including the space around it.
        let empty_area = gtk::EventBox::new();
        empty_area.set_visible_window(false);
        // The keyboard needs a real target even in a new window whose
        // folder has never had rows (for example a first-use Recycle bin).
        empty_area.set_can_focus(true);
        empty_area.add(&empty);
        body.add_named(&empty_area, "empty");
        center.pack_start(&body, true, true, 0);
        places_split.pack2(&center, true, false);
        split.pack1(&places_split, true, false);
        root.pack_start(&split, true, true, 0);

        let footer = flat_box("lumen-footer", 9);
        let spinner = gtk::Spinner::new();
        footer.add(&spinner);
        let status = ui::short("", "caption", 36);
        status.set_widget_name("lumen-status");
        footer.pack_start(&status, true, true, 0);
        let paging = ui::hbox(5);
        let previous = button("previous-page", "go-previous-symbolic", tr("Previous Page"));
        let range = ui::short("", "caption", 18);
        let next = button("next-page", "go-next-symbolic", tr("Next Page"));
        paging.add(&previous);
        paging.add(&range);
        paging.add(&next);
        footer.add(&paging);
        let space = ui::label("", "caption");
        footer.add(&space);
        // The bin action takes the place of the free-space label. Unlike
        // another toolbar button it never squeezes the path or preview.
        let empty_bin = ui::button(tr("Empty Recycle Bin…"), "secondary");
        empty_bin.set_widget_name("lumen-empty-bin");
        empty_bin.set_tooltip_text(Some(tr("Empty Recycle Bin…")));
        let bin_icon = ui::icon("user-trash-symbolic", 16);
        bin_icon.set_margin_end(5);
        empty_bin.set_image(Some(&bin_icon));
        empty_bin.set_always_show_image(true);
        ui::accessible_name(&empty_bin, tr("Empty Recycle Bin…"));
        empty_bin.show_all();
        empty_bin.hide();
        empty_bin.set_no_show_all(true);
        empty_bin.set_sensitive(false);
        footer.add(&empty_bin);
        root.pack_end(&footer, false, true, 0);
        if right {
            frame.columns.pack2(&root, true, true);
        } else {
            frame.columns.pack1(&root, true, true);
        }
        root.show_all();
        for row in [&search_row, &paging, &notice] {
            row.set_no_show_all(true);
            row.hide();
        }
        Self {
            root,
            sidebar,
            places_split,
            places,
            drive_list: ui::vbox(2),
            tabs,
            bar,
            path,
            crumbs,
            location,
            search_row,
            search,
            below,
            filters,
            split,
            body,
            table,
            icons,
            model,
            details,
            tiles,
            empty,
            empty_area,
            spinner,
            notice,
            message,
            status,
            space,
            empty_bin,
            paging,
            range,
            previous,
            next,
            back,
            forward,
            up,
            reload,
            bookmark,
            list,
            grid,
            preview,
            toggle,
            find,
            add,
            more,
            new_tab,
        }
    }
}
