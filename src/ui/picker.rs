//! Project folders and SVG imports share the shell's existing popup.
//! A native dialog gets its own xdg_toplevel, which a compositor must place
//! below Aster's overlay layer. An embedded GTK chooser keeps the file list,
//! pointer events, focus and confirmation buttons on one Wayland surface.
use super::{button, hbox, label, short, vbox};
use glib::clone;
use gtk::prelude::*;
use std::{path::PathBuf, rc::Rc};

pub enum Kind {
    Project,
    // Widget settings size themselves to their content. Workspace panels
    // instead receive their available space directly from the shell.
    Wallpaper { width: i32, height: i32 },
}

pub fn browser(
    kind: Kind,
    folder: PathBuf,
    on_response: impl Fn(Option<PathBuf>) + 'static,
) -> gtk::Box {
    let (title, action, verb) = match kind {
        Kind::Project => (
            "Choose a project folder",
            gtk::FileChooserAction::SelectFolder,
            "Choose folder",
        ),
        Kind::Wallpaper { .. } => (
            "Choose an SVG wallpaper",
            gtk::FileChooserAction::Open,
            "Use wallpaper",
        ),
    };
    let root = vbox(12);
    root.set_widget_name("aster-file-picker");
    let header = hbox(10);
    header.pack_start(&label(title, "title"), true, true, 0);
    let cancel = button("Cancel", "secondary");
    cancel.set_widget_name("picker-cancel");
    header.add(&cancel);
    let accept = button(verb, "primary");
    accept.set_widget_name("picker-accept");
    accept.set_sensitive(false);
    header.add(&accept);
    root.add(&header);

    let files = gtk::FileChooserWidget::new(action);
    files.set_local_only(true);
    files.set_create_folders(false);
    files.set_select_multiple(false);
    // GTK provides asynchronous directory loading, bookmarks, location
    // entry (Ctrl+L), hidden files (Ctrl+H) and keyboard navigation.
    let frame = gtk::ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
    frame.style_context().add_class("aster-files");
    frame.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Automatic);
    if let Kind::Wallpaper { width, height } = kind {
        let filter = gtk::FileFilter::new();
        filter.set_name(Some("SVG images"));
        filter.add_pattern("*.[sS][vV][gG]");
        filter.add_mime_type("image/svg+xml");
        files.add_filter(filter);
        frame.set_size_request(width, height);
    }
    frame.add(&files);
    root.pack_start(&frame, true, true, 0);

    // Show exactly what the action will use, including when selecting
    // the current directory itself. A long path must never widen the form.
    let path = short("", "caption", 60);
    path.set_ellipsize(pango::EllipsizeMode::Middle);
    root.add(&path);
    files.connect_selection_changed(clone!(@weak path, @weak accept => move |files| {
        let choice = files.filename();
        let text = choice.as_deref().map(|p| p.to_string_lossy()).unwrap_or_default();
        path.set_text(&text);
        path.set_tooltip_text(Some(&text));
        accept.set_sensitive(choice.is_some_and(|p| match action {
            gtk::FileChooserAction::SelectFolder => p.is_dir(),
            _ => p.is_file(),
        }));
    }));
    files.set_current_folder(folder);
    files.connect_file_activated(clone!(@weak accept => move |_| {
        if accept.is_sensitive() { accept.clicked(); }
    }));
    let respond = Rc::new(on_response);
    accept.connect_clicked(clone!(@weak files, @strong respond => move |button| {
        if button.is_mapped() && button.is_sensitive() {
            if let Some(choice) = files.filename() { respond(Some(choice)); }
        }
    }));
    cancel.connect_clicked(move |button| {
        if button.is_mapped() {
            respond(None);
        }
    });

    // Escape belongs to the file browser while it is open. Register the
    // action only on this window and drop it on every exit path, including
    // a workspace switch. No dialog or callback survives a discarded page.
    root.connect_map(clone!(@weak cancel, @weak files => move |page| {
        let Some(window) = page.toplevel() else { return };
        let group = gio::SimpleActionGroup::new();
        let back = gio::SimpleAction::new("cancel", None);
        back.connect_activate(clone!(@weak cancel => move |_, _| cancel.clicked()));
        group.add_action(&back);
        window.insert_action_group("aster-picker", Some(&group));
        files.grab_focus();
    }));
    root.connect_unmap(|page| {
        if let Some(window) = page.toplevel() {
            window.insert_action_group("aster-picker", gio::ActionGroup::NONE);
        }
    });
    root
}
