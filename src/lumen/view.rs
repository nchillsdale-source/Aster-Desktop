//! All tabs share these GTK controls. Only the displayed view is connected
//! to the model, avoiding a second, hidden icon layout on every refresh.
use super::model::{Order, Preferences};
use crate::ui;
use gtk::prelude::*;

pub(super) struct View {
    pub root: gtk::Box,
    pub sidebar: gtk::Box,
    pub places: gtk::Box,
    pub tabs: gtk::Box,
    pub bar: gtk::Box,
    pub path: gtk::Stack,
    pub crumbs: gtk::Box,
    pub location: gtk::Entry,
    pub search_row: gtk::Box,
    pub search: gtk::SearchEntry,
    pub below: gtk::CheckButton,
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
    let header = ui::window::native(title, icon, true);
    header.show_all();
    window.set_titlebar(Some(&header));
    ui::window::native_size(window, size, (320, -1));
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
pub(super) fn check_header(window: &gtk::Window, parent: Option<&gtk::Window>) -> gtk::Button {
    fn close_button(widget: &gtk::Widget, found: &mut Vec<gtk::Button>) {
        if let Some(button) = widget.downcast_ref::<gtk::Button>() {
            if button.style_context().has_class("close") && button.is_mapped() {
                found.push(button.clone());
            }
        } else if let Some(container) = widget.downcast_ref::<gtk::Container>() {
            container.forall(|child| close_button(child, found));
        }
    }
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
    let mut buttons = Vec::new();
    close_button(header.upcast_ref(), &mut buttons);
    assert_eq!(buttons.len(), 1);
    buttons.pop().unwrap()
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

fn table() -> gtk::TreeView {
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
        column.set_title(title);
        column.set_clickable(true);
        column.set_resizable(true);
        column.set_expand(*order == Order::Name);
        let width = [155, 83, 132, 162][number];
        column.set_min_width(if number == 0 { 108 } else { 70 });
        column.set_sizing(gtk::TreeViewColumnSizing::Fixed);
        column.set_fixed_width(width);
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
            text.set_foreground(Some("#b7bfce"));
        }
        Column::pack_start(&column, &text, true);
        Column::add_attribute(&column, &text, "text", number as i32 + 1);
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

    pub fn new(window: &gtk::Window, prefs: &Preferences) -> Self {
        window.set_title("Lumen");
        window.connect_delete_event(dismiss_tooltip);
        window.set_icon_name(Some("system-file-manager"));
        ui::window::native_size(window, (prefs.width, prefs.height), (530, 380));
        window.style_context().add_class("lumen");
        let header = ui::window::native("Lumen", "folder-open-symbolic", false);
        let tabs = flat_box("lumen-tabs", 4);
        let strip = scroller(&tabs, true);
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
        strip.set_hexpand(true);
        strip.set_min_content_width(92);
        strip.set_propagate_natural_width(true);
        let new_tab = button("new-tab", "list-add-symbolic", "New tab · Ctrl+T");
        let title = ui::hbox(5);
        title.pack_start(&strip, true, true, 0);
        title.add(&new_tab);
        header.set_custom_title(Some(&title));
        let more = button("menu", "open-menu-symbolic", "Lumen menu · F10");
        header.pack_end(&more);
        header.show_all();
        window.set_titlebar(Some(&header));

        let root = ui::vbox(0);
        let bar = flat_box("lumen-bar", 3);
        let toggle = button(
            "sidebar",
            "sidebar-show-symbolic",
            "Show or hide places · F9",
        );
        let back = button("back", "go-previous-symbolic", "Back · Alt+Left");
        let forward = button("forward", "go-next-symbolic", "Forward · Alt+Right");
        let up = button("up", "go-up-symbolic", "Parent folder · Alt+Up");
        let reload = button("reload", "view-refresh-symbolic", "Refresh · F5");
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
        ui::accessible_name(&location, "Folder path");
        location.set_widget_name("lumen-location");
        location.set_width_chars(6);
        location.set_placeholder_text(Some("Enter a folder path"));
        path.add_named(&location, "location");
        bar.pack_start(&path, true, true, 3);
        let bookmark = button(
            "bookmark",
            "non-starred-symbolic",
            "Bookmark this folder · Ctrl+D",
        );
        let add = button("new", "folder-new-symbolic", "New folder · Ctrl+Shift+N");
        let find = button("find", "edit-find-symbolic", "Find files · Ctrl+F");
        let list = button("view-list", "view-list-symbolic", "Details view · Ctrl+1");
        let grid = button("view-grid", "view-grid-symbolic", "Icon view · Ctrl+2");
        let preview = button(
            "preview-toggle",
            "view-dual-symbolic",
            "Show or hide preview · F4",
        );
        for b in [&bookmark, &add, &find, &list, &grid, &preview] {
            bar.add(b);
        }
        root.add(&bar);
        let notice = flat_box("lumen-notice", 5);
        let message = ui::paragraph("", "warning");
        message.set_widget_name("lumen-message");
        let close = button("dismiss", "window-close-symbolic", "Dismiss");
        close.connect_clicked(glib::clone!(@weak notice => move |_| notice.hide()));
        notice.pack_start(&message, true, true, 0);
        notice.add(&close);
        root.add(&notice);

        let panes = ui::hbox(0);
        let sidebar = ui::vbox(0);
        sidebar.style_context().add_class("lumen-sidebar");
        let places = ui::vbox(2);
        places.set_width_request(164);
        sidebar.pack_start(&scroller(&places, false), true, true, 0);
        panes.add(&sidebar);
        let split = gtk::Paned::new(gtk::Orientation::Horizontal);
        ui::accessible_name(&split, "Preview pane width");
        split.set_wide_handle(true);
        split.set_widget_name("lumen-divider");
        let center = ui::vbox(0);
        center.set_width_request(238);
        let search_row = flat_box("lumen-search", 7);
        let search = gtk::SearchEntry::new();
        ui::accessible_name(&search, "Filter by name");
        search.set_placeholder_text(Some("Filter by name"));
        search.set_widget_name("lumen-search");
        search.set_width_chars(8);
        let below = gtk::CheckButton::with_label("Subfolders");
        below.set_tooltip_text(Some(
            "Search descendants on this device. Skip symbolic links.",
        ));
        let clear = button("clear", "window-close-symbolic", "Close search · Esc");
        clear.connect_clicked(glib::clone!(@weak search => move |_| search.emit_stop_search()));
        search_row.pack_start(&search, true, true, 0);
        search_row.add(&below);
        search_row.add(&clear);
        center.add(&search_row);
        let body = gtk::Stack::new();
        body.set_homogeneous(false);
        let model = gtk::ListStore::new(&[
            gdk_pixbuf::Pixbuf::static_type(),
            String::static_type(),
            String::static_type(),
            String::static_type(),
            String::static_type(),
            String::static_type(),
        ]);
        let table = table();
        ui::accessible_name(&table, "Files and folders");
        let details = scroller(&table, false);
        details.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Automatic);
        body.add_named(&details, "table");
        let icons = gtk::IconView::new();
        ui::accessible_name(&icons, "Files and folders");
        icons.set_widget_name("lumen-icons");
        icons.set_selection_mode(gtk::SelectionMode::Multiple);
        icons.set_pixbuf_column(0);
        icons.set_text_column(1);
        icons.set_tooltip_column(5);
        icons.set_item_width(105);
        icons.set_item_padding(8);
        icons.set_column_spacing(3);
        icons.set_row_spacing(7);
        // GTK uses the same text cell for every tile. Clamp long names so
        // a single deep result doesn't enlarge every row to paragraph height.
        for cell in icons.cells() {
            if let Some(text) = cell.downcast_ref::<gtk::CellRendererText>() {
                text.set_ellipsize(pango::EllipsizeMode::End);
                text.set_wrap_width(101);
                text.set_wrap_mode(pango::WrapMode::WordChar);
                text.set_fixed_size(-1, 40);
            }
        }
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
        split.pack1(&center, true, false);
        panes.pack_start(&split, true, true, 0);
        root.pack_start(&panes, true, true, 0);

        let footer = flat_box("lumen-footer", 9);
        let spinner = gtk::Spinner::new();
        footer.add(&spinner);
        let status = ui::short("", "caption", 36);
        status.set_widget_name("lumen-status");
        footer.pack_start(&status, true, true, 0);
        let paging = ui::hbox(5);
        let previous = button("previous-page", "go-previous-symbolic", "Previous page");
        let range = ui::label("", "caption");
        let next = button("next-page", "go-next-symbolic", "Next page");
        paging.add(&previous);
        paging.add(&range);
        paging.add(&next);
        footer.add(&paging);
        let space = ui::label("", "caption");
        footer.add(&space);
        root.pack_end(&footer, false, true, 0);
        window.add(&root);
        root.show_all();
        for row in [&search_row, &paging, &notice] {
            row.set_no_show_all(true);
            row.hide();
        }
        Self {
            root,
            sidebar,
            places,
            tabs,
            bar,
            path,
            crumbs,
            location,
            search_row,
            search,
            below,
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
